//! Poner en marcha una subtarea y comprobar lo que dejó: su worktree (con las ramas de sus
//! dependencias), el comando que se escribe en la pestaña y la comprobación del proyecto.

use super::*;

use crate::agents::git;

/// El worktree de una subtarea, listo para su agente.
#[derive(Debug)]
pub(crate) struct Prepared {
    pub(crate) path: PathBuf,
    pub(crate) branch: String,
    /// El commit del que parte el agente (para saber después si hizo commits propios).
    pub(crate) base: String,
    /// Una fusión de sus dependencias que chocó y quedó a medias para que la resuelva el agente.
    pub(crate) conflict: Option<Conflict>,
}

/// Una fusión que chocó al juntar las ramas de las dependencias.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Conflict {
    /// La rama que chocó.
    pub(crate) branch: String,
    /// Los archivos con conflicto.
    pub(crate) files: Vec<String>,
    /// Las ramas que todavía faltan fusionar después de esa.
    pub(crate) rest: Vec<String>,
}

/// Un worktree para la subtarea `title` con el código de las ramas de sus dependencias: parte de la
/// primera y fusiona las demás. Si una fusión choca, no la deshace: queda a medias en el worktree
/// y el agente arranca con la instrucción de resolverla (`conflict_note`). Varias subtareas en
/// paralelo tocan seguido el mismo archivo (las rutas, el menú), y juntar eso es justo el trabajo
/// de la que depende de todas; deshacerlo la dejaba bloqueada, y «Reintentar» volvía a chocar.
/// Si falla otra cosa, se deshace la fusión, se borra el worktree y se devuelve el error.
pub(crate) fn prepare_worktree(
    repo: &Path,
    title: &str,
    deps: &[String],
) -> Result<Prepared, String> {
    let path = crate::agents::create_worktree(repo, title, deps.first().map(String::as_str))?;
    // Un error deja el worktree vacío: se borra para que «Reintentar» no los vaya juntando.
    let discard = |e: String| {
        if let Some(branch) = crate::agents::worktree_branch(&path) {
            let _ = crate::agents::remove_worktree(repo, &path, &branch);
        }
        e
    };
    let mut conflict = None;
    for (k, branch) in deps.iter().enumerate().skip(1) {
        let Err(e) = git(&path, &["merge", "--no-edit", branch]) else {
            continue;
        };
        let files = git(&path, &["diff", "--name-only", "--diff-filter=U"]).unwrap_or_default();
        let files: Vec<String> = files.lines().map(str::to_string).collect();
        if files.is_empty() {
            let _ = git(&path, &["merge", "--abort"]);
            return Err(discard(tf(
                "no pude fusionar {branch}: {e}",
                &[("branch", branch), ("e", &e)],
            )));
        }
        let rest = deps[k + 1..].to_vec();
        conflict = Some(Conflict {
            branch: branch.clone(),
            files,
            rest,
        });
        break;
    }
    let branch = git(&path, &["branch", "--show-current"]).map_err(discard)?;
    let base = git(&path, &["rev-parse", "HEAD"]).map_err(discard)?;
    Ok(Prepared {
        path,
        branch,
        base,
        conflict,
    })
}

/// Lo que se le dice primero al agente cuya fusión quedó a medias: qué chocó, cómo cerrarla y qué
/// ramas le faltan. Sin comillas invertidas: el prompt viaja entre comillas por la shell.
pub(crate) fn conflict_note(conflict: &Conflict) -> String {
    let mut note = format!(
        "Tu worktree arranca con una fusión a medias: al juntar la rama {} hubo conflictos en {}. \
         Lo primero es resolverlos conservando lo que aporta cada rama, y cerrar la fusión con \
         git add y git commit --no-edit.",
        conflict.branch,
        conflict.files.join(", ")
    );
    if !conflict.rest.is_empty() {
        note += &format!(
            " Después fusiona también {} con git merge --no-edit, resolviendo igual lo que choque.",
            conflict.rest.join(", ")
        );
    }
    note + " Recién entonces sigue con la tarea:"
}

/// Cuánto puede tardar una comprobación: más que eso, se da por colgada y se corta.
pub(super) const CHECK_LIMIT: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Corre `command` con la shell del sistema dentro de `dir`. Si falla, el final de su salida:
/// lo que importa (el error) queda al pie.
pub(crate) fn run_check(dir: &Path, command: &str) -> Result<(), String> {
    run_check_for(dir, command, CHECK_LIMIT)
}

/// `run_check` con un tope de tiempo: pasado `limit`, corta el comando (y lo que lanzó) y falla.
/// Sin ventana de consola: Orion es una app de ventana y `cmd` abriría una.
pub(super) fn run_check_for(
    dir: &Path,
    command: &str,
    limit: std::time::Duration,
) -> Result<(), String> {
    let (shell, flag) = if cfg!(windows) {
        ("cmd", "/C")
    } else {
        ("sh", "-c")
    };
    let mut child = crate::process::quiet(shell)
        .args([flag, command])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            tf(
                "no pude correr «{comando}»: {e}",
                &[("comando", command), ("e", &e.to_string())],
            )
        })?;
    // Las dos salidas se leen en hilos: si se llenara una mientras se espera, el comando se trabaría.
    fn drain(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            bytes
        })
    }
    let (out, err) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let start = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < limit => {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Ok(None) => {
                kill_tree(&mut child);
                // Sin esperar a los hilos: algo que lanzó puede seguir con la salida abierta.
                let minutes = limit.as_secs().div_ceil(60);
                return Err(tf(
                    "«{comando}» tardó más de {min} min y lo corté: revisa que no se quede \
                     esperando algo",
                    &[("comando", command), ("min", &minutes.to_string())],
                ));
            }
            Err(e) => {
                return Err(tf(
                    "no pude esperar a «{comando}»: {e}",
                    &[("comando", command), ("e", &e.to_string())],
                ));
            }
        }
    };
    if status.success() {
        return Ok(());
    }
    let join = |h: std::thread::JoinHandle<Vec<u8>>| h.join().unwrap_or_default();
    let (out, err) = (join(out), join(err));
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(&err)
    );
    Err(tail(&text, 8))
}

