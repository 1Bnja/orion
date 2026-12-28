//! Orquestador: le das una tarea, Claude Code la divide en subtareas y elige un ejecutor para cada una;
//! después Orion abre una pestaña de agente por subtarea, cada una en su propio git worktree.
//! Si una subtarea necesita el código de otra (`after`), espera a que esa termine con commit y
//! arranca desde su rama: el plan avanza por rondas.
//!
//! Planifica un CLI sin ventana, con tu misma sesión (sin API key ni librerías de red): `claude -p`
//! con un esquema JSON para que la respuesta venga validada, o Gemini/Codex/Qwen con el esquema en
//! las instrucciones. Solo pueden leer el repo: no editan nada.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::agents::{PROVIDERS, slug};
use crate::config::{Executor, Settings};
use crate::file_graph::FileGraph;
use crate::i18n::{t, tf};

mod catalog;
mod launch;
pub(crate) use catalog::*;
pub(crate) use launch::*;

/// Más que esto ya no se puede seguir en pestañas (ni conviene gastar tanto de una vez).
pub(crate) const MAX_SUBTASKS: usize = 6;

/// Cuántos archivos puede nombrar el planificador por subtarea.
const MAX_PLANNED_FILES: usize = 6;
/// Cuántas rutas lleva como máximo la línea de archivos del prompt (las propias y sus vecinas).
const MAX_PROMPT_FILES: usize = 8;

#[derive(serde::Deserialize, serde::Serialize, Clone, PartialEq, Debug, Default)]
pub(crate) struct Subtask {
    /// Corto: da nombre a la rama y la carpeta del worktree.
    pub(crate) title: String,
    /// Lo que recibe el agente: tiene que entenderse sin ver las otras subtareas.
    pub(crate) prompt: String,
    /// El `id` de un ejecutor del catálogo.
    pub(crate) executor: String,
    /// Índices (desde 0) de subtareas anteriores cuyo código necesita: arranca cuando terminan.
    #[serde(default)]
    pub(crate) after: Vec<usize>,
    /// Los archivos que va a cambiar o crear, rutas desde la raíz.
    #[serde(default)]
    pub(crate) files: Vec<String>,
    /// La línea «Empieza por: …» de su prompt (la arma `map_files`); vacía si no hay archivos.
    #[serde(default)]
    pub(crate) start_here: String,
    /// "simple" o "compleja", según el planificador: con eso `suggest_executors` cambia el
    /// ejecutor. Vacío (u otra cosa) = se respeta el que vino.
    #[serde(default)]
    pub(crate) level: String,
    /// Se aprueba sola si su agente termina bien, con commits y pasando la comprobación: no
    /// espera a «Aprobar». Se elige por ronda en la ventana (`Intent::Auto`).
    #[serde(default)]
    pub(crate) auto: bool,
}

/// Preselecciona en cada subtarea el ejecutor que prefieres para su dificultad. Si no elegiste
/// ninguno, o el elegido no está en `offered` (apagado o sin instalar), queda el del planificador.
pub(crate) fn suggest_executors(
    plan: &mut [Subtask],
    offered: &[String],
    simple: &str,
    complex: &str,
) {
    for s in plan {
        let preferred = match s.level.as_str() {
            "simple" => simple,
            "compleja" => complex,
            _ => continue,
        };
        if offered.iter().any(|id| id == preferred) {
            s.executor = preferred.into();
        }
    }
}

/// El esquema que `claude -p` hace cumplir a la respuesta.
fn schema(executors: &[Executor]) -> String {
    let models: Vec<String> = (executors.iter())
        .map(|e| serde_json::Value::from(e.id.as_str()).to_string())
        .collect();
    format!(
        r#"{{"type":"object","properties":{{"subtasks":{{"type":"array","minItems":1,"maxItems":{MAX_SUBTASKS},"items":{{"type":"object","properties":{{"title":{{"type":"string","maxLength":40}},"prompt":{{"type":"string"}},"executor":{{"type":"string","enum":[{}]}},"after":{{"type":"array","items":{{"type":"integer","minimum":0}}}},"files":{{"type":"array","maxItems":{MAX_PLANNED_FILES},"items":{{"type":"string"}}}},"level":{{"type":"string","enum":["simple","compleja"]}}}},"required":["title","prompt","executor"]}}}}}},"required":["subtasks"]}}"#,
        models.join(",")
    )
}

/// Lo primero que se le pide a cada agente. Va en el prompt y no en el archivo que su CLI busque
/// por su cuenta, porque cada uno busca un nombre distinto (`CLAUDE.md`, `GEMINI.md`…) y algunos
/// ninguno: así todos arrancan del mismo mapa, y al ser el mismo texto entra en la caché de prompts.
fn read_map_first(map: &str) -> String {
    format!(
        "Antes de empezar, lee {map} en la raíz del repo: tiene la estructura y las convenciones \
         del proyecto, y lo que diga ahí manda sobre tus costumbres."
    )
}

/// El texto del proyecto que va al final del prompt de cada subtarea, relativo a la raíz del repo.
/// Se lee de la carpeta principal, no del worktree: no hace falta que git lo siga.
pub(crate) const INSTRUCTIONS_FILE: &str = ".orion/instructions.md";

/// Lo que dice `INSTRUCTIONS_FILE`; `None` si no está, no se puede leer o está vacío.
/// ponytail: viaja entero en la línea de comandos (los shims .cmd cortan cerca de 8000
/// caracteres); si alguien escribe tanto, habrá que pedirle al agente que lea el archivo.
pub(crate) fn project_instructions(repo: &Path) -> Option<String> {
    read_trimmed(&repo.join(INSTRUCTIONS_FILE))
}

/// El comando que comprueba el trabajo de cada subtarea (p. ej. `cargo clippy --all-targets -- -D
/// warnings && cargo test`), relativo a la raíz del repo. Sin archivo no se comprueba nada.
pub(crate) const CHECK_FILE: &str = ".orion/check";

/// Lo que dice `CHECK_FILE`; `None` si no está o está vacío.
pub(crate) fn project_check(repo: &Path) -> Option<String> {
    read_trimmed(&repo.join(CHECK_FILE))
}

/// El comando que levanta la app (p. ej. `cargo run`, `npm run dev`), relativo a la raíz del
/// repo o del worktree. Sin archivo no se escribe nada en la terminal.
pub(crate) const RUN_FILE: &str = ".orion/run";

/// Lo que dice `RUN_FILE` en `dir`; `None` si no está o está vacío.
pub(crate) fn project_run(dir: &Path) -> Option<String> {
    read_trimmed(&dir.join(RUN_FILE))
}

fn read_trimmed(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    // El Bloc de notas puede dejar un BOM, que `trim` no quita.
    let text = text.trim_start_matches('\u{feff}').trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Las instrucciones para el planificador, con la tarea al final. `graph_digest` aporta un resumen
/// compacto del grafo de dependencias cuando está disponible, y `schema` va en el texto para los
/// CLIs que no pueden hacerlo cumplir.
fn instructions(
    task: &str,
    executors: &[Executor],
    map: Option<&str>,
    graph_digest: Option<&str>,
    schema: Option<&str>,
) -> String {
    let answer = schema.map_or_else(String::new, |s| {
        format!(
            "Responde SOLO con un objeto JSON, sin texto ni bloques de código alrededor, que cumpla \
             este esquema:\n{s}\n"
        )
    });
    let models: Vec<String> = (executors.iter())
        .map(|e| format!("- {}: {}", e.id, e.use_for))
        .collect();
    let map_note = map.map_or_else(String::new, |m| {
        format!(
            "El repo tiene {m} en la raíz, con su estructura y sus convenciones: léelo antes de \
             dividir la tarea. No lo repitas en los prompts, que cada agente lo lee igual.\n"
        )
    });
    let graph_note = graph_digest
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map_or_else(String::new, |d| {
            format!("Resumen del grafo de dependencias del repo:\n{d}\n")
        });
    format!(
        "Eres el planificador de Orion. Divide la tarea de abajo en subtareas que distintos agentes \
         hagan en paralelo, cada uno en su propia rama de git. Prefiere subtareas independientes. \
         Si la tarea no se puede dividir, devuelve una sola subtarea.\n\
         Más vale pocas subtareas bien cortadas que muchas chicas: cada agente arranca de cero y \
         vuelve a pagar el contexto inicial.\n\
         Puedes leer el repositorio para planificar mejor, pero no cambies nada.\n\
         Para cada subtarea: un título corto (unas 4 palabras), un prompt completo que se entienda \
         solo, y el ejecutor más barato que la haga bien, según para qué sirve cada uno:\n{}\n\
         Si la tarea pide un ejecutor concreto para una parte, usa ese: lo eligió el usuario.\n\
         `level`: \"simple\" (textos, tests puntuales, cambios mecánicos o acotados) o \"compleja\" \
         (diseño, arquitectura, problemas difíciles). Ponlo en cada subtarea, salvo en las que \
         tengan un ejecutor pedido por la tarea.\n\
         `after` (opcional): los índices, desde 0, de subtareas ANTERIORES cuyo código necesita de \
         verdad (por ejemplo, usa una función que otra crea). Esa subtarea arranca cuando aquellas \
         terminan, desde sus ramas. Úsalo solo cuando haga falta: cada `after` hace esperar.\n\
         `files`: los archivos que la subtarea va a cambiar o crear, rutas desde la raíz. Solo los \
         que de verdad tocará.\n\
         Cada prompt tiene que nombrar las funciones y los tipos que hay que cambiar: lo que \
         leíste no les llega a los agentes.\n\
         {map_note}{graph_note}Si conviene, la última subtarea puede ser una revisión del conjunto que dependa de las demás.\n\
         Escribe títulos y prompts en el idioma de la tarea.\n{answer}\nTarea:\n{task}",
        models.join("\n"),
    )
}

/// Lo que se adjunta a la tarea con el «+» de su caja (o, una imagen, pegándola).
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Attachment {
    /// Una captura o imagen: una ruta absoluta (las pegadas se guardan como PNG en temp).
    Image(PathBuf),
    /// Un archivo o una carpeta del proyecto, relativos a su raíz: así valen igual en cada
    /// worktree. Si se eligió algo de fuera del repo, queda la ruta absoluta.
    File(PathBuf),
    Folder(PathBuf),
    /// Un documento de fuera del repo (una especificación, notas): una ruta absoluta.
    Document(PathBuf),
    /// Un issue, un PR o una página de referencia.
    Link(String),
}

impl Attachment {
    /// Lo que se muestra y se le pasa al planificador.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Image(p) | Self::File(p) | Self::Folder(p) | Self::Document(p) => {
                p.display().to_string()
            }
            Self::Link(url) => url.clone(),
        }
    }

    /// Un archivo o carpeta elegido en `dir` (el repo), relativo a él si está adentro.
    pub(crate) fn in_project(dir: &Path, path: PathBuf, folder: bool) -> Self {
        let path = path
            .strip_prefix(dir)
            .map(Path::to_path_buf)
            .unwrap_or(path);
        if folder {
            Self::Folder(path)
        } else {
            Self::File(path)
        }
    }
}

