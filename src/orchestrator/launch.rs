//! Poner en marcha una subtarea y comprobar lo que dejó: su worktree (con las ramas de sus
//! dependencias), la tarea que le deja en `.orion/task.md`, el comando que se escribe en la
//! pestaña y la comprobación del proyecto.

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
/// ramas le faltan.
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
    note + " Recién entonces sigue con la tarea."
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

/// Dónde deja Orion la tarea de cada subtarea, relativo a su worktree. Va en un archivo y no en
/// la línea de comandos: conserva sus saltos de línea y sus comillas, no hay que quitarle `!` ni
/// `%`, no lo corta el límite de los shims .cmd (cerca de 8000 caracteres) y el agente puede
/// volver a leerlo cuando se pierde.
pub(crate) const TASK_FILE: &str = ".orion/task.md";

/// Lo que se escribe en la pestaña del agente de una subtarea: siempre lo mismo, la tarea está en
/// `TASK_FILE`.
pub(crate) const TASK_PROMPT: &str =
    "Tu tarea está en .orion/task.md: léelo entero antes de empezar y haz lo que pide.";

/// El límite de cada subtarea, al pie de su tarea.
pub(crate) const SCOPE: &str = "Haz solo lo que pide esta tarea, sin cambios de más: si el plan tiene otras \
                     partes, las hacen otros agentes.";

/// Indicación al pie de «Archivos» para consultar dependencias sin escanear todo el repo.
const GRAPH_QUERY_HINT: &str = "Para consultar dependencias entrantes y salientes de un archivo \
    sin escanear todo el repo, corre `orion graph query <archivo>` en la terminal.";

/// El texto de `TASK_FILE`: una sección por parte, y solo las que tienen algo. Primero lo que hay
/// que hacer antes que nada (cerrar la fusión que chocó, leer el mapa `map`), después la tarea,
/// sus archivos (`start_here`), lo que dejaron sus dependencias (`deps`, de `dependency_notes`),
/// cómo verificarla (`check`, de `.orion/check`) y lo común del proyecto (`common`, de
/// `.orion/instructions.md`).
pub(crate) fn task_text(
    s: &Subtask,
    map: Option<&str>,
    conflict: Option<&Conflict>,
    deps: &str,
    check: Option<&str>,
    common: Option<&str>,
) -> String {
    let first: Vec<String> = (conflict.map(conflict_note).into_iter())
        .chain(map.map(read_map_first))
        .collect();
    let verify = check.map_or_else(String::new, |c| {
        format!(
            "Antes del commit corre esto en la raíz del worktree y arregla lo que falle:\n\n\
             ```\n{c}\n```\n\nOrion lo vuelve a correr cuando terminas: si falla, tu trabajo no \
             se aprueba."
        )
    });
    let files = match s.start_here.trim() {
        "" => GRAPH_QUERY_HINT.to_string(),
        start => format!("{start}\n\n{GRAPH_QUERY_HINT}"),
    };
    let sections = [
        ("Antes de empezar", first.join("\n\n")),
        // Sin esto, un agente "completa" la tarea tocando lo que el plan le dio a otra subtarea.
        ("Tarea", format!("{}\n\n{SCOPE}", s.prompt.trim())),
        ("Archivos", files),
        ("Lo que ya está hecho", deps.trim().to_string()),
        ("Cómo verificar", verify),
        ("Al terminar", COMMIT_REQUEST.to_string()),
        (
            "Del proyecto",
            common.unwrap_or_default().trim().to_string(),
        ),
    ];
    let mut text = format!("# {}\n", s.title.trim());
    for (title, body) in sections.iter().filter(|(_, body)| !body.is_empty()) {
        text += &format!("\n## {title}\n\n{body}\n");
    }
    text
}

/// Lo que dejaron las dependencias de una subtarea, para que su agente sepa qué código nuevo trae
/// su worktree sin leer diffs a ciegas: por cada una (título, rama, commit del que partió), el
/// asunto de sus commits y cómo ver el detalle.
pub(crate) fn dependency_notes(repo: &Path, deps: &[(String, String, String)]) -> String {
    let mut text = String::new();
    for (title, branch, base) in deps {
        let range = format!("{base}..{branch}");
        let log = git(repo, &["log", "--format=- %s", &range]).unwrap_or_default();
        text += &format!(
            "Tu worktree trae el trabajo de «{title}» (rama {branch}). Sus commits:\n\n{log}\n\n\
             El detalle: git log -p {range}\n\n"
        );
    }
    text
}

/// Escribe `text` en el `TASK_FILE` de `worktree`. La carpeta `.orion` del worktree lleva un
/// `.gitignore` con `*` (como `setup.log`): la tarea no ensucia el `git status` ni entra en un
/// commit, y el worktree se puede borrar.
/// ponytail: si el repo ya sigue su propio `.orion/.gitignore`, no se toca, y task.md podría verse
/// como archivo nuevo.
pub(crate) fn write_task(worktree: &Path, text: &str) -> Result<(), String> {
    let file = worktree.join(TASK_FILE);
    let dir = file.parent().unwrap_or(worktree);
    let failed = |e: std::io::Error| {
        tf(
            "no pude crear {ruta}: {e}",
            &[("ruta", &file.display().to_string()), ("e", &e.to_string())],
        )
    };
    std::fs::create_dir_all(dir).map_err(failed)?;
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "*\n").map_err(failed)?;
    }
    std::fs::write(&file, text).map_err(failed)
}

/// Lo que se escribe en la pestaña de un agente: la plantilla del ejecutor `executor` con `prompt`
/// puesto. El prompt va en una línea (un salto de línea en la shell sería un Enter), sin comillas
/// dobles (cmd no las admite dentro de un argumento, y Windows PowerShell las pierde al pasarlas) y
/// sin `!` ni `%` (los shims .bat/.cmd pasan por cmd, que los expande). Sin `{prompt}` en la
/// plantilla, va al final. Fuera del catálogo, `executor` es un modelo de Claude.
pub(crate) fn agent_command(
    shell: &crate::pty::ShellKind,
    executor: &str,
    catalog: &[Executor],
    prompt: &str,
) -> String {
    let prompt: String = prompt
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('"', "'")
        .replace(['!', '%'], "");
    let quoted = shell.quote_path(&prompt);
    let template = (catalog.iter()).find(|e| e.id == executor).map_or_else(
        || format!("claude --model {executor} {{prompt}}"),
        |e| e.command.clone(),
    );
    if template.contains("{prompt}") {
        template.replace("{prompt}", &quoted)
    } else {
        format!("{template} {quoted}")
    }
}
