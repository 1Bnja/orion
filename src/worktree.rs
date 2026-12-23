//! Git y worktrees: dónde trabaja cada agente (`.orion/worktrees/<tarea>-N`, rama `orion/…`) y
//! cómo se fusiona, integra o borra su trabajo. Nada se borra sin estar integrado, salvo con
//! «Descartar».

use crate::agents::slug;
use crate::git::git;
use crate::git_graph::joined;
use crate::i18n::{t, tf};
use std::path::{Path, PathBuf};

/// El comando que prepara un worktree recién creado (instalar dependencias, copiar un `.env`…),
/// relativo a la raíz del repo. Corre una sola vez, justo después de crear el worktree.
pub(crate) const SETUP_FILE: &str = ".orion/setup";

/// La carpeta raíz del repo git que contiene a `dir` (error si no está en uno).
pub(crate) fn repo_root(dir: &Path) -> Result<PathBuf, String> {
    git(dir, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

/// Crea un worktree en `<raíz del repo>/.orion/worktrees/agente-N`, en una rama nueva `orion/agente-N`.
/// `.orion/.gitignore` (con `*`) lo mantiene fuera del `git status` sin tocar el `.gitignore` del usuario.
/// Parte de `from` (una rama o commit) o, sin base, del HEAD del repo.
/// Después copia lo que liste `.worktreeinclude` (por ejemplo `.env`) y, si existe, corre
/// `<raíz>/.orion/setup` en el worktree (ver `run_setup`); si algo de eso falla, el worktree queda igual.
/// Es lento en repos grandes: se llama desde un hilo.
pub(crate) fn create_worktree(
    dir: &Path,
    agent: &str,
    from: Option<&str>,
) -> Result<PathBuf, String> {
    let root = repo_root(dir)?;
    let slug = slug(agent);
    let base = root.join(".orion");
    let folder = base.join("worktrees");
    std::fs::create_dir_all(&folder).map_err(|e| {
        tf(
            "no pude crear {ruta}: {e}",
            &[
                ("ruta", &folder.display().to_string()),
                ("e", &e.to_string()),
            ],
        )
    })?;
    let ignore = base.join(".gitignore");
    if !ignore.exists() {
        // Sin él, los worktrees ensucian el `git status` del repo y no se puede fusionar.
        std::fs::write(&ignore, "*\n").map_err(|e| {
            tf(
                "no pude crear {ruta}: {e}",
                &[
                    ("ruta", &ignore.display().to_string()),
                    ("e", &e.to_string()),
                ],
            )
        })?;
    }
    for n in 1.. {
        let path = folder.join(format!("{slug}-{n}"));
        let branch = format!("orion/{slug}-{n}");
        let taken = git(
            &root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        );
        if path.exists() || taken.is_ok() {
            continue;
        }
        let target = path.to_string_lossy();
        let mut args = vec!["worktree", "add", "-b", &branch, &target];
        args.extend(from);
        if let Err(e) = git(&root, &args) {
            // Otro hilo pudo quedarse con el nombre entre la comprobación y el `add`.
            if n < 100 && e.contains("already exists") {
                continue;
            }
            return Err(e);
        }
        copy_included(&root, &path);
        run_setup(&root, &path);
        return Ok(path);
    }
    unreachable!()
}

/// La rama del worktree que `create_worktree` creó en `path`: la carpeta y la rama se nombran
/// juntas (`…/worktrees/agente-1` ↔ `orion/agente-1`), así que se deduce sin preguntarle a git.
/// None si la ruta no tiene nombre de carpeta.
pub(crate) fn worktree_branch(path: &Path) -> Option<String> {
    let folder = path.file_name()?.to_str()?;
    Some(format!("orion/{folder}"))
}

/// La carpeta del worktree de una rama `orion/…` de `repo` (lo inverso de `worktree_branch`).
pub(crate) fn worktree_path(repo: &Path, branch: &str) -> PathBuf {
    let folder = branch.strip_prefix("orion/").unwrap_or(branch);
    repo.join(".orion").join("worktrees").join(folder)
}

/// Copia al worktree lo que liste `<root>/.worktreeinclude`: una ruta relativa por línea (archivo o carpeta).
/// Salta lo vacío, los `#`, lo que no existe, las rutas absolutas y las que tengan `..`. Los errores se ignoran.
fn copy_included(root: &Path, worktree: &Path) {
    let Ok(list) = std::fs::read_to_string(root.join(".worktreeinclude")) else {
        return;
    };
    for line in list.lines().map(str::trim) {
        let rel = Path::new(line);
        let safe = rel
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        if line.is_empty() || line.starts_with('#') || !safe {
            continue;
        }
        let _ = copy_recursive(&root.join(rel), &worktree.join(rel));
    }
}

/// Copia un archivo o una carpeta entera (solo std). Si el origen no existe, no hace nada.
fn copy_recursive(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if from.is_file() {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(from, to)?;
    }
    Ok(())
}

/// Corre `<root>/.orion/setup` en el worktree recién creado: prepara su entorno (instalar
/// dependencias, copiar un `.env` con lógica, `cargo fetch`…) para que la primera compilación del
/// agente no arranque de cero. Sin archivo, o con el comando vacío, no hace nada.
/// ponytail: si falla no se le avisa al usuario: el agente arranca igual. Avisarle pediría
/// devolver un mensaje en la firma de `create_worktree` (para un toast); mientras tanto el final
/// del error queda en `<worktree>/.orion/setup.log` para poder mirarlo.
fn run_setup(root: &Path, worktree: &Path) {
    let Ok(text) = std::fs::read_to_string(root.join(SETUP_FILE)) else {
        return;
    };
    // El Bloc de notas puede dejar un BOM, que `trim` no quita.
    let command = text.trim_start_matches('\u{feff}').trim();
    if command.is_empty() {
        return;
    }
    if let Err(e) = crate::orchestrator::run_check(worktree, command) {
        let log = worktree.join(SETUP_FILE).with_extension("log");
        if let Some(dir) = log.parent() {
            // Sin un `.gitignore`, git vería el log como un archivo sin seguimiento y el worktree
            // quedaría sucio: no se podría fusionar la rama ni borrarlo.
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(dir.join(".gitignore"), "*\n");
        }
        let _ = std::fs::write(log, e);
    }
}

/// Los worktrees que Orion creó en `repo` (los de ramas `orion/…`): su carpeta y su rama.
pub(crate) fn orion_worktrees(repo: &Path) -> Vec<(PathBuf, String)> {
    let mut found = branch_worktrees(repo);
    found.retain(|(_, branch)| branch.starts_with("orion/"));
    found
}

/// Todos los worktrees de `repo` que están en una rama (también el principal): su carpeta y ella.
pub(crate) fn branch_worktrees(repo: &Path) -> Vec<(PathBuf, String)> {
    let Ok(text) = git(repo, &["worktree", "list", "--porcelain"]) else {
        return Vec::new();
    };
    let (mut found, mut path, mut branch) = (Vec::new(), None, None);
    // Un bloque por worktree, separados por una línea vacía (la última lleva el que cierra).
    for line in text.lines().chain([""]) {
        if let Some(p) = line.strip_prefix("worktree ") {
            path = Some(PathBuf::from(p));
        } else if let Some(b) = line.strip_prefix("branch refs/heads/") {
            branch = Some(b.to_string());
        } else if line.is_empty()
            && let (Some(p), Some(b)) = (path.take(), branch.take())
        {
            found.push((p, b));
        }
    }
    found
}

/// Si `branch` está abierta en un worktree de Orion, lo quita para que git deje borrar la rama.
/// Sin `--force`: con cambios sin guardar falla y no toca nada. Los worktrees ajenos no se tocan.
/// Tampoco los que están en `in_use` (una pestaña tiene una shell adentro): da error. Y si
/// `branch -d` no va a pasar (la rama no está fusionada), no lo quita: git falla igual al borrar
/// la rama y el worktree sigue ahí.
pub(crate) fn free_branch(repo: &Path, branch: &str, in_use: &[PathBuf]) -> Result<(), String> {
    let Some((path, _)) = orion_worktrees(repo).into_iter().find(|(_, b)| b == branch) else {
        return Ok(());
    };
    let key = crate::paths::key(&path);
    if in_use.iter().any(|p| crate::paths::key(p) == key) {
        return Err(t("una pestaña de Orion tiene abierto su worktree").into());
    }
    if !crate::git_ops::deletable(repo, branch) {
        return Ok(());
    }
    // Con `status.showUntrackedFiles=no`, git borraría los archivos sin seguimiento sin avisar.
    let target = path.to_string_lossy();
    let args = [
        "-c",
        "status.showUntrackedFiles=normal",
        "worktree",
        "remove",
        &target,
    ];
    git(repo, &args).map(|_| ())
}

/// Quita un worktree y su rama. Sin `--force`: si hay cambios sin guardar, falla y no toca nada.
/// Devuelve si también se borró la rama (solo si está `integrated`; si no, se conserva).
/// En Windows la carpeta puede seguir bloqueada un momento tras cerrar su shell: reintenta.
pub(crate) fn remove_worktree(repo: &Path, path: &Path, branch: &str) -> Result<bool, String> {
    // None si git no responde: sin saberlo, no se borra nada a mano.
    let registered = || {
        let list = git(repo, &["worktree", "list", "--porcelain"]).ok()?;
        let line = format!("branch refs/heads/{branch}");
        Some(list.lines().any(|l| l == line))
    };
    let was_registered = registered() == Some(true);
    // Con `status.showUntrackedFiles=no`, git borraría los archivos sin seguimiento sin avisar.
    let target = path.to_string_lossy();
    let remove = [
        "-c",
        "status.showUntrackedFiles=normal",
        "worktree",
        "remove",
        &target,
    ];
    let mut tries = 0;
    while let Err(e) = git(repo, &remove) {
        // Si git ya lo dio de baja, pasó sus comprobaciones y solo falló al borrar la carpeta.
        if was_registered && registered() == Some(false) {
            for _ in 0..5 {
                if std::fs::remove_dir_all(path).is_ok() || !path.exists() {
                    break;
                }
                std::thread::sleep(RETRY_PAUSE);
            }
            break;
        }
        tries += 1;
        if tries == 5 || is_dirty(path) {
            return Err(e);
        }
        std::thread::sleep(RETRY_PAUSE);
    }
    Ok(delete_if_integrated(repo, branch))
}

/// La pausa entre intentos de borrar una carpeta.
const RETRY_PAUSE: std::time::Duration = std::time::Duration::from_millis(200);

/// Si el worktree tiene cambios sin commitear (o archivos sin seguimiento).
pub(crate) fn is_dirty(worktree: &Path) -> bool {
    let args = ["status", "--porcelain", "--untracked-files=normal"];
    git(worktree, &args).is_ok_and(|s| !s.is_empty())
}

/// Si la rama local `branch` existe.
pub(crate) fn branch_exists(repo: &Path, branch: &str) -> bool {
    let name = format!("refs/heads/{branch}");
    git(repo, &["rev-parse", "--verify", "--quiet", &name]).is_ok()
}

/// Borra la rama solo si su trabajo ya está en la rama actual. Devuelve si la borró.
pub(crate) fn delete_if_integrated(repo: &Path, branch: &str) -> bool {
    integrated(repo, branch) && git(repo, &["branch", "-D", branch]).is_ok()
}

/// La rama en la que está `dir` (el repo principal o un worktree). Error si está en HEAD suelto.
pub(crate) fn current_branch(dir: &Path) -> Result<String, String> {
    let branch = git(dir, &["branch", "--show-current"])?;
    if branch.is_empty() {
        return Err(t("el repo no está en ninguna rama (HEAD suelto)").into());
    }
    Ok(branch)
}

/// Lo que hizo el agente en su rama.
#[derive(Debug, PartialEq)]
pub(crate) struct BranchSummary {
    /// Un commit por línea (`hash título`), solo los de la rama respecto de la del repo.
    pub(crate) commits: Vec<String>,
    /// `git diff --stat` de esos commits.
    pub(crate) stat: String,
    /// Si el worktree tiene cambios sin commitear.
    pub(crate) dirty: bool,
}

/// Resume la rama `branch` de un worktree: sus commits desde el merge-base con la rama del repo.
/// Es lento con ramas grandes: el orquestador lo llama desde un hilo.
pub(crate) fn branch_summary(
    repo: &Path,
    worktree: &Path,
    branch: &str,
) -> Result<BranchSummary, String> {
    let base = git(repo, &["merge-base", &current_branch(repo)?, branch])?;
    let range = format!("{base}..{branch}");
    let commits = git(repo, &["log", "--oneline", &range])?;
    Ok(BranchSummary {
        commits: commits.lines().map(String::from).collect(),
        stat: git(repo, &["diff", "--stat", &base, branch])?,
        dirty: !git(worktree, &["status", "--porcelain"])?.is_empty(),
    })
}

/// Lo que pide el botón «Fusionar»: como `merge_commits`, pero antes se niega si no habría nada
/// que decir con «fusionada»: cambios sin commitear en su worktree, o ningún commit propio.
pub(crate) fn merge_branch(repo: &Path, branch: &str) -> Result<(), String> {
    let tree = orion_worktrees(repo).into_iter().find(|(_, b)| b == branch);
    if tree.is_some_and(|(path, _)| is_dirty(&path)) {
        return Err(t("el agente tiene cambios sin commitear en su worktree").into());
    }
    let range = format!("HEAD..refs/heads/{branch}");
    if git(repo, &["rev-list", "--count", &range])? == "0" {
        return Err(t("la rama no tiene commits que fusionar").into());
    }
    merge_commits(repo, branch)
}

/// Fusiona `branch` en la rama del repo principal. Pide el checkout limpio; si hay conflicto,
/// deshace la fusión y devuelve el error: el repo queda como estaba.
/// ponytail: desde «Fusionar» corre en el hilo de la ventana; con hooks o LFS puede tardar y
/// convendría un hilo, como ya hace `integrate`.
fn merge_commits(repo: &Path, branch: &str) -> Result<(), String> {
    if !git(repo, &["status", "--porcelain"])?.is_empty() {
        return Err(
            t("el repo principal tiene cambios sin guardar: guárdalos antes de fusionar").into(),
        );
    }
    git(repo, &["merge", "--no-edit", branch]).map_err(|e| {
        let _ = git(repo, &["merge", "--abort"]);
        tf(
            "conflicto al fusionar, se deshizo la fusión ({e})",
            &[("e", &e)],
        )
    })?;
    Ok(())
}

/// Crea `feat/<name>` desde la rama actual de `repo` (con `-2`, `-3`… si ya existe), la deja
/// activa y le fusiona `branches` en ese orden. Con un conflicto se detiene (la fusión se deshace,
/// la rama queda con lo ya fusionado) y el error dice cuál rama chocó. Devuelve la rama creada.
/// ponytail: sin push ni PR ni comprobación del proyecto; eso lo corre quien integra.
pub(crate) fn integrate(repo: &Path, name: &str, branches: &[String]) -> Result<String, String> {
    if !git(repo, &["status", "--porcelain"])?.is_empty() {
        return Err(
            t("el repo principal tiene cambios sin guardar: guárdalos antes de integrar").into(),
        );
    }
    let name = slug(name);
    let mut target = format!("feat/{name}");
    for n in 2.. {
        if !branch_exists(repo, &target) {
            break;
        }
        target = format!("feat/{name}-{n}");
    }
    let before = current_branch(repo).ok();
    git(repo, &["checkout", "-q", "-b", &target])?;
    for (i, branch) in branches.iter().enumerate() {
        merge_commits(repo, branch).map_err(|e| {
            let mut message = tf(
                "{branch} no entró en {target} (ya entraron {i} de {total}): {e}",
                &[
                    ("branch", branch),
                    ("target", &target),
                    ("i", &i.to_string()),
                    ("total", &branches.len().to_string()),
                    ("e", &e),
                ],
            );
            if let Some(before) = &before {
                message += "\n";
                message += &tf(
                    "El repo quedó en {target}; para volver: git checkout {antes}",
                    &[("target", &target), ("antes", before)],
                );
            }
            message
        })?;
    }
    Ok(target)
}

/// Si el trabajo de `branch` ya está en la rama actual de `repo`, aunque haya entrado por
/// squash merge: es ancestro, o fusionarla no cambiaría el árbol de HEAD. Con HEAD suelto no hay
/// rama actual: siempre false.
pub(crate) fn integrated(repo: &Path, branch: &str) -> bool {
    if current_branch(repo).is_err() {
        return false;
    }
    // La ruta completa: un tag con el mismo nombre no debe contar.
    let branch = format!("refs/heads/{branch}");
    if git(repo, &["merge-base", "--is-ancestor", &branch, "HEAD"]).is_ok() {
        return true;
    }
    git(repo, &["rev-parse", "HEAD^{tree}"]).is_ok_and(|head| squashed(repo, &branch, &head))
}

/// Si fusionar `full_ref` con HEAD (de árbol `head`) no cambiaría ese árbol: su trabajo entró
/// por squash merge. En los dos sentidos, a la vez: un driver `merge=ours` daría el árbol de HEAD
/// aunque falte el trabajo.
fn squashed(repo: &Path, full_ref: &str, head: &str) -> bool {
    let same = |ours: &str, theirs: &str| {
        git(repo, &["merge-tree", "--write-tree", ours, theirs])
            .is_ok_and(|out| out.lines().next() == Some(head))
    };
    std::thread::scope(|s| {
        let back = s.spawn(|| same(full_ref, "HEAD"));
        same("HEAD", full_ref) && back.join().unwrap_or(false)
    })
}

/// Una rama local que ya está en la actual y se puede borrar.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Merged {
    pub(crate) branch: String,
    /// Su worktree de Orion, que se borra con ella.
    pub(crate) worktree: Option<PathBuf>,
}

/// Las ramas locales ya `integrated` que se pueden borrar sin perder nada. Quedan fuera la actual,
/// la principal (vista desde otra rama, `main` también figura como integrada) y las que están en un
/// worktree con cambios, en el checkout principal o en un worktree que no es de Orion. Tampoco las
/// de un worktree donde nunca se commiteó: es un agente recién lanzado.
/// No sabe qué worktrees tienen una pestaña abierta: esos los saca el Grafo (`Actions::deletable`),
/// que recibe las rutas en uso de `app`.
/// Lo común (rama actual, principal, ramas, las ya fusionadas por ancestro y el árbol de HEAD) se
/// pide una vez y a la vez; después cada rama se mira en su hilo, de a 8: un `git` cuesta mucho
/// más en arrancar que en responder.
pub(crate) fn merged_branches(repo: &Path) -> Vec<Merged> {
    let format = "--format=%(refname)%1f%(worktreepath)";
    let (current, default, text, ancestors, head) = std::thread::scope(|s| {
        let run = |args: &'static [&'static str]| s.spawn(move || git(repo, args));
        let default = run(&["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"]);
        let text = s.spawn(|| git(repo, &["for-each-ref", format, "refs/heads"]));
        let ancestors = run(&[
            "for-each-ref",
            "--merged=HEAD",
            "--format=%(refname)",
            "refs/heads",
        ]);
        let head = run(&["rev-parse", "HEAD^{tree}"]);
        let current = current_branch(repo);
        (
            current,
            joined(default),
            joined(text),
            joined(ancestors),
            joined(head),
        )
    });
    let (Ok(current), Ok(text), Ok(head)) = (current, text, head) else {
        return Vec::new();
    };
    let default = default.unwrap_or_default();
    let keep = [
        Some(current.as_str()),
        default.strip_prefix("refs/remotes/origin/"),
        Some("main"),
        Some("master"),
    ];
    let ancestors = ancestors.unwrap_or_default();
    let ancestors: std::collections::HashSet<&str> = ancestors.lines().collect();
    // (ref completa, rama, worktree), sin las que se conservan siempre.
    let candidates: Vec<(&str, &str, Option<PathBuf>)> = (text.lines())
        .filter_map(|line| {
            // Sin worktree el separador queda al final de la línea, y `git` puede recortarlo.
            let (full, path) = line.split_once('').unwrap_or((line, ""));
            let branch = full.strip_prefix("refs/heads/")?;
            let worktree = (!path.is_empty()).then(|| PathBuf::from(path));
            // En el checkout principal `.git` es una carpeta; en un worktree, un archivo.
            let foreign = worktree
                .as_ref()
                .is_some_and(|p| !branch.starts_with("orion/") || p.join(".git").is_dir());
            (!keep.contains(&Some(branch)) && !foreign).then_some((full, branch, worktree))
        })
        .collect();
    let deletable = |full: &str, worktree: &Option<PathBuf>| {
        // Primero lo que no corre git o corre uno solo.
        (ancestors.contains(full) || squashed(repo, full, &head))
            && worktree
                .as_ref()
                .is_none_or(|p| !is_dirty(p) && !never_moved(repo, full))
    };
    let mut merged = Vec::new();
    for chunk in candidates.chunks(8) {
        std::thread::scope(|s| {
            let checks: Vec<_> = (chunk.iter())
                .map(|(full, _, worktree)| s.spawn(|| deletable(full, worktree)))
                .collect();
            for ((_, branch, worktree), check) in chunk.iter().zip(checks) {
                if check.join().unwrap_or(false) {
                    merged.push(Merged {
                        branch: branch.to_string(),
                        worktree: worktree.clone(),
                    });
                }
            }
        });
    }
    merged
}