/// La tarea tal como la recibe el planificador: el texto y, por tipo, lo adjuntado. Las imágenes y
/// los documentos van con su ruta absoluta (los agentes corren en worktrees de otra carpeta); los
/// archivos del proyecto, relativos a la raíz, que es la misma en cada worktree. Sin adjuntos, es
/// el mismo texto.
pub(crate) fn with_attachments(task: &str, attached: &[Attachment]) -> String {
    let section = |title: &str, keep: fn(&Attachment) -> bool| {
        let list: Vec<String> = (attached.iter())
            .filter(|a| keep(a))
            .map(|a| format!("- {}", a.text()))
            .collect();
        (!list.is_empty()).then(|| format!("{title}\n{}", list.join("\n")))
    };
    let sections: Vec<String> = [
        section(
            "Imágenes adjuntas (léelas con tu herramienta de leer archivos):",
            |a| matches!(a, Attachment::Image(_)),
        ),
        section(
            "Archivos y carpetas del proyecto a tener en cuenta (rutas desde la raíz del repo):",
            |a| matches!(a, Attachment::File(_) | Attachment::Folder(_)),
        ),
        section("Documentos adjuntos (léelos antes de planificar):", |a| {
            matches!(a, Attachment::Document(_))
        }),
        section("Enlaces de referencia:", |a| {
            matches!(a, Attachment::Link(_))
        }),
    ]
    .into_iter()
    .flatten()
    .collect();
    if sections.is_empty() {
        return task.to_string();
    }
    format!(
        "{task}\n\n{}\nSi una subtarea necesita algo de esto, pon su ruta o su enlace en su prompt.",
        sections.join("\n\n")
    )
}

/// El `claude -p` que está planificando, para poder cortarlo al cancelar (si no, sigue gastando uso).
pub(crate) type Planner = Arc<Mutex<Option<Child>>>;

/// Corta la planificación en curso, si hay una.
pub(crate) fn cancel(planner: &Planner) {
    if let Some(mut child) = planner.lock().unwrap().take() {
        // Los CLIs son shims `.cmd` en Windows: cortar solo `cmd.exe` deja a `node` gastando uso.
        kill_tree(&mut child);
    }
}

/// Pide el plan para `task`, trabajando en `dir`. Tarda (segundos o minutos): va en un hilo aparte.
/// Mientras corre, el proceso queda en `planner` para que `cancel` pueda cortarlo.
/// `catalog` es el catálogo completo: se ofrecen solo los ejecutores instalados, y esos ids vuelven
/// junto al plan para que la ventana deje cambiar el de cada subtarea por otro de la misma lista.
pub(crate) fn plan(
    task: &str,
    dir: &Path,
    planner_cli: &PlannerCli,
    planner: &Planner,
    catalog: &[Executor],
    graph: Option<&FileGraph>,
) -> Result<(Vec<Subtask>, Vec<String>), String> {
    let executors = installed(catalog);
    let (schema, name) = (schema(&executors), planner_cli.name.as_str());
    // Claude y Antigravity hacen cumplir el esquema y lo devuelven en `structured_output`.
    let enforced = matches!(planner_cli.binary, "claude" | "agy");
    let map = crate::project_map::find(dir);
    let digest = graph.map(|g| crate::file_graph::planner_digest(g, 8));
    let prompt = instructions(
        task,
        &executors,
        map,
        digest.as_deref(),
        (!enforced).then_some(schema.as_str()),
    );
    let mut cmd = program(planner_cli)?;
    cmd.args(planner_args(planner_cli, &schema));
    // Todos los planificadores reciben el prompt por stdin (evita límites y comillas de Windows).
    let mut child = cmd
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            tf(
                "no pude abrir {name} ({e})",
                &[("name", name), ("e", &e.to_string())],
            )
        })?;
    // La tarea va por stdin: en Windows, los shims .cmd tienen reglas de comillas delicadas para los argumentos.
    if let Some(mut stdin) = child.stdin.take() {
        if let Err(e) = stdin.write_all(prompt.as_bytes()) {
            kill_tree(&mut child); // si no, queda huérfano: todavía no está en `planner`
            return Err(e.to_string());
        }
        drop(stdin); // cerrarlo: así el CLI sabe que el prompt terminó
    }
    let (mut out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    *planner.lock().unwrap() = Some(child);
    // Leer hasta que termine (o lo maten). stderr en su hilo: si se llenara mientras esperamos
    // stdout, claude quedaría bloqueado escribiendo y nunca terminaría.
    let stderr = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = err.read_to_string(&mut text);
        text
    });
    let mut stdout = String::new();
    let _ = out.read_to_string(&mut stdout);
    let stderr = stderr.join().unwrap_or_default();
    let Some(mut child) = planner.lock().unwrap().take() else {
        return Err(t("cancelado").into()); // `cancel` se lo llevó
    };
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() && stdout.trim().is_empty() {
        return Err(tf(
            "{name} falló: {error}",
            &[("name", name), ("error", stderr.trim())],
        ));
    }
    let offered = executors.iter().map(|e| e.id.clone()).collect();
    let subtasks = if enforced {
        parse_plan(&stdout, &executors, name).map_err(|err| {
            let detail = stderr.trim();
            if err == tf("{name} no devolvió un plan", &[("name", name)]) && !detail.is_empty() {
                format!("{err}: {detail}")
            } else {
                err
            }
        })
    } else {
        parse_text_plan(&stdout, &executors, name)
    };
    subtasks.map(|subtasks| (subtasks, offered))
}

/// Los argumentos del planificador, sin el programa. El prompt llega siempre por stdin.
fn planner_args(p: &PlannerCli, schema: &str) -> Vec<String> {
    let model = p.model.as_deref();
    let args: Vec<&str> = match p.binary {
        "claude" => {
            let mut args = vec!["-p", "--model", model.unwrap_or("opus")];
            args.extend(["--output-format", "json", "--json-schema", schema]);
            // Solo leer. Y sin MCP ni skills: cargarlos multiplica el contexto (y lo que cuesta)
            // sin ayudar a planificar.
            args.extend(["--tools", "Read,Glob,Grep", "--strict-mcp-config"]);
            args.extend(["--disable-slash-commands", "--no-session-persistence"]);
            args
        }
        // `-` = el prompt llega por stdin; la respuesta final sale por stdout y el progreso por stderr.
        "codex" => {
            let mut args = vec!["exec"];
            if let Some(model) = model {
                args.extend(["-m", model]);
            }
            args.extend(["--sandbox", "read-only", "-"]);
            args
        }
        // `--agent plan` es el agente de solo lectura de OpenCode. No hace cumplir el esquema:
        // va en el texto y se lee con `parse_text_plan`.
        "opencode" => {
            let mut args = vec!["run"];
            if let Some(model) = model {
                args.extend(["-m", model]);
            }
            args.extend(["--agent", "plan"]);
            args
        }
        // Sin `-p`, `agy` lee el prompt por stdin. No se pasa `--disable-slash-commands` porque
        // desactiva `--mode plan` en `agy`. `--sandbox` y `--settings` con `command(*)` permiten
        // explorar el repo con comandos (listar o buscar archivos) sin chocar con la denegación
        // automática de permisos en modo headless.
        "agy" => {
            let mut args = vec![
                "--mode",
                "plan",
                "--sandbox",
                "--settings",
                r#"{"permissions":{"allow":["command(*)"]}}"#,
            ];
            if let Some(model) = model {
                args.extend(["--model", model]);
            }
            args.extend(["--output-format", "json", "--json-schema", schema]);
            args
        }
        // Gemini y Qwen (su fork): `-p` es headless y se suma a lo que llega por stdin.
        _ => {
            let mut args = Vec::new();
            if let Some(model) = model {
                args.extend(["-m", model]);
            }
            args.extend(["--approval-mode", "plan", "-p", "Responde"]);
            args
        }
    };
    args.into_iter().map(String::from).collect()
}

/// Lee lo que imprime `claude -p` o `agy` con `--output-format json`: el plan viene en
/// `structured_output`; si falta (por ejemplo cuando el CLI no pudo validar el esquema pero dejó
/// el JSON en `response`/`result`), intenta extraerlo del texto con `parse_text_plan`.
/// Claude marca el fallo con `is_error` + `result`; agy, con `status` + `error`.
fn parse_plan(stdout: &str, executors: &[Executor], name: &str) -> Result<Vec<Subtask>, String> {
    #[derive(serde::Deserialize)]
    struct Output {
        #[serde(default)]
        is_error: bool,
        #[serde(default)]
        result: Option<String>,
        #[serde(default)]
        response: Option<String>,
        #[serde(default)]
        status: Option<String>,
        #[serde(default)]
        error: Option<serde_json::Value>,
        structured_output: Option<serde_json::Value>,
    }
    let output: Output = serde_json::from_str(stdout.trim()).map_err(|e| {
        tf(
            "no entendí la respuesta de {name} ({e})",
            &[("name", name), ("e", &e.to_string())],
        )
    })?;
    if output.is_error || output.status.as_ref().is_some_and(|s| s != "SUCCESS") {
        let why = match (output.result, output.error, output.status) {
            (Some(r), _, _) => r,
            (_, Some(serde_json::Value::String(e)), _) => e,
            (_, Some(e), _) => e.to_string(),
            (_, _, s) => s.unwrap_or_default(),
        };
        return Err(tf(
            "{name} no pudo planificar: {why}",
            &[("name", name), ("why", &why)],
        ));
    }
    if let Some(value) = output.structured_output
        && !value.is_null()
        && let Ok(plan) = serde_json::from_value::<Plan>(value)
    {
        return check(plan.subtasks, executors);
    }
    if let Some(text) = output
        .response
        .as_deref()
        .or(output.result.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return parse_text_plan(text, executors, name);
    }
    Err(tf("{name} no devolvió un plan", &[("name", name)]))
}