/// Corta un proceso y, en Windows, todo lo que lanzó (`cmd /C cargo test` deja vivo a cargo si
/// solo se corta `cmd`).
pub(super) fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        let pid = child.id().to_string();
        let _ = crate::process::quiet("taskkill")
            .args(["/PID", &pid, "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Las últimas `n` líneas con texto.
pub(super) fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Si `branch` tiene commits que no están en `base`. Ante un error de git, no.
pub(crate) fn has_commits(repo: &Path, base: &str, branch: &str) -> bool {
    git(repo, &["rev-list", "--count", &format!("{base}..{branch}")])
        .is_ok_and(|n| n.parse::<u32>().is_ok_and(|n| n > 0))
}

pub(super) fn program(p: &PlannerCli) -> Result<Command, String> {
    use crate::agents::{Located, locate};
    match locate(p.binary) {
        Some(Located::Ready(path)) => Ok(crate::process::quiet(&path.to_string_lossy())),
        Some(Located::Broken { missing }) => Err(tf(
            "la instalación de {name} está rota (falta {archivo}): reinstálala",
            &[
                ("name", &p.name),
                ("archivo", &missing.display().to_string()),
            ],
        )),
        None => Err(tf(
            "no encuentro {name} (`{binario}`)",
            &[("name", &p.name), ("binario", p.binary)],
        )),
    }
}

/// Lo que se escribe en la pestaña del subagente: la plantilla de su ejecutor con el prompt puesto,
/// que empieza por leer el mapa del proyecto (`map`, de `project_map`) si el repo tiene uno, y
/// sigue con la línea de archivos de la subtarea (`start_here`) si la tiene.
/// El prompt va en una línea (un salto de línea en la shell sería un Enter), sin comillas dobles
/// (cmd no las admite dentro de un argumento, y Windows PowerShell las pierde al pasarlas) y sin `!` ni `%`
/// (los shims .bat/.cmd pasan por cmd, que los expande). Sin `{prompt}` en la plantilla, va al final.
pub(crate) fn agent_command(
    shell: &crate::pty::ShellKind,
    subtask: &Subtask,
    catalog: &[Executor],
    map: Option<&str>,
) -> String {
    let intro = map.map(read_map_first).unwrap_or_default();
    // `split_whitespace` se lleva los espacios que sobren si falta alguna parte.
    let full = format!("{intro} {} {}", subtask.start_here, subtask.prompt);
    let prompt: String = full
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('"', "'")
        .replace(['!', '%'], "");
    let quoted = shell.quote_path(&prompt);
    let template = executor_template(subtask, catalog);
    if template.contains("{prompt}") {
        template.replace("{prompt}", &quoted)
    } else {
        format!("{template} {quoted}")
    }
}

/// La plantilla del ejecutor de `subtask`; un id que no está en el catálogo se toma por un modelo
/// de Claude Code.
fn executor_template(subtask: &Subtask, catalog: &[Executor]) -> String {
    (catalog.iter())
        .find(|e| e.id == subtask.executor)
        .map_or_else(
            || format!("claude --model {} {{prompt}}", subtask.executor),
            |e| e.command.clone(),
        )
}

/// `command` con el id de sesión fijado, si su programa deja fijarlo (`launch_with_id` en
/// `PROVIDERS`): el flag va justo después del programa, así que `claude --model x P` queda
/// `claude --session-id ID --model x P`. `None` si el programa no lo admite.
/// ponytail: solo los de `PROVIDERS`; un `[[agent]]` con su propio `launch_with_id` no entra.
pub(crate) fn with_session_id(command: &str, id: &str) -> Option<String> {
    let (program, rest) = command.split_once(' ').unwrap_or((command, ""));
    let template = crate::agents::PROVIDERS
        .iter()
        .find(|p| p.command == program)?
        .launch_with_id?;
    let flags = crate::agents::launch_command_with_id(template, id);
    let flags = flags.strip_prefix(program)?.trim();
    Some(format!("{program} {flags} {rest}").trim_end().to_string())
}

/// Un id de sesión nuevo para `subtask`, si su ejecutor deja fijarlo.
pub(crate) fn new_session_for(subtask: &Subtask, catalog: &[Executor]) -> Option<String> {
    with_session_id(&executor_template(subtask, catalog), "x")?;
    Some(crate::agents::new_session_id())
}

/// `agent_command` con el id de sesión `id` fijado, si hay.
pub(crate) fn agent_command_with_id(
    shell: &crate::pty::ShellKind,
    subtask: &Subtask,
    catalog: &[Executor],
    map: Option<&str>,
    id: Option<&str>,
) -> String {
    let command = agent_command(shell, subtask, catalog, map);
    id.and_then(|id| with_session_id(&command, id))
        .unwrap_or(command)
}