/// Si la rama sigue donde nació: su reflog tiene una sola entrada.
fn never_moved(repo: &Path, full_ref: &str) -> bool {
    git(repo, &["reflog", "show", "--format=%H", full_ref])
        .is_ok_and(|log| log.lines().count() == 1)
}

/// Borra las ramas confirmadas (y sus worktrees). Vuelve a mirar el repo antes: la que dejó de
/// cumplir las condiciones desde que se listó no se toca, y se avisa.
pub(crate) fn delete_merged(repo: &Path, confirmed: &[Merged]) -> Result<String, String> {
    let now = merged_branches(repo);
    let mut problems = String::new();
    for m in confirmed {
        let branch = &m.branch;
        let result = match &m.worktree {
            _ if !now.contains(m) => Err(t("cambió desde que se listó").into()),
            Some(path) => remove_worktree(repo, path, branch),
            None => Ok(delete_if_integrated(repo, branch)),
        };
        match result {
            Ok(true) => {}
            Ok(false) => problems += &format!("\n{branch}: {}", t("git no la borró")),
            Err(e) => problems += &format!("\n{branch}: {e}"),
        }
    }
    if problems.is_empty() {
        Ok(String::new())
    } else {
        Err(tf("Quedaron sin borrar:{lista}", &[("lista", &problems)]))
    }
}