#[derive(serde::Deserialize)]
struct Plan {
    subtasks: Vec<Subtask>,
}

/// Lo que imprime un CLI sin esquema: texto con el JSON adentro (a veces entre ```json y ```).
fn parse_text_plan(
    stdout: &str,
    executors: &[Executor],
    name: &str,
) -> Result<Vec<Subtask>, String> {
    let json = match (stdout.find('{'), stdout.rfind('}')) {
        (Some(a), Some(b)) if a < b => &stdout[a..=b],
        _ => {
            let why = stdout.trim();
            let message = tf("{name} no devolvió un plan", &[("name", name)]);
            return Err(format!("{message}: {why}"));
        }
    };
    let plan: Plan = serde_json::from_str(json).map_err(|e| {
        tf(
            "no entendí la respuesta de {name} ({e})",
            &[("name", name), ("e", &e.to_string())],
        )
    })?;
    check(plan.subtasks, executors)
}

/// Lo mismo para todos los planificadores: el comando que se lanza sale de acá.
fn check(subtasks: Vec<Subtask>, executors: &[Executor]) -> Result<Vec<Subtask>, String> {
    let subtasks: Vec<Subtask> = subtasks.into_iter().take(MAX_SUBTASKS).collect();
    if subtasks.is_empty() {
        return Err(t("el plan vino vacío").into());
    }
    // El esquema ya lo exige, pero el comando que se lanza sale de acá: no se confía en lo que llegó.
    if let Some(bad) = (subtasks.iter()).find(|s| !executors.iter().any(|e| e.id == s.executor)) {
        return Err(tf(
            "el plan pidió un ejecutor desconocido: {id}",
            &[("id", &bad.executor)],
        ));
    }
    // Solo hacia atrás: así no puede haber ciclos y cada ronda sabe de qué ramas parte.
    for (i, s) in subtasks.iter().enumerate() {
        if let Some(bad) = s.after.iter().find(|&&j| j >= i) {
            return Err(tf(
                "el plan dice que «{titulo}» (subtarea {i}) va después de la {otra}: solo puede depender de subtareas anteriores",
                &[
                    ("titulo", &s.title),
                    ("i", &i.to_string()),
                    ("otra", &bad.to_string()),
                ],
            ));
        }
    }
    Ok(subtasks)
}

/// Una ruta del planificador, con `/` y sin `./`. `None` si no queda dentro del repo, si es una
/// carpeta o si no existen ni ella ni su carpeta (la inventó).
fn planned_file(root: &Path, raw: &str) -> Option<String> {
    use std::path::Component;
    let raw = raw.trim().replace('\\', "/");
    let mut parts = Vec::new();
    for part in Path::new(&raw).components() {
        match part {
            Component::Normal(name) => parts.push(name.to_str()?),
            Component::CurDir => {}
            _ => return None,
        }
    }
    let path = parts.join("/");
    let full = root.join(&path);
    let real = !path.is_empty() && !full.is_dir() && full.parent().is_some_and(Path::is_dir);
    real.then_some(path)
}

/// Los vecinos directos de `files` en el grafo, como mucho `room`: primero quienes los usan (lo
/// que se rompe si cambia una firma) y después lo que ellos usan, cada grupo por grado.
fn neighbors<'a>(
    graph: &'a FileGraph,
    files: &[String],
    room: usize,
) -> (Vec<&'a str>, Vec<&'a str>) {
    let own: Vec<bool> = (graph.nodes.iter())
        .map(|n| files.contains(&n.path))
        .collect();
    let ranked = |mut found: Vec<usize>| {
        found.retain(|&i| !own[i]);
        found.sort_unstable_by_key(|&i| (std::cmp::Reverse(graph.nodes[i].degree()), i));
        found.dedup();
        found
    };
    let edges = graph.edges.iter();
    let users = ranked(
        edges
            .clone()
            .filter(|e| own[e.to])
            .map(|e| e.from)
            .collect(),
    );
    let mut used = ranked(edges.filter(|e| own[e.from]).map(|e| e.to).collect());
    used.retain(|i| !users.contains(i));
    let path = |i: usize| graph.nodes[i].path.as_str();
    let users: Vec<&str> = users.into_iter().take(room).map(path).collect();
    let room = room - users.len();
    (users, used.into_iter().take(room).map(path).collect())
}

/// Cuando vuelve el plan: descarta las rutas inventadas y arma la línea de archivos de cada
/// subtarea, que le ahorra al agente buscar por dónde empezar. Sin modelo de por medio.
/// ponytail: «a crear» se mira al planificar; si lo crea una dependencia, la marca queda vieja.
pub(crate) fn map_files(subtasks: &mut [Subtask], root: &Path, graph: Option<&FileGraph>) {
    for s in subtasks {
        let mut files: Vec<String> = Vec::new();
        for file in s.files.iter().filter_map(|f| planned_file(root, f)) {
            if files.len() < MAX_PLANNED_FILES && !files.contains(&file) {
                files.push(file);
            }
        }
        s.files = files;
        s.start_here.clear();
        if s.files.is_empty() {
            continue;
        }
        let own: Vec<String> = (s.files.iter())
            .map(|f| match root.join(f).is_file() {
                true => f.clone(),
                false => format!("{f} (a crear)"),
            })
            .collect();
        let room = MAX_PROMPT_FILES - own.len();
        let (users, used) = graph.map_or_else(Default::default, |g| neighbors(g, &s.files, room));
        let mut line = format!("Empieza por: {}.", own.join(", "));
        for (label, list) in [("Los usan", users), ("Usan", used)] {
            if !list.is_empty() {
                line += &format!(" {label}: {}.", list.join(", "));
            }
        }
        s.start_here = line + " Lee estos antes de buscar en el resto del repo.";
    }
}

/// Todo lo que espera cada subtarea, directa o transitivamente.
pub(crate) fn waits(plan: &[Subtask]) -> Vec<Vec<usize>> {
    // `after` solo apunta hacia atrás: una pasada alcanza.
    let mut waits: Vec<Vec<usize>> = Vec::with_capacity(plan.len());
    for s in plan {
        let mut all = s.after.clone();
        all.extend(s.after.iter().filter_map(|&j| waits.get(j)).flatten());
        waits.push(all);
    }
    waits
}

/// Suma a la línea de archivos de cada subtarea lo que no tiene que tocar: los `files` de las que
/// corren en paralelo. Va al lanzar y no en `map_files`, porque hasta entonces `after` y la lista
/// de subtareas se pueden editar. Se llama una sola vez por plan: no quita una frase anterior.
/// ponytail: nombra hasta `MAX_PROMPT_FILES` rutas ajenas; las que sobran no se avisan.
pub(crate) fn forbid_parallel(plan: &mut [Subtask]) {
    let waits = waits(plan);
    for i in 0..plan.len() {
        // Las propias y las ya nombradas.
        let mut seen = plan[i].files.clone();
        let mut room = MAX_PROMPT_FILES;
        let mut line = std::mem::take(&mut plan[i].start_here);
        for (j, other) in plan.iter().enumerate() {
            if j == i || waits[i].contains(&j) || waits[j].contains(&i) {
                continue;
            }
            let mut theirs: Vec<&str> = Vec::new();
            for file in &other.files {
                if theirs.len() < room && !seen.contains(file) {
                    seen.push(file.clone());
                    theirs.push(file);
                }
            }
            if !theirs.is_empty() {
                room -= theirs.len();
                line += &format!(
                    " No toques: {} (son de «{}», que corre en paralelo).",
                    theirs.join(", "),
                    other.title
                );
            }
        }
        plan[i].start_here = line;
    }
}

/// Lo que pueden pisar subtareas que correrían en paralelo (ninguna espera a la otra, ni a través
/// de terceras): cada archivo que tocan dos o más, con cuáles lo tocan, y, si un par no comparte
/// archivos, el primer import entre lo de una y lo de la otra («a.md → b.md»). Encadenarlas lo
/// resuelve.
/// ponytail: recorre todas las aristas por cada par en cada frame; con 6 subtareas alcanza.
pub(crate) fn clashes(plan: &[Subtask], graph: Option<&FileGraph>) -> Vec<(String, Vec<usize>)> {
    let waits = waits(plan);
    let mut found: Vec<(String, Vec<usize>)> = Vec::new();
    let mut add =
        |label: String, a: usize, b: usize| match found.iter_mut().find(|(l, _)| *l == label) {
            Some((_, who)) => who.extend([a, b]),
            None => found.push((label, vec![a, b])),
        };
    for (b, second) in plan.iter().enumerate() {
        for (a, first) in plan.iter().enumerate().take(b) {
            if waits[b].contains(&a) {
                continue;
            }
            let (x, y) = (&first.files, &second.files);
            let shared: Vec<&String> = x.iter().filter(|f| y.contains(f)).collect();
            shared.iter().for_each(|f| add((*f).clone(), a, b));
            let crossed = graph.filter(|_| shared.is_empty()).and_then(|g| {
                g.edges.iter().find_map(|e| {
                    let (from, to) = (&g.nodes[e.from].path, &g.nodes[e.to].path);
                    let crossed = (x.contains(from) && y.contains(to))
                        || (y.contains(from) && x.contains(to));
                    crossed.then(|| format!("{from} → {to}"))
                })
            });
            if let Some(label) = crossed {
                add(label, a, b);
            }
        }
    }
    for (_, who) in &mut found {
        who.sort_unstable();
        who.dedup();
    }
    found
}

/// El pedido de commit con que nace el prompt de una subtarea agregada a mano: sin commit, las que
/// dependen de ella quedan bloqueadas.
const COMMIT_REQUEST: &str = "Al terminar, haz commit de tu trabajo en tu rama.";

/// Agrega al final una subtarea por escribir, con el ejecutor de la última.
pub(crate) fn add_subtask(plan: &mut Vec<Subtask>) {
    let executor = plan.last().map_or_else(String::new, |s| s.executor.clone());
    plan.push(Subtask {
        title: format!("Subtarea {}", plan.len() + 1),
        prompt: format!("\n\n{COMMIT_REQUEST}"),
        executor,
        ..Subtask::default()
    });
}

/// Quita la subtarea `i`: las que dependían de ella dejan de esperarla.
pub(crate) fn remove_subtask(plan: &mut Vec<Subtask>, i: usize) {
    plan.remove(i);
    for s in plan {
        s.after.retain(|&j| j != i);
        s.after.iter_mut().filter(|j| **j > i).for_each(|j| *j -= 1);
    }
}

/// Pone o quita una dependencia: si entre `a` y `b` ya hay una directa (en cualquier sentido), la
/// quita; si no, `b` pasa a ir después de `a`. Reordena el plan para que cada subtarea siga
/// dependiendo solo de anteriores (lo que `check` exige y el lanzamiento da por hecho) y devuelve
/// la posición nueva de cada una, por su índice viejo. `None`, sin cambiar nada, si `a` y `b` son
/// la misma o se formaría un ciclo.
pub(crate) fn toggle_dependency(plan: &mut Vec<Subtask>, a: usize, b: usize) -> Option<Vec<usize>> {
    if a == b || a.max(b) >= plan.len() {
        return None;
    }
    let mut next = plan.clone();
    if next[b].after.contains(&a) {
        next[b].after.retain(|&j| j != a);
    } else if next[a].after.contains(&b) {
        next[a].after.retain(|&j| j != b);
    } else {
        next[b].after.push(a);
    }
    // Siempre la primera que ya tiene antes todo lo que necesita: mueve lo menos posible.
    let mut moved: Vec<Option<usize>> = vec![None; next.len()];
    for at in 0..next.len() {
        let i = (0..next.len())
            .find(|&i| moved[i].is_none() && next[i].after.iter().all(|&j| moved[j].is_some()))?;
        moved[i] = Some(at);
    }
    let moved: Vec<usize> = moved.into_iter().flatten().collect();
    for s in &mut next {
        s.after.iter_mut().for_each(|j| *j = moved[*j]);
        s.after.sort_unstable();
    }
    let mut next: Vec<(usize, Subtask)> = moved.iter().copied().zip(next).collect();
    next.sort_by_key(|&(at, _)| at);
    *plan = next.into_iter().map(|(_, s)| s).collect();
    Some(moved)
}

/// Si en el editor de la subtarea `i` se puede marcar o desmarcar que va después de la `j`:
/// quitar siempre; poner, solo si no cierra un ciclo. Con `j` ya detrás de `i`, alternar quitaría
/// esa dependencia, que no es lo que dice la casilla.
pub(crate) fn can_wait_for(plan: &[Subtask], i: usize, j: usize) -> bool {
    plan[i].after.contains(&j)
        || (!plan[j].after.contains(&i) && toggle_dependency(&mut plan.to_vec(), j, i).is_some())
}

/// Por qué un plan editado todavía no se puede lanzar; `None` = se puede.
pub(crate) fn launch_blocker(plan: &[Subtask]) -> Option<String> {
    plan.iter().enumerate().find_map(|(i, s)| {
        let missing = if s.title.trim().is_empty() {
            "el título"
        } else if matches!(s.prompt.trim(), "" | COMMIT_REQUEST) {
            "el prompt"
        } else {
            return None;
        };
        Some(format!("Falta {missing} de la subtarea {}", i + 1))
    })
}

/// Cómo está una dependencia, para decidir si la subtarea que la espera puede arrancar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Dep {
    /// Todavía no arranca, o su agente sigue abierto.
    Pending,
    /// Su agente terminó (el usuario lo cerró), con su código y si dejó commits en su rama.
    Done { code: Option<i32>, commits: bool },
    /// Se cerró su pestaña antes de que el agente terminara.
    Closed,
    /// Su comprobación falló.
    CheckFailed,
    /// No pudo arrancar (y lo que dependa de ella tampoco).
    Blocked,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Gate {
    Ready,
    Wait,
    Blocked(String),
}