/// Borra el worktree (con sus cambios sin guardar) y su rama, fusionada o no. Lo que ya no está
/// (la carpeta o la rama) cuenta como borrado: el resultado es el mismo.
/// ponytail: corre en el hilo de la ventana; con un `node_modules` o un `target/` tarda segundos
/// y convendría un hilo.
pub(crate) fn discard_worktree(repo: &Path, path: &Path, branch: &str) -> Result<(), String> {
    if path.exists() {
        git(
            repo,
            &["worktree", "remove", "--force", &path.to_string_lossy()],
        )?;
    } else {
        // La carpeta ya no está: que git olvide el registro, así la rama se puede borrar.
        let _ = git(repo, &["worktree", "prune"]);
    }
    if branch_exists(repo, branch) {
        git(repo, &["branch", "-D", branch])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn worktrees_get_their_own_folder_and_branch() {
        let base = std::env::temp_dir().join(format!("orion-wt-{}", std::process::id()));
        let repo = base.join("proyecto");
        std::fs::create_dir_all(&repo).unwrap();
        let run = |args: &[&str]| git(&repo, args).unwrap();
        run(&["init", "-q"]);
        run(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "x",
        ]);

        let first = create_worktree(&repo, "Mi Agente", None).unwrap();
        let second = create_worktree(&repo.join("."), "Mi Agente", None).unwrap();
        // Dentro de `<repo>/.orion/worktrees`. Se compara por componentes y ya resuelto: git puede devolver
        // la ruta con otra forma (en macOS /private/var en vez de /var; en Windows nombres cortos 8.3).
        assert!(first.ends_with(".orion/worktrees/mi-agente-1"), "{first:?}");
        let (first_real, repo_real) = (first.canonicalize().unwrap(), repo.canonicalize().unwrap());
        assert!(first_real.starts_with(repo_real), "{first_real:?}");
        assert_eq!(second.file_name().unwrap(), "mi-agente-2");
        // `.orion` no ensucia el repo principal ni toca su .gitignore.
        assert_eq!(git(&repo, &["status", "--porcelain"]).unwrap(), "");
        assert!(!repo.join(".gitignore").exists());
        assert_eq!(
            git(&second, &["branch", "--show-current"]).unwrap(),
            "orion/mi-agente-2"
        );
        // La rama se deduce de la carpeta: la banda del agente no vuelve a llamar a git.
        assert_eq!(
            worktree_branch(&second).as_deref(),
            Some("orion/mi-agente-2")
        );
        // Fuera de un repo, un error claro en vez de un worktree a medias.
        assert!(create_worktree(&std::env::temp_dir(), "x", None).is_err());

        // Limpieza: los dos worktrees se listan; el que tiene cambios sin guardar se conserva.
        assert_eq!(orion_worktrees(&repo).len(), 2);
        std::fs::write(second.join("nuevo.txt"), "sin guardar").unwrap();
        assert!(remove_worktree(&repo, &second, "orion/mi-agente-2").is_err());
        assert!(second.exists());
        assert_eq!(
            remove_worktree(&repo, &first, "orion/mi-agente-1"),
            Ok(true)
        );
        assert!(!first.exists());
        assert_eq!(orion_worktrees(&repo).len(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn worktreeinclude_copies_files_and_folders_but_never_from_outside() {
        let base = std::env::temp_dir().join(format!("orion-inc-{}", std::process::id()));
        let (root, wt) = (base.join("repo"), base.join("wt"));
        std::fs::create_dir_all(root.join("config/sub")).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(root.join(".env"), "A=1").unwrap();
        std::fs::write(root.join("config/sub/x.txt"), "x").unwrap();
        std::fs::write(base.join("afuera.txt"), "secreto").unwrap();
        let absoluta = base.join("afuera.txt");
        let lista = format!(
            "# comentario

.env
config
no-existe
../afuera.txt
{}
",
            absoluta.display()
        );
        std::fs::write(root.join(".worktreeinclude"), lista).unwrap();

        copy_included(&root, &wt);
        assert_eq!(std::fs::read_to_string(wt.join(".env")).unwrap(), "A=1");
        assert!(wt.join("config/sub/x.txt").is_file());
        assert!(!wt.join("no-existe").exists());
        // Nada se escribió fuera del worktree ni con la ruta absoluta.
        assert_eq!(std::fs::read_dir(&wt).unwrap().count(), 2);
        assert!(!wt.join("afuera.txt").exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn setup_runs_in_the_new_worktree() {
        let base = std::env::temp_dir().join(format!("orion-setup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("proyecto");
        std::fs::create_dir_all(repo.join(".orion")).unwrap();
        let run = |args: &[&str]| git(&repo, args).unwrap();
        run(&["init", "-q"]);
        run(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "x",
        ]);
        // Sirve en cmd y en sh: crea un archivo en la carpeta donde corre.
        std::fs::write(repo.join(SETUP_FILE), "echo ok> listo.txt\n").unwrap();

        let wt = create_worktree(&repo, "con setup", None).unwrap();
        assert_eq!(
            std::fs::read_to_string(wt.join("listo.txt"))
                .unwrap()
                .trim(),
            "ok"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    /// Un repo temporal con un commit, y un worktree de agente en `orion/a-1`.
    fn repo_with_agent(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("orion-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("proyecto");
        std::fs::create_dir_all(&repo).unwrap();
        for args in [
            &["init", "-q"][..],
            &["config", "user.name", "t"],
            &["config", "user.email", "t@t"],
        ] {
            git(&repo, args).unwrap();
        }
        std::fs::write(repo.join("a.txt"), "uno\n").unwrap();
        git(&repo, &["add", "."]).unwrap();
        git(&repo, &["commit", "-q", "-m", "base"]).unwrap();
        let wt = create_worktree(&repo, "a", None).unwrap();
        (base, repo, wt)
    }

    fn commit_file(dir: &Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).unwrap();
        git(dir, &["add", "."]).unwrap();
        git(dir, &["commit", "-q", "-m", &format!("cambia {file}")]).unwrap();
    }

    #[test]
    fn summary_lists_own_commits_and_dirty_state() {
        let (base, repo, wt) = repo_with_agent("sum");
        let branch = current_branch(&wt).unwrap();
        assert_eq!(branch, "orion/a-1");
        let empty = branch_summary(&repo, &wt, &branch).unwrap();
        assert!(empty.commits.is_empty() && empty.stat.is_empty() && !empty.dirty);
        commit_file(&wt, "b.txt", "hola\n");
        std::fs::write(wt.join("c.txt"), "sin commitear").unwrap();
        let s = branch_summary(&repo, &wt, &branch).unwrap();
        assert_eq!(s.commits.len(), 1);
        assert!(s.commits[0].ends_with("cambia b.txt"));
        assert!(s.stat.contains("b.txt"));
        assert!(s.dirty);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn merge_brings_the_agent_work() {
        let (base, repo, wt) = repo_with_agent("merge");
        commit_file(&wt, "b.txt", "hola\n");
        merge_branch(&repo, "orion/a-1").unwrap();
        assert!(repo.join("b.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn merge_refuses_a_dirty_main_checkout() {
        let (base, repo, wt) = repo_with_agent("dirty");
        commit_file(&wt, "b.txt", "hola\n");
        std::fs::write(repo.join("a.txt"), "editado\n").unwrap();
        let err = merge_branch(&repo, "orion/a-1").unwrap_err();
        assert!(err.contains("sin guardar"), "{err}");
        assert!(!repo.join("b.txt").exists());
        assert_eq!(git(&repo, &["status", "--porcelain"]).unwrap(), "M a.txt");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn merge_conflict_is_aborted() {
        let (base, repo, wt) = repo_with_agent("conflict");
        commit_file(&wt, "a.txt", "del agente\n");
        commit_file(&repo, "a.txt", "del repo\n");
        let err = merge_branch(&repo, "orion/a-1").unwrap_err();
        assert!(err.contains("conflicto"), "{err}");
        assert_eq!(git(&repo, &["status", "--porcelain"]).unwrap(), "");
        let kept = std::fs::read_to_string(repo.join("a.txt")).unwrap();
        assert_eq!(kept.trim(), "del repo");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn integrate_merges_in_order_and_stops_on_conflict() {
        let (base, repo, wt) = repo_with_agent("integrate");
        let wt2 = create_worktree(&repo, "b", None).unwrap();
        commit_file(
            &wt, "b.txt", "hola
",
        );
        commit_file(
            &wt2,
            "a.txt",
            "del otro
",
        );
        let both = ["orion/a-1".to_string(), "orion/b-1".to_string()];
        assert_eq!(integrate(&repo, "Mi plan", &both).unwrap(), "feat/mi-plan");
        assert_eq!(current_branch(&repo).unwrap(), "feat/mi-plan");
        assert!(integrated(&repo, "orion/a-1") && integrated(&repo, "orion/b-1"));
        // Con la rama ya tomada, una nueva; y un conflicto avisa cuál chocó y cuántas entraron.
        git(&repo, &["checkout", "-q", "-"]).unwrap();
        commit_file(
            &wt,
            "a.txt",
            "del agente
",
        );
        let err = integrate(&repo, "Mi plan", &both).unwrap_err();
        assert!(
            err.contains("orion/b-1") && err.contains("ya entraron 1 de 2"),
            "{err}"
        );
        assert_eq!(current_branch(&repo).unwrap(), "feat/mi-plan-2");
        assert_eq!(git(&repo, &["status", "--porcelain"]).unwrap(), "");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn integrated_detects_a_normally_merged_branch() {
        let (base, repo, wt) = repo_with_agent("integrated-merge");
        commit_file(&wt, "b.txt", "hola\n");
        assert!(!integrated(&repo, "orion/a-1"));
        merge_branch(&repo, "orion/a-1").unwrap();
        assert!(integrated(&repo, "orion/a-1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn integrated_detects_a_squash_merged_branch() {
        let (base, repo, wt) = repo_with_agent("integrated-squash");
        commit_file(&wt, "b.txt", "hola\n");
        commit_file(&wt, "c.txt", "dos\n");
        git(&repo, &["merge", "--squash", "orion/a-1"]).unwrap();
        git(&repo, &["commit", "-q", "-m", "squash"]).unwrap();
        assert!(integrated(&repo, "orion/a-1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn integrated_is_false_for_an_unmerged_commit() {
        let (base, repo, wt) = repo_with_agent("integrated-no");
        commit_file(&wt, "b.txt", "hola\n");
        assert!(!integrated(&repo, "orion/a-1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn integrated_is_false_on_conflict_detached_head_or_ours_driver() {
        let (base, repo, wt) = repo_with_agent("integrated-trampas");
        commit_file(&repo, "b.txt", "base\n");
        let main = current_branch(&repo).unwrap();
        git(&wt, &["merge", "-q", &main]).unwrap();
        commit_file(&wt, "b.txt", "agente\n");
        commit_file(&repo, "b.txt", "principal\n");
        assert!(!integrated(&repo, "orion/a-1"));
        git(&repo, &["config", "merge.ours.driver", "true"]).unwrap();
        std::fs::write(repo.join(".git/info/attributes"), "b.txt merge=ours\n").unwrap();
        assert!(!integrated(&repo, "orion/a-1"));
        // Con HEAD suelto, ni siquiera sobre la propia punta de la rama.
        git(&repo, &["checkout", "-q", "--detach", "orion/a-1"]).unwrap();
        assert!(!integrated(&repo, "orion/a-1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn free_branch_removes_a_clean_worktree_but_not_a_dirty_one() {
        let (base, repo, wt) = repo_with_agent("free-branch");
        std::fs::write(wt.join("nuevo.txt"), "sin guardar\n").unwrap();
        assert!(free_branch(&repo, "orion/a-1", &[]).is_err());
        assert!(wt.join("nuevo.txt").exists());
        std::fs::remove_file(wt.join("nuevo.txt")).unwrap();
        // Con una pestaña adentro no se toca, aunque esté limpio.
        assert!(free_branch(&repo, "orion/a-1", std::slice::from_ref(&wt)).is_err());
        assert!(wt.exists());
        free_branch(&repo, "orion/a-1", &[]).unwrap();
        assert!(!wt.exists());
        git(&repo, &["branch", "-d", "orion/a-1"]).unwrap();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_keeps_untracked_files_even_if_status_hides_them() {
        let (base, repo, wt) = repo_with_agent("remove-ocultos");
        git(&repo, &["config", "status.showUntrackedFiles", "no"]).unwrap();
        std::fs::write(wt.join("nuevo.txt"), "sin commitear").unwrap();
        assert!(is_dirty(&wt));
        assert!(remove_worktree(&repo, &wt, "orion/a-1").is_err());
        assert!(wt.join("nuevo.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_deletes_only_integrated_branches() {
        let (base, repo, wt) = repo_with_agent("remove-squash");
        commit_file(&wt, "b.txt", "hola\n");
        git(&repo, &["merge", "--squash", "orion/a-1"]).unwrap();
        git(&repo, &["commit", "-q", "-m", "squash"]).unwrap();
        assert_eq!(remove_worktree(&repo, &wt, "orion/a-1"), Ok(true));
        assert!(!branch_exists(&repo, "orion/a-1"));

        let other = create_worktree(&repo, "b", None).unwrap();
        commit_file(&other, "c.txt", "sin fusionar\n");
        assert_eq!(remove_worktree(&repo, &other, "orion/b-1"), Ok(false));
        assert!(!other.exists());
        assert!(branch_exists(&repo, "orion/b-1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn merged_branches_skips_current_main_and_dirty_worktrees() {
        let (base, repo, wt) = repo_with_agent("fusionadas");
        let main = current_branch(&repo).unwrap();
        commit_file(&wt, "b.txt", "hola\n");
        git(&repo, &["merge", "--squash", "orion/a-1"]).unwrap();
        git(&repo, &["commit", "-q", "-m", "squash"]).unwrap();
        let dirty = create_worktree(&repo, "b", None).unwrap();
        std::fs::write(dirty.join("nuevo.txt"), "sin commitear").unwrap();
        git(&repo, &["branch", "vieja"]).unwrap();
        git(&repo, &["checkout", "-q", "-b", "pendiente"]).unwrap();
        commit_file(&repo, "c.txt", "sin fusionar\n");
        git(&repo, &["checkout", "-q", "-b", "actual", &main]).unwrap();

        let found = merged_branches(&repo);
        let names: Vec<&str> = found.iter().map(|m| m.branch.as_str()).collect();
        assert_eq!(names, ["orion/a-1", "vieja"]);
        assert!(found[0].worktree.is_some() && found[1].worktree.is_none());

        // Se ensució después de listarla: se conservan el worktree y la rama.
        std::fs::write(wt.join("tarde.txt"), "x").unwrap();
        let err = delete_merged(&repo, &found).unwrap_err();
        assert!(err.contains("orion/a-1"), "{err}");
        assert!(wt.exists() && branch_exists(&repo, "orion/a-1"));
        assert!(!branch_exists(&repo, "vieja"));

        std::fs::remove_file(wt.join("tarde.txt")).unwrap();
        delete_merged(&repo, &merged_branches(&repo)).unwrap();
        assert!(!wt.exists() && !branch_exists(&repo, "orion/a-1"));
        for kept in [main.as_str(), "actual", "pendiente", "orion/b-1"] {
            assert!(branch_exists(&repo, kept), "{kept}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_fresh_worktree_is_not_offered_for_deletion() {
        let (base, repo, _wt) = repo_with_agent("recien");
        assert!(merged_branches(&repo).is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn merge_refuses_uncommitted_work_and_empty_branches() {
        let (base, repo, wt) = repo_with_agent("nada-que-fusionar");
        let err = merge_branch(&repo, "orion/a-1").unwrap_err();
        assert!(err.contains("no tiene commits"), "{err}");
        commit_file(&wt, "b.txt", "hola\n");
        std::fs::write(wt.join("c.txt"), "sin commitear").unwrap();
        let err = merge_branch(&repo, "orion/a-1").unwrap_err();
        assert!(err.contains("sin commitear"), "{err}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn free_branch_keeps_the_worktree_of_an_unmerged_branch() {
        let (base, repo, wt) = repo_with_agent("free-sin-fusionar");
        commit_file(&wt, "b.txt", "hola\n");
        free_branch(&repo, "orion/a-1", &[]).unwrap();
        assert!(wt.join("b.txt").exists());
        assert!(git(&repo, &["branch", "-d", "orion/a-1"]).is_err());
        assert!(wt.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn discard_succeeds_when_the_branch_or_folder_is_already_gone() {
        let (base, repo, wt) = repo_with_agent("discard-ya-no");
        // Ya integrada: `remove_worktree` se lleva la carpeta y la rama.
        assert_eq!(remove_worktree(&repo, &wt, "orion/a-1"), Ok(true));
        discard_worktree(&repo, &wt, "orion/a-1").unwrap();
        // Rama sin fusionar y la carpeta borrada a mano: se olvida el registro y se va la rama.
        let other = create_worktree(&repo, "b", None).unwrap();
        commit_file(&other, "c.txt", "x\n");
        std::fs::remove_dir_all(&other).unwrap();
        discard_worktree(&repo, &other, "orion/b-1").unwrap();
        assert!(!branch_exists(&repo, "orion/b-1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn discard_removes_worktree_and_branch() {
        let (base, repo, wt) = repo_with_agent("discard");
        commit_file(&wt, "b.txt", "hola\n");
        std::fs::write(wt.join("c.txt"), "sin commitear").unwrap();
        discard_worktree(&repo, &wt, "orion/a-1").unwrap();
        assert!(!wt.exists());
        assert!(git(&repo, &["rev-parse", "--verify", "orion/a-1"]).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