/// Si una subtarea puede arrancar, dados `(título, estado)` de sus dependencias.
/// Basta una que falle para bloquearla, aunque otras sigan trabajando: así se avisa apenas se sabe.
pub(crate) fn gate(deps: &[(&str, Dep)]) -> Gate {
    let mut wait = false;
    for &(title, dep) in deps {
        let why = match dep {
            Dep::Pending => {
                wait = true;
                continue;
            }
            Dep::Done {
                code: Some(0) | None,
                commits: true,
            } => continue,
            Dep::Done {
                code: Some(0) | None,
                commits: false,
            } => format!("«{title}» terminó sin hacer commit en su rama"),
            Dep::Done { code: Some(c), .. } => format!("«{title}» terminó con error (código {c})"),
            Dep::Closed => format!("se cerró la pestaña de «{title}» antes de que terminara"),
            Dep::CheckFailed => format!("«{title}» no pasó la comprobación"),
            Dep::Blocked => format!("«{title}» quedó bloqueada"),
        };
        return Gate::Blocked(why);
    }
    if wait { Gate::Wait } else { Gate::Ready }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::git;
    use crate::cli_models::CliModel;
    use crate::config::Agent;
    use crate::pty::SHELLS;

    fn codex_model(slug: &str, name: &str) -> CliModel {
        CliModel {
            slug: slug.into(),
            name: name.into(),
            about: String::new(),
        }
    }

    #[test]
    fn each_codex_model_is_a_planner_after_the_configured_one() {
        let models = [
            codex_model("gpt-a", "GPT-A"),
            codex_model("gpt-b.1", "GPT-B"),
        ];
        let all = build_planners(&models, &[], &[]);
        let codex: Vec<_> = all.iter().filter(|p| p.group == "Codex").collect();
        let ids: Vec<_> = codex.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["codex", "codex-gpt-a", "codex-gpt-b-1"]);
        assert_eq!(codex[0].model, None);
        assert_eq!(codex[2].model.as_deref(), Some("gpt-b.1"));
        assert_eq!(codex[2].name, "GPT-B");
        // Los ids no se repiten: son lo que se guarda como elección.
        let unique: std::collections::HashSet<_> = all.iter().map(|p| &p.id).collect();
        assert_eq!(unique.len(), all.len());
        // Sin caché de Codex queda la lista de siempre, con Opus primero.
        let plain = build_planners(&[], &[], &[]);
        assert_eq!(plain[0].id, "claude-opus");
        assert_eq!(plain.iter().filter(|p| p.binary == "codex").count(), 1);
    }

    #[test]
    fn the_team_lists_models_instead_of_the_generic_agents() {
        let models = [codex_model("gpt-a", "GPT-A"), codex_model("gpt-b", "GPT-B")];
        let opencode = [codex_model("ollama/qwen3:8b", "ollama/qwen3:8b")];
        let agy = [
            codex_model("gemini-4-neon-high", "Gemini Neon (High)"),
            codex_model("claude-sonnet-5-5-high", "Claude Sonnet 5.5 (High)"),
        ];
        let ids = |settings: &Settings, models: &[CliModel]| -> Vec<String> {
            catalog_from(settings, models, &opencode, &agy)
                .into_iter()
                .map(|(e, _)| e.id)
                .collect()
        };
        let all = ids(&Settings::default(), &models);
        // Claude: sus modelos, sin un «Claude Code» con el modelo por defecto.
        assert!(!all.iter().any(|id| id == "claude-code"));
        assert!(CLAUDE.iter().all(|(id, ..)| all.iter().any(|a| a == id)));
        // Codex: un ejecutor por modelo, y ya no el genérico.
        assert!(all.iter().any(|id| id == "codex-gpt-a"));
        assert!(all.iter().any(|id| id == "codex-gpt-b"));
        assert!(!all.iter().any(|id| id == "codex"));
        // Sin lista de modelos, Codex sigue como siempre.
        assert!(
            ids(&Settings::default(), &[])
                .iter()
                .any(|id| id == "codex")
        );
        // Antigravity: un ejecutor por modelo, y ya no el genérico; apagando uno o el proveedor.
        assert!(all.iter().any(|id| id == "antigravity-gemini-4-neon-high"));
        assert!(
            all.iter()
                .any(|id| id == "antigravity-claude-sonnet-5-5-high")
        );
        assert!(!all.iter().any(|id| id == "antigravity-cli"));
        assert!(
            catalog_from(&Settings::default(), &[], &[], &[])
                .iter()
                .any(|(e, _)| e.id == "antigravity-cli")
        );
        let agy_off = Settings {
            disabled_executors: vec!["antigravity-cli".into()],
            ..Settings::default()
        };
        assert!(
            !catalog_from(&agy_off, &[], &[], &agy)
                .iter()
                .any(|(e, _)| e.id.starts_with("antigravity"))
        );

        // OpenCode: sin favoritos, el genérico; con favoritos, esos modelos fijados y no el genérico.
        assert!(all.iter().any(|id| id == "opencode"));
        assert!(!all.iter().any(|id| id.starts_with("opencode-")));
        let mut off = Settings {
            favorite_models: vec!["opencode-ollama-qwen3-8b".into()],
            ..Settings::default()
        };
        let favorite = catalog_from(&off, &[], &opencode, &[]);
        assert!(
            favorite
                .iter()
                .any(|(e, _)| e.command == "opencode -m ollama/qwen3:8b --prompt {prompt}")
        );
        assert!(!favorite.iter().any(|(e, _)| e.id == "opencode"));
        off.disabled_executors = vec!["opencode".into()];
        assert!(
            !catalog_from(&off, &[], &opencode, &[])
                .iter()
                .any(|(e, _)| e.id.starts_with("opencode"))
        );

        // Se apaga uno solo, o todos con el id de Codex.
        let mut settings = Settings {
            disabled_executors: vec!["codex-gpt-a".into()],
            ..Settings::default()
        };
        let some = ids(&settings, &models);
        assert!(!some.iter().any(|id| id == "codex-gpt-a"));
        assert!(some.iter().any(|id| id == "codex-gpt-b"));
        settings.disabled_executors = vec!["codex".into()];
        assert!(
            !ids(&settings, &models)
                .iter()
                .any(|id| id.starts_with("codex"))
        );
    }

    #[test]
    fn the_planner_passes_its_model_to_the_cli() {
        let all = build_planners(
            &[codex_model("gpt-a", "GPT-A")],
            &[codex_model("ollama/qwen3:8b", "ollama/qwen3:8b")],
            &[codex_model("gemini-4-neon-high", "Gemini Neon (High)")],
        );
        let args = |id: &str| planner_args(all.iter().find(|p| p.id == id).unwrap(), "{}");
        // Al elegir planificador, de OpenCode solo se ofrecen el genérico y los favoritos.
        let shown = |favorites: &[String]| -> Vec<&str> {
            (all.iter())
                .filter(|p| p.binary == "opencode" && offered(p, favorites))
                .map(|p| p.id.as_str())
                .collect()
        };
        assert_eq!(shown(&[]), ["opencode"]);
        assert_eq!(
            shown(&["opencode-ollama-qwen3-8b".into()]),
            ["opencode", "opencode-ollama-qwen3-8b"]
        );
        assert_eq!(args("codex"), ["exec", "--sandbox", "read-only", "-"]);
        assert_eq!(
            args("codex-gpt-a"),
            ["exec", "-m", "gpt-a", "--sandbox", "read-only", "-"]
        );
        assert_eq!(args("claude-haiku")[..3], ["-p", "--model", "haiku"]);
        assert_eq!(
            args("gemini"),
            ["--approval-mode", "plan", "-p", "Responde"]
        );
        assert_eq!(args("opencode"), ["run", "--agent", "plan"]);
        assert_eq!(
            args("opencode-ollama-qwen3-8b"),
            ["run", "-m", "ollama/qwen3:8b", "--agent", "plan"]
        );
        assert_eq!(
            args("antigravity"),
            [
                "--mode",
                "plan",
                "--sandbox",
                "--settings",
                r#"{"permissions":{"allow":["command(*)"]}}"#,
                "--output-format",
                "json",
                "--json-schema",
                "{}"
            ]
        );
        assert_eq!(
            args("antigravity-gemini-4-neon-high"),
            [
                "--mode",
                "plan",
                "--sandbox",
                "--settings",
                r#"{"permissions":{"allow":["command(*)"]}}"#,
                "--model",
                "gemini-4-neon-high",
                "--output-format",
                "json",
                "--json-schema",
                "{}",
            ]
        );
    }

    /// Las pruebas del planificador también cubren el catálogo anterior, sin autodetección.
    fn legacy_catalog(extra: &[Executor]) -> Vec<Executor> {
        catalog(&Settings {
            auto_executors: false,
            executors: extra.to_vec(),
            ..Settings::default()
        })
    }

    fn profile(name: &str, id: Option<&str>) -> Agent {
        Agent {
            name: name.into(),
            id: id.map(String::from),
            command: "mi-agente".into(),
            use_for: Some("perfil personalizado".into()),
            executor: Some("mi-agente {prompt}".into()),
            worktree: false,
        }
    }

    #[test]
    fn providers_with_interactive_templates_are_automatic_executors() {
        let settings = Settings::default();
        let all = catalog_with_sources(&settings);
        // Claude Code no se suma: ya están sus modelos.
        let detected = |p: &&crate::agents::Provider| p.executor.is_some() && p.command != "claude";
        assert_eq!(
            all.len(),
            CLAUDE.len() + PROVIDERS.iter().filter(detected).count()
        );
        for provider in PROVIDERS {
            let entry = all.iter().find(|(e, _)| e.id == slug(provider.name));
            match provider.executor {
                _ if provider.command == "claude" => assert!(entry.is_none()),
                Some(command) => {
                    let (executor, source) = entry.unwrap();
                    assert_eq!(executor.command, command);
                    assert_eq!(executor.use_for, provider.use_for);
                    assert_eq!(*source, ExecutorSource::Detected);
                }
                None => assert!(entry.is_none(), "{}", provider.name),
            }
        }
        assert!(
            all[..CLAUDE.len()]
                .iter()
                .all(|(_, source)| *source == ExecutorSource::Claude)
        );
    }

    #[test]
    fn disabling_auto_executors_keeps_claude_profiles_and_explicit_executors() {
        let settings = Settings {
            auto_executors: false,
            agents: vec![profile("Mi agente", None)],
            executors: vec![executor("manual", "tests", "manual {prompt}")],
            ..Settings::default()
        };
        let all = catalog(&settings);
        assert_eq!(all.len(), CLAUDE.len() + 2);
        assert!(all.iter().any(|e| e.id == "mi-agente"));
        assert!(all.iter().any(|e| e.id == "manual"));
        assert!(!all.iter().any(|e| e.id == "codex"));
    }

    #[test]
    fn disabled_executors_hide_only_the_detected_provider() {
        let mut settings = Settings {
            disabled_executors: vec!["codex".into(), "opencode".into(), CLAUDE[2].0.into()],
            executors: vec![executor("opencode", "manual", "otro {prompt}")],
            ..Settings::default()
        };
        let all = catalog(&settings);
        assert!(!all.iter().any(|e| e.id == "codex"));
        // Lo definido a mano y los modelos de Claude no se apagan con esa lista.
        assert!(all.iter().any(|e| e.id == "opencode"));
        assert!(all.iter().any(|e| e.id == CLAUDE[2].0));
        settings.disabled_executors.clear();
        assert!(catalog(&settings).iter().any(|e| e.id == "codex"));
    }

    #[test]
    fn unified_profiles_require_both_fields_and_can_override_the_id() {
        let mut incomplete = profile("Solo paleta", None);
        incomplete.use_for = None;
        let mut no_template = profile("Sin plantilla", None);
        no_template.executor = None;
        let settings = Settings {
            agents: vec![
                profile("Mi agente", None),
                profile("Otro nombre", Some("otro-id")),
                incomplete,
                no_template,
            ],
            ..Settings::default()
        };
        let all = catalog_with_sources(&settings);
        for id in ["mi-agente", "otro-id"] {
            let (entry, source) = all.iter().find(|(e, _)| e.id == id).unwrap();
            assert_eq!(*source, ExecutorSource::Profile);
            assert_eq!(entry.command, "mi-agente {prompt}");
            assert_eq!(entry.use_for, "perfil personalizado");
        }
        assert!(!all.iter().any(|(e, _)| {
            ["solo-paleta", "sin-plantilla", "otro-nombre"].contains(&e.id.as_str())
        }));
    }

    #[test]
    fn a_toml_agent_is_available_to_the_planner_and_gets_the_initial_prompt() {
        let settings: Settings = toml::from_str(
            r#"
auto_executors = false
[[agent]]
name = "Mi agente"
command = "mi-agente"
use_for = "programar y revisar"
executor = "mi-agente --interactive {prompt}"
"#,
        )
        .unwrap();
        let all = catalog(&settings);
        let out = format!(
            r#"{{"structured_output":{{"subtasks":[{}]}}}}"#,
            subtask("mi-agente")
        );
        let plan = parse_plan(&out, &all, "Claude Code").unwrap();
        assert_eq!(all.last().unwrap().use_for, "programar y revisar");
        assert_eq!(
            agent_command(&SHELLS[0], &plan[0].executor, &all, &plan[0].prompt),
            "mi-agente --interactive 'Escribe tests'"
        );
    }

    #[test]
    fn catalog_precedence_replaces_definitions_and_sources_without_duplicate_ids() {
        let mut settings = Settings {
            agents: vec![
                profile("Codex", None),
                profile("Haiku propio", Some(CLAUDE[2].0)),
                profile("Primer perfil", Some("repetido")),
                profile("Último perfil", Some("repetido")),
            ],
            ..Settings::default()
        };
        settings.agents[3].executor = Some("ultimo-perfil {prompt}".into());
        let all = catalog_with_sources(&settings);
        for id in ["codex", CLAUDE[2].0] {
            let (entry, source) = all.iter().find(|(e, _)| e.id == id).unwrap();
            assert_eq!(*source, ExecutorSource::Profile);
            assert_eq!(entry.command, "mi-agente {prompt}");
        }
        assert_eq!(
            all.iter()
                .find(|(e, _)| e.id == "repetido")
                .unwrap()
                .0
                .command,
            "ultimo-perfil {prompt}"
        );
        settings.executors = vec![
            executor("codex", "primero", "primero {prompt}"),
            executor("codex", "último", "ultimo {prompt}"),
            executor(CLAUDE[2].0, "manual", "manual {prompt}"),
            executor("opencode", "manual", "otro-opencode {prompt}"),
        ];
        let all = catalog_with_sources(&settings);
        for id in ["codex", "opencode", CLAUDE[2].0] {
            assert_eq!(
                all.iter().find(|(e, _)| e.id == id).unwrap().1,
                ExecutorSource::Executor
            );
        }
        let (codex, _) = all.iter().find(|(e, _)| e.id == "codex").unwrap();
        assert_eq!(codex.command, "ultimo {prompt}");
        assert_eq!(codex.use_for, "último");
        let ids: std::collections::HashSet<_> = all.iter().map(|(e, _)| &e.id).collect();
        assert_eq!(ids.len(), all.len());
        assert_eq!(all[2].0.id, CLAUDE[2].0); // reemplaza sin mover la entrada
    }

    fn subtask(model: &str) -> String {
        format!(r#"{{"title":"Tests","prompt":"Escribe tests","executor":"{model}"}}"#)
    }

    /// Un plan con una subtarea por cada `after` (en JSON).
    fn with_after(after: &[&str]) -> String {
        let items: Vec<String> = after
            .iter()
            .map(|a| {
                format!(r#"{{"title":"T","prompt":"p","executor":"claude-haiku","after":{a}}}"#)
            })
            .collect();
        format!(
            r#"{{"structured_output":{{"subtasks":[{}]}}}}"#,
            items.join(",")
        )
    }

    #[test]
    fn after_only_points_back() {
        let plan = parse_plan(
            &with_after(&["[]", "[0]", "[0,1]"]),
            &legacy_catalog(&[]),
            "Claude Code",
        )
        .unwrap();
        assert!(plan[0].after.is_empty());
        assert_eq!(plan[2].after, vec![0, 1]);
        // Sin `after`, independiente.
        let out = format!(
            r#"{{"structured_output":{{"subtasks":[{}]}}}}"#,
            subtask("claude-haiku")
        );
        assert!(
            parse_plan(&out, &legacy_catalog(&[]), "Claude Code").unwrap()[0]
                .after
                .is_empty()
        );
        // A sí misma o hacia adelante: error claro.
        let own = parse_plan(
            &with_after(&["[]", "[1]"]),
            &legacy_catalog(&[]),
            "Claude Code",
        )
        .unwrap_err();
        assert!(own.contains("anteriores"), "{own}");
        assert!(
            parse_plan(
                &with_after(&["[1]", "[]"]),
                &legacy_catalog(&[]),
                "Claude Code"
            )
            .is_err()
        );
    }

    /// Un plan de subtareas "0", "1"… con esas dependencias.
    fn edited(after: &[&[usize]]) -> Vec<Subtask> {
        (after.iter().enumerate())
            .map(|(i, a)| Subtask {
                title: i.to_string(),
                prompt: "p".into(),
                executor: "x".into(),
                after: a.to_vec(),
                ..Subtask::default()
            })
            .collect()
    }

    fn shape(plan: &[Subtask]) -> Vec<(&str, &[usize])> {
        (plan.iter())
            .map(|s| (s.title.as_str(), s.after.as_slice()))
            .collect()
    }

    #[test]
    fn toggling_a_dependency_keeps_it_pointing_back() {
        let mut plan = edited(&[&[], &[0], &[]]);
        // La 0 pasa a ir después de la 2: la 2 sube y la que dependía de la 0 la sigue.
        assert_eq!(toggle_dependency(&mut plan, 2, 0), Some(vec![1, 2, 0]));
        let expected: [(&str, &[usize]); 3] = [("2", &[]), ("0", &[0]), ("1", &[1])];
        assert_eq!(shape(&plan), expected);
        // Repetir el clic, en cualquier sentido, la quita sin mover nada.
        assert_eq!(toggle_dependency(&mut plan, 1, 0), Some(vec![0, 1, 2]));
        let expected: [(&str, &[usize]); 3] = [("2", &[]), ("0", &[]), ("1", &[1])];
        assert_eq!(shape(&plan), expected);
    }

    #[test]
    fn a_dependency_cannot_close_a_cycle() {
        let mut plan = edited(&[&[], &[0], &[1]]);
        let before = plan.clone();
        assert_eq!(toggle_dependency(&mut plan, 2, 0), None);
        assert_eq!(toggle_dependency(&mut plan, 1, 1), None);
        assert_eq!(toggle_dependency(&mut plan, 0, 9), None);
        assert_eq!(plan, before);
    }

    #[test]
    fn an_added_subtask_can_join_two_branches() {
        let mut plan = edited(&[&[], &[], &[0]]);
        add_subtask(&mut plan);
        for j in [1, 2] {
            assert!(can_wait_for(&plan, 3, j));
            toggle_dependency(&mut plan, j, 3).unwrap();
        }
        assert_eq!(plan[3].after, [1, 2]);
        // Marcada se puede desmarcar; al revés (directo o por otra) sería un ciclo.
        assert!(can_wait_for(&plan, 3, 1));
        assert!(!can_wait_for(&plan, 2, 3));
        assert!(!can_wait_for(&plan, 0, 3));
        assert!(!can_wait_for(&plan, 0, 0));
    }

    #[test]
    fn removing_a_subtask_renumbers_the_dependencies() {
        let mut plan = edited(&[&[], &[], &[0, 1], &[2]]);
        remove_subtask(&mut plan, 1);
        let expected: [(&str, &[usize]); 3] = [("0", &[]), ("2", &[0]), ("3", &[1])];
        assert_eq!(shape(&plan), expected);
    }

    #[test]
    fn an_added_subtask_needs_a_prompt_before_launching() {
        let mut plan = edited(&[&[]]);
        assert_eq!(launch_blocker(&plan), None);
        add_subtask(&mut plan);
        assert_eq!(plan[1].executor, "x");
        let why = launch_blocker(&plan).unwrap();
        assert!(why.contains("prompt de la subtarea 2"), "{why}");
        plan[1].prompt.insert_str(0, "Haz algo");
        assert_eq!(launch_blocker(&plan), None);
        plan[0].title = " ".into();
        assert!(launch_blocker(&plan).unwrap().contains("título"));
    }

    #[test]
    fn a_missing_executor_says_which_program_is_missing() {
        let extra = [Executor {
            id: "fantasma".into(),
            use_for: "nada".into(),
            command: "orion-no-existe-xyz --prompt {prompt}".into(),
        }];
        let missing = unavailable(&legacy_catalog(&extra));
        assert!(
            missing.contains(&"fantasma: no encuentro `orion-no-existe-xyz`".to_string()),
            "{missing:?}"
        );
    }

    #[test]
    fn the_gate_waits_launches_or_blocks() {
        let done = |code, commits| Dep::Done { code, commits };
        assert_eq!(gate(&[]), Gate::Ready);
        let ok = [("a", done(Some(0), true)), ("b", done(None, true))];
        assert_eq!(gate(&ok), Gate::Ready);
        assert_eq!(gate(&[ok[0], ("b", Dep::Pending)]), Gate::Wait);
        let blocked = |deps: &[(&str, Dep)]| match gate(deps) {
            Gate::Blocked(why) => why,
            other => panic!("{other:?}"),
        };
        assert!(blocked(&[("a", done(Some(0), false))]).contains("sin hacer commit"));
        assert!(blocked(&[("a", done(Some(2), true))]).contains("código 2"));
        // Una que falla bloquea aunque otra siga trabajando.
        assert!(blocked(&[("a", Dep::Pending), ("b", Dep::Closed)]).contains("«b»"));
        assert!(blocked(&[("a", Dep::Blocked)]).contains("bloqueada"));
    }

    #[test]
    fn dependent_worktrees_start_from_their_dependencies() {
        let base = std::env::temp_dir().join(format!("orion-rondas-{}", std::process::id()));
        let repo = base.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let run = |dir: &Path, args: &[&str]| git(dir, args).unwrap();
        run(&repo, &["init", "-q"]);
        run(&repo, &["config", "user.name", "t"]);
        run(&repo, &["config", "user.email", "t@t"]);
        std::fs::write(repo.join("comun.txt"), "base\n").unwrap();
        run(&repo, &["add", "."]);
        run(&repo, &["commit", "-q", "-m", "base"]);
        // Un "agente" que escribe un archivo y hace commit en su rama.
        let work = |title: &str, deps: &[String], file: &str, text: &str| {
            let Prepared {
                path,
                branch,
                base: start,
                ..
            } = prepare_worktree(&repo, title, deps).unwrap();
            assert!(!has_commits(&repo, &start, &branch), "todavía no hizo nada");
            std::fs::write(path.join(file), text).unwrap();
            run(&path, &["add", "."]);
            run(&path, &["commit", "-q", "-m", title]);
            assert!(has_commits(&repo, &start, &branch));
            branch
        };
        let a = work("A", &[], "a.txt", "a");
        let b = work("B", &[], "b.txt", "b");
        // Depende de una: parte de su rama y tiene su commit.
        let after_a = work("D", std::slice::from_ref(&a), "d.txt", "d");
        assert!(run(&repo, &["log", "--format=%s", &after_a]).contains('A'));
        // Depende de las dos: parte de A y fusiona B.
        let a_branch = a.clone();
        let both = prepare_worktree(&repo, "C", &[a, b.clone()]).unwrap();
        assert!(both.path.join("a.txt").exists() && both.path.join("b.txt").exists());
        assert_eq!(both.conflict, None);

        // Dos ramas que cambian la misma línea: la fusión choca y queda a medias para el agente,
        // que además sabe qué archivo chocó y qué rama le falta juntar después.
        let x = work("X", &[], "comun.txt", "x\n");
        let y = work("Y", &[], "comun.txt", "y\n");
        let z = prepare_worktree(&repo, "Z", &[x, y.clone(), b.clone()]).unwrap();
        let conflict = z.conflict.expect("chocó");
        assert_eq!(conflict.branch, y);
        assert_eq!(conflict.files, ["comun.txt"]);
        assert_eq!(conflict.rest, [b]);
        assert!(git(&z.path, &["rev-parse", "--verify", "--quiet", "MERGE_HEAD"]).is_ok());
        let text = std::fs::read_to_string(z.path.join("comun.txt")).unwrap();
        assert!(
            text.contains("<<<<<<<"),
            "el conflicto queda en el archivo: {text}"
        );
        let note = conflict_note(&conflict);
        assert!(
            note.contains("comun.txt") && note.contains(&conflict.rest[0]),
            "{note}"
        );

        // La tarea va en un archivo que git no ve: el worktree sigue limpio.
        write_task(&both.path, "# C").unwrap();
        assert_eq!(
            std::fs::read_to_string(both.path.join(TASK_FILE)).unwrap(),
            "# C"
        );
        assert_eq!(run(&both.path, &["status", "--porcelain"]), "");
        // Lo que hizo A, contado al que parte de su rama.
        let start = run(&repo, &["rev-parse", "HEAD"]);
        let deps = [("A".to_string(), a_branch.clone(), start)];
        let notes = dependency_notes(&repo, &deps);
        assert!(notes.contains("«A»") && notes.contains("- A\n"), "{notes}");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_preferred_executor_follows_the_difficulty() {
        let mut plan: Vec<Subtask> = ["simple", "compleja", "", "Otra"]
            .map(|level| Subtask {
                title: "t".into(),
                prompt: "p".into(),
                executor: "planificador".into(),
                level: level.into(),
                ..Subtask::default()
            })
            .into();
        let offered = ["barato".to_string(), "capaz".to_string()];
        let executors =
            |plan: &[Subtask]| -> Vec<String> { plan.iter().map(|s| s.executor.clone()).collect() };
        // Sin preferencia o con una que no se ofrece, queda lo del planificador.
        suggest_executors(&mut plan, &offered, "", "apagado");
        assert_eq!(executors(&plan), ["planificador"; 4]);
        suggest_executors(&mut plan, &offered, "barato", "capaz");
        assert_eq!(
            executors(&plan),
            ["barato", "capaz", "planificador", "planificador"]
        );
    }

    #[test]
    fn the_plan_comes_in_structured_output() {
        let out = format!(
            r#"{{"type":"result","is_error":false,"result":"…","structured_output":{{"subtasks":[{}]}}}}"#,
            subtask("claude-haiku")
        );
        let plan = parse_plan(&out, &legacy_catalog(&[]), "Claude Code").unwrap();
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].title, "Tests");
    }

    #[test]
    fn a_bad_plan_is_an_error_not_a_launch() {
        let unknown = format!(
            r#"{{"structured_output":{{"subtasks":[{}]}}}}"#,
            subtask("gpt-9")
        );
        assert!(
            parse_plan(&unknown, &legacy_catalog(&[]), "Claude Code")
                .unwrap_err()
                .contains("gpt-9")
        );
        assert!(
            parse_plan(
                r#"{"structured_output":{"subtasks":[]}}"#,
                &legacy_catalog(&[]),
                "Claude Code"
            )
            .is_err()
        );
        let failed = r#"{"is_error":true,"result":"Not logged in"}"#;
        assert!(
            parse_plan(failed, &legacy_catalog(&[]), "Claude Code")
                .unwrap_err()
                .contains("Not logged in")
        );
        assert!(parse_plan("no es json", &legacy_catalog(&[]), "Claude Code").is_err());
        let text = "Listo:\n```json\n{\"subtasks\":[{\"title\":\"T\",\"prompt\":\"p\",\"executor\":\"claude-haiku\"}]}\n```";
        assert_eq!(
            parse_text_plan(text, &legacy_catalog(&[]), "Gemini").unwrap()[0].title,
            "T"
        );
        let agy = r#"{"status":"SUCCESS","response":"","structured_output":{"subtasks":[{"title":"T","prompt":"p","executor":"claude-haiku"}]}}"#;
        assert_eq!(
            parse_plan(agy, &legacy_catalog(&[]), "Antigravity").unwrap()[0].title,
            "T"
        );
        // Si agy devuelve el JSON dentro de `response` sin `structured_output`, se recupera igual.
        let agy_fallback = r#"{"status":"SUCCESS","response":"```json\n{\"subtasks\":[{\"title\":\"Desde response\",\"prompt\":\"p\",\"executor\":\"claude-haiku\"}]}\n```"}"#;
        assert_eq!(
            parse_plan(agy_fallback, &legacy_catalog(&[]), "Antigravity").unwrap()[0].title,
            "Desde response"
        );
        // Si `response` no trae JSON, el error incluye el texto devuelto para diagnóstico.
        let agy_prose = r#"{"status":"SUCCESS","response":"Necesito más contexto del repo"}"#;
        assert!(
            parse_plan(agy_prose, &legacy_catalog(&[]), "Antigravity")
                .unwrap_err()
                .contains("Necesito más contexto")
        );
        let agy = r#"{"status":"ERROR","error":"authentication required"}"#;
        assert!(
            parse_plan(agy, &legacy_catalog(&[]), "Antigravity")
                .unwrap_err()
                .contains("authentication")
        );
        assert!(parse_text_plan("sin plan", &legacy_catalog(&[]), "Gemini").is_err());
    }

    #[test]
    fn the_schema_is_valid_json_and_lists_every_executor() {
        let all = legacy_catalog(&[executor("junie", "mix", "junie --prompt={prompt}")]);
        let schema: serde_json::Value = serde_json::from_str(&schema(&all)).unwrap();
        let ids = &schema["properties"]["subtasks"]["items"]["properties"]["executor"]["enum"];
        assert_eq!(ids.as_array().unwrap().len(), 4);
        assert!(instructions("x", &all, None, None, None).contains("- junie: mix"));
    }

    fn executor(id: &str, use_for: &str, command: &str) -> Executor {
        Executor {
            id: id.into(),
            use_for: use_for.into(),
            command: command.into(),
        }
    }

    #[test]
    fn the_catalog_has_claude_and_the_configured_ones() {
        let ids = |c: &[Executor]| c.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
        let base = legacy_catalog(&[]);
        assert_eq!(ids(&base), ["claude-opus", "claude-sonnet", "claude-haiku"]);
        assert_eq!(base[1].command, "claude --model sonnet {prompt}");
        // Uno nuevo se agrega; uno con el id de uno de Claude lo reemplaza.
        let own = executor("claude-haiku", "otro", "mi-haiku {prompt}");
        let plus = legacy_catalog(&[executor("opencode", "barato", "opencode"), own.clone()]);
        assert_eq!(plus.len(), 4);
        assert_eq!(plus[2], own);
        assert_eq!(plus[3].id, "opencode");
    }

    #[test]
    fn a_plan_with_an_executor_outside_the_catalog_is_rejected() {
        let out = format!(
            r#"{{"structured_output":{{"subtasks":[{}]}}}}"#,
            subtask("junie")
        );
        assert!(
            parse_plan(&out, &legacy_catalog(&[]), "Claude Code")
                .unwrap_err()
                .contains("junie")
        );
        let with = legacy_catalog(&[executor("junie", "x", "junie")]);
        assert!(parse_plan(&out, &with, "Claude Code").is_ok());
    }

    #[test]
    fn attachments_reach_the_planner_grouped_by_kind() {
        assert_eq!(with_attachments("Arregla esto", &[]), "Arregla esto");
        let shot = std::env::temp_dir().join("imagen-1.png");
        let repo = std::env::temp_dir().join("repo");
        let attached = [
            Attachment::Image(shot.clone()),
            Attachment::in_project(&repo, repo.join("src").join("config.rs"), false),
            Attachment::Link("https://example.com/issue/1".into()),
        ];
        let text = with_attachments("Arregla esto", &attached);
        assert!(text.starts_with("Arregla esto\n"), "{text}");
        assert!(shot.is_absolute());
        assert!(text.contains(&format!("- {}", shot.display())), "{text}");
        // El archivo del proyecto va relativo a la raíz: vale igual en cada worktree.
        let file = Path::new("src").join("config.rs");
        assert!(text.contains(&format!("- {}\n", file.display())), "{text}");
        assert!(text.contains("- https://example.com/issue/1"), "{text}");
        assert!(!text.contains("Documentos adjuntos"), "{text}");
    }

    #[test]
    fn every_subtask_starts_by_reading_the_map() {
        let s = Subtask {
            title: "x".into(),
            prompt: "Agrega un test".into(),
            executor: "agente".into(),
            ..Subtask::default()
        };
        let con = task_text(&s, Some("AGENTS.md"), None, "", None, None);
        assert!(
            con.find("lee AGENTS.md") < con.find("Agrega un test"),
            "{con}"
        );
        // Sin mapa en el repo, no se le pide leer nada.
        let sin = task_text(&s, None, None, "", None, None);
        assert!(!sin.contains("AGENTS.md"), "{sin}");
        // Al agente solo le llega el puntero al archivo.
        let all = legacy_catalog(&[executor("agente", "", "agente {prompt}")]);
        let command = agent_command(&SHELLS[0], "agente", &all, TASK_PROMPT);
        assert!(command.contains(TASK_FILE), "{command}");
    }

    #[test]
    fn the_task_file_keeps_its_sections_and_its_text() {
        let s = Subtask {
            title: "Tests".into(),
            prompt: "Corre 100% de los \"tests\"!\n- uno\n- dos".into(),
            start_here: "Empieza por: src/a.rs.".into(),
            ..Subtask::default()
        };
        let conflict = Conflict {
            branch: "orion/b-1".into(),
            files: vec!["a.rs".into()],
            rest: Vec::new(),
        };
        let text = task_text(
            &s,
            Some("AGENTS.md"),
            Some(&conflict),
            "Tu worktree trae el trabajo de «A»",
            Some("cargo test"),
            Some("Responde en español."),
        );
        // Sin nada que escapar: el texto llega tal cual, con sus saltos de línea.
        assert!(
            text.contains("Corre 100% de los \"tests\"!\n- uno\n- dos"),
            "{text}"
        );
        let at = |t: &str| text.find(t).unwrap_or_else(|| panic!("falta {t}: {text}"));
        // El conflicto va antes que todo, y la verificación nombra el comando.
        assert!(at("orion/b-1") < at("lee AGENTS.md"));
        assert!(at("lee AGENTS.md") < at("## Tarea"));
        assert!(at("## Tarea") < at(SCOPE) && at(SCOPE) < at("## Archivos"));
        assert!(at("## Archivos") < at("trabajo de «A»"));
        assert!(at("trabajo de «A»") < at("cargo test"));
        assert!(at("cargo test") < at(COMMIT_REQUEST));
        assert!(at(COMMIT_REQUEST) < at("Responde en español."));
        // Las secciones vacías no aparecen.
        let bare = task_text(&s, None, None, "", None, None);
        assert!(!bare.contains("Antes de empezar") && !bare.contains("Cómo verificar"));
    }

    #[test]
    fn a_hung_check_is_cut_at_its_limit() {
        let dir = std::env::temp_dir();
        let slow = if cfg!(windows) {
            "ping -n 30 127.0.0.1 >nul"
        } else {
            "sleep 30"
        };
        let start = std::time::Instant::now();
        let err = run_check_for(&dir, slow, std::time::Duration::from_secs(1)).unwrap_err();
        assert!(err.contains("lo corté"), "{err}");
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn a_failing_check_returns_the_end_of_its_output() {
        let dir = std::env::temp_dir();
        assert_eq!(run_check(&dir, "echo ok"), Ok(()));
        let err = run_check(&dir, "echo uno && echo dos && exit 1").unwrap_err();
        assert!(err.contains("uno") && err.ends_with("dos"), "{err}");
        assert_eq!(tail("a\n\nb\nc\n", 2), "b\nc");
    }

    #[test]
    fn project_instructions_come_trimmed_and_only_if_there_is_text() {
        let repo = std::env::temp_dir().join(format!("orion-instr-{}", std::process::id()));
        std::fs::create_dir_all(repo.join(".orion")).unwrap();
        assert_eq!(project_instructions(&repo), None);
        let file = repo.join(INSTRUCTIONS_FILE);
        std::fs::write(&file, " \n\n").unwrap();
        assert_eq!(project_instructions(&repo), None);
        std::fs::write(&file, "\u{feff}Pasa los tests.\n").unwrap();
        assert_eq!(
            project_instructions(&repo).as_deref(),
            Some("Pasa los tests.")
        );
        std::fs::remove_dir_all(repo).unwrap();
    }

    #[test]
    fn the_planner_is_told_about_the_map_only_when_there_is_one() {
        let all = legacy_catalog(&[]);
        assert!(instructions("x", &all, Some("AGENTS.md"), None, None).contains("AGENTS.md"));
        assert!(!instructions("x", &all, None, None, None).contains(".md"));
    }

    #[test]
    fn the_planner_gets_the_graph_digest_only_when_present() {
        let all = legacy_catalog(&[]);
        let graph = crate::file_graph::build_from_sources(
            PathBuf::new(),
            &[("src/a.rs", "mod b;"), ("src/b.rs", "")],
        );
        let digest = crate::file_graph::planner_digest(&graph, 8);
        let with = instructions("x", &all, None, Some(&digest), None);
        assert!(with.contains("Resumen del grafo"), "{with}");
        assert!(with.contains(&digest), "{with}");
        let without = instructions("x", &all, None, None, None);
        assert!(!without.contains("Resumen del grafo"), "{without}");
        let empty = instructions("x", &all, None, Some("   \n"), None);
        assert!(!empty.contains("Resumen del grafo"), "{empty}");
    }

    #[test]
    fn task_file_mentions_orion_graph_query() {
        let s = Subtask {
            title: "Cambios".into(),
            prompt: "Edita src/a.rs".into(),
            start_here: "Empieza por: src/a.rs.".into(),
            ..Subtask::default()
        };
        let with_files = task_text(&s, None, None, "", None, None);
        assert!(with_files.contains("orion graph query"), "{with_files}");
        let empty_files = Subtask {
            title: "Cambios".into(),
            prompt: "Edita src/a.rs".into(),
            ..Subtask::default()
        };
        let without_files = task_text(&empty_files, None, None, "", None, None);
        assert!(
            without_files.contains("orion graph query"),
            "{without_files}"
        );
    }

    #[test]
    fn the_template_gets_the_prompt_without_bang_or_percent() {
        let s = |executor: &str| executor.to_string();
        let prompt = "Corre 100% de los tests! ya";
        let all = legacy_catalog(&[
            executor("junie", "", "junie --model=mix.normal --prompt={prompt}"),
            executor("opencode", "", "opencode -m deepseek/x --prompt {prompt}"),
            executor("plano", "", "plano --rapido"),
        ]);
        let q = "'";
        let sh = &SHELLS[0];
        let junie = agent_command(sh, &s("junie"), &all, prompt);
        assert_eq!(
            junie,
            format!("junie --model=mix.normal --prompt={q}Corre 100 de los tests ya{q}")
        );
        let opencode = agent_command(sh, &s("opencode"), &all, prompt);
        assert_eq!(
            opencode,
            format!("opencode -m deepseek/x --prompt {q}Corre 100 de los tests ya{q}")
        );
        // Sin {prompt}, va al final.
        let plano = agent_command(sh, &s("plano"), &all, prompt);
        assert_eq!(
            plano,
            format!("plano --rapido {q}Corre 100 de los tests ya{q}")
        );
        for c in [junie, opencode, plano] {
            assert!(!c.contains(['!', '%']), "{c}");
        }
    }

    fn with_files(files: &[&str], after: &[usize]) -> Subtask {
        Subtask {
            files: files.iter().map(|f| f.to_string()).collect(),
            after: after.to_vec(),
            ..Subtask::default()
        }
    }

    #[test]
    fn invented_paths_are_dropped_and_new_files_are_marked() {
        let root = std::env::temp_dir().join(format!("orion-files-{}", std::process::id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.rs"), "").unwrap();
        let raw = [
            r".\src\a.rs",
            "src/a.rs",
            "src/b.rs",
            "inventada/c.rs",
            "../fuera.rs",
            "src",
            "",
        ];
        let mut plan = [with_files(&raw, &[]), with_files(&["inventada/c.rs"], &[])];
        map_files(&mut plan, &root, None);
        assert_eq!(plan[0].files, ["src/a.rs", "src/b.rs"]);
        assert_eq!(
            plan[0].start_here,
            "Empieza por: src/a.rs, src/b.rs (a crear). Lee estos antes de buscar en el resto \
             del repo."
        );
        let text = task_text(&plan[0], Some("AGENTS.md"), None, "", None, None);
        let at = |t: &str| text.find(t).unwrap();
        assert!(at("lee AGENTS.md") < at("Empieza por:"), "{text}");
        // Sin archivos válidos, no hay línea.
        assert!(plan[1].files.is_empty() && plan[1].start_here.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_the_files_of_parallel_subtasks_are_forbidden() {
        // A y B en paralelo; C va después de A, y D después de C.
        let mut plan = [
            with_files(&["Cargo.toml"], &[]),
            with_files(&["README.md", "Cargo.toml"], &[]),
            with_files(&["build.rs"], &[0]),
            with_files(&[], &[2]),
        ];
        plan[1].title = "B".into();
        map_files(&mut plan, Path::new(env!("CARGO_MANIFEST_DIR")), None);
        forbid_parallel(&mut plan);
        // Sin `build.rs` (C espera a A) ni `Cargo.toml` (también es propio).
        let a = &plan[0].start_here;
        assert!(a.starts_with("Empieza por: Cargo.toml."), "{a}");
        assert!(
            a.ends_with(" No toques: README.md (son de «B», que corre en paralelo)."),
            "{a}"
        );
        // Sin archivos propios igual se avisa; a lo que espera (C y, a través de ella, A), no.
        assert_eq!(
            plan[3].start_here,
            " No toques: README.md, Cargo.toml (son de «B», que corre en paralelo)."
        );
    }

    #[test]
    fn neighbors_put_users_first_by_degree_up_to_the_cap() {
        let graph = crate::file_graph::build_from_sources(
            PathBuf::new(),
            &[
                ("a.md", "[b](b.md)"),
                ("b.md", ""),
                ("poco.md", "[a](a.md)"),
                ("zmucho.md", "[a](a.md) [b](b.md)"),
            ],
        );
        let own = ["a.md".to_string()];
        let (users, used) = neighbors(&graph, &own, 7);
        assert_eq!(users, ["zmucho.md", "poco.md"]);
        assert_eq!(used, ["b.md"]);
        assert_eq!(neighbors(&graph, &own, 1), (vec!["zmucho.md"], vec![]));
    }

    #[test]
    fn parallel_subtasks_clash_by_file_or_by_edge() {
        let graph = crate::file_graph::build_from_sources(
            PathBuf::new(),
            &[("a.md", "[b](b.md)"), ("b.md", ""), ("c.md", "")],
        );
        let mut plan = vec![
            with_files(&["b.md"], &[]),
            with_files(&["c.md"], &[]),
            with_files(&["a.md", "c.md"], &[]),
        ];
        assert_eq!(
            clashes(&plan, Some(&graph)),
            [
                ("a.md → b.md".to_string(), vec![0, 2]),
                ("c.md".to_string(), vec![1, 2]),
            ]
        );
        // Encadenar los resuelve, también cuando la espera es a través de otra.
        toggle_dependency(&mut plan, 0, 1).unwrap();
        toggle_dependency(&mut plan, 1, 2).unwrap();
        assert!(clashes(&plan, Some(&graph)).is_empty());
    }

    #[test]
    fn a_file_touched_by_several_parallel_subtasks_is_one_row() {
        let plan = vec![
            with_files(&["cli.py"], &[]),
            with_files(&["cli.py"], &[]),
            with_files(&["cli.py", "x.py"], &[0]),
        ];
        // #2 espera a #0, pero corre junto a #1: los tres están en la fila.
        assert_eq!(
            clashes(&plan, None),
            [("cli.py".to_string(), vec![0, 1, 2])]
        );
    }

    #[test]
    fn cancel_stops_the_running_planner() {
        let long = if cfg!(windows) {
            Command::new("ping")
                .args(["-n", "30", "127.0.0.1"])
                .stdout(Stdio::null())
                .spawn()
        } else {
            Command::new("sleep").arg("30").spawn()
        };
        let planner = Planner::default();
        *planner.lock().unwrap() = Some(long.unwrap());
        let start = std::time::Instant::now();
        cancel(&planner);
        assert!(planner.lock().unwrap().is_none());
        // Holgado porque `taskkill` tarda en el CI de Windows; sin cortarlo serían 30 s.
        assert!(
            start.elapsed() < std::time::Duration::from_secs(20),
            "no se cortó"
        );
        cancel(&planner); // sin nada corriendo, no hace nada
    }

    #[test]
    fn the_prompt_goes_in_one_quoted_line() {
        let prompt = "Arregla \"el\" test\nde l'app";
        let command = agent_command(&SHELLS[0], "claude-sonnet", &legacy_catalog(&[]), prompt);
        // PowerShell (Windows) y zsh (Mac) usan comillas simples, cada una con su escape.
        let expected = if cfg!(windows) {
            "claude --model sonnet 'Arregla ''el'' test de l''app'"
        } else {
            r"claude --model sonnet 'Arregla '\''el'\'' test de l'\''app'"
        };
        assert_eq!(command, expected);
    }

    #[test]
    fn project_run_prefers_worktree_and_falls_back_to_repo() {
        let root = std::env::temp_dir().join(format!("orion-run-{}", std::process::id()));
        let repo = root.join("repo");
        let worktree = root.join("worktree");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(repo.join(".orion")).unwrap();
        std::fs::create_dir_all(worktree.join(".orion")).unwrap();

        let pick = || project_run(&worktree).or_else(|| project_run(&repo));
        assert_eq!(pick(), None);

        std::fs::write(repo.join(".orion/run"), "  npm run dev  \n").unwrap();
        assert_eq!(pick().as_deref(), Some("npm run dev"));

        // Si el worktree define el suyo, gana sobre el del repo; si está vacío, cae al repo.
        std::fs::write(worktree.join(".orion/run"), "   \n").unwrap();
        assert_eq!(pick().as_deref(), Some("npm run dev"));

        std::fs::write(worktree.join(".orion/run"), "\u{feff}cargo run\n").unwrap();
        assert_eq!(pick().as_deref(), Some("cargo run"));

        let _ = std::fs::remove_dir_all(&root);
    }
}

/// Llama de verdad al planificador (gasta uso de tu cuenta): `cargo test real_plan -- --ignored`.
/// Otro que no sea Opus: `ORION_PLANNER=gemini cargo test real_plan -- --ignored`.
#[cfg(test)]
#[test]
#[ignore]
fn real_plan() {
    let dir = std::env::current_dir().unwrap();
    let graph = crate::file_graph::load_cached(&dir).ok().map(|l| l.graph);
    let (plan, offered) = plan(
        "Agrega un comentario de una línea arriba de fn main en src/main.rs",
        &dir,
        (all_planners().iter())
            .find(|p| std::env::var("ORION_PLANNER").is_ok_and(|id| id == p.id))
            .unwrap_or(&all_planners()[0]),
        &Planner::default(),
        &catalog(&Settings::default()),
        graph.as_ref(),
    )
    .unwrap();
    assert!(!plan.is_empty());
    // Lo que la ventana deja elegir es lo que se ofreció, y el plan eligió de ahí.
    assert!(plan.iter().all(|s| offered.contains(&s.executor)));
    eprintln!("{plan:#?}");
}
