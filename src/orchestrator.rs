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

/// Los ejecutores de Claude, siempre disponibles: id, para qué sirve (va en las instrucciones).
const CLAUDE: [(&str, &str); 3] = [
    (
        "claude-opus-5-5",
        "Diseño, arquitectura y problemas difíciles",
    ),
    ("claude-sonnet-5-5", "Funciones, arreglos y tests"),
    (
        "claude-haiku-5-5",
        "Cambios simples: renombrar, formatear y documentar",
    ),
];

/// Quién puede armar el plan. La ventana ofrece solo los que tienen `binary` instalado.
#[derive(Clone, Debug)]
pub(crate) struct PlannerCli {
    /// Lo que se guarda como elección: no cambia aunque cambie el orden de la lista.
    pub(crate) id: String,
    pub(crate) name: String,
    /// El CLI al que pertenece, para agrupar los modelos en la ventana.
    pub(crate) group: &'static str,
    pub(crate) binary: &'static str,
    pub(crate) about: String,
    /// Lo que se pasa a `--model`/`-m`; None = el que tenga configurado el CLI.
    pub(crate) model: Option<String>,
}

impl PlannerCli {
    fn new(
        id: &str,
        name: &str,
        group: &'static str,
        binary: &'static str,
        about: &str,
        model: Option<&str>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            group,
            binary,
            about: about.into(),
            model: model.map(Into::into),
        }
    }
}

/// Todos los planificadores: los de Claude, los otros CLIs con su modelo configurado y, después de
/// Codex, uno por cada modelo que Codex ofrece. Se arma una vez por sesión de Orion: la ventana
/// guarda la posición del elegido, así que la lista no puede cambiar mientras está abierta.
pub(crate) fn all_planners() -> &'static [PlannerCli] {
    static ALL: std::sync::OnceLock<Vec<PlannerCli>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| build_planners(&crate::cli_models::codex_models()))
}

fn build_planners(codex: &[crate::cli_models::CliModel]) -> Vec<PlannerCli> {
    let claude = |id: &str, name: &str, about: &str| {
        PlannerCli::new(id, name, "Claude Code", "claude", about, Some(id))
    };
    let mut all = vec![
        claude(
            "claude-opus-5-5",
            "Opus 5.5",
            "Recomendado. El mejor reparto en tareas grandes o con partes que dependen entre sí.",
        ),
        claude(
            "claude-sonnet-5-5",
            "Sonnet 5.5",
            "Más rápido y consume menos. Ideal para tareas acotadas.",
        ),
        claude(
            "claude-haiku-5-5",
            "Haiku 5.5",
            "El más económico. Úsalo cuando el reparto es evidente.",
        ),
        claude(
            "claude-fable-5-2",
            "Fable 5.2",
            "El más potente, para tareas muy complejas. Puede no estar incluido en tu plan.",
        ),
        PlannerCli::new(
            "codex",
            "Codex",
            "Codex",
            "codex",
            "Codex de OpenAI con tu cuenta y el modelo de su config.toml (sandbox de solo lectura).",
            None,
        ),
    ];
    for model in codex {
        let about = match model.about.as_str() {
            "" => "Codex de OpenAI con este modelo (sandbox de solo lectura).".to_string(),
            about => format!("{about} Con Codex, en sandbox de solo lectura."),
        };
        all.push(PlannerCli {
            id: crate::cli_models::codex_executor_id(model),
            name: model.name.clone(),
            group: "Codex",
            binary: "codex",
            about,
            model: Some(model.slug.clone()),
        });
    }
    all.extend([
        PlannerCli::new(
            "gemini",
            "Gemini",
            "Gemini CLI",
            "gemini",
            "Gemini CLI con tu cuenta de Google y el modelo que tenga configurado (modo plan: solo lectura).",
            None,
        ),
        PlannerCli::new(
            "qwen",
            "Qwen",
            "Qwen Code",
            "qwen",
            "Qwen Code con el modelo que tenga configurado (modo plan: solo lectura).",
            None,
        ),
        PlannerCli::new(
            "antigravity",
            "Antigravity",
            "Antigravity CLI",
            "agy",
            "Antigravity CLI de Google con el modelo que tenga configurado (modo plan: solo lectura).",
            None,
        ),
    ]);
    all
}

/// Los planificadores con su programa instalado, como índices en `all_planners()`.
pub(crate) fn planners() -> Vec<usize> {
    use crate::agents::{Located, locate};
    let all = all_planners();
    (0..all.len())
        .filter(|&i| matches!(locate(all[i].binary), Some(Located::Ready(_))))
        .collect()
}

/// Procedencia de la definición ganadora de un ejecutor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExecutorSource {
    Claude,
    Detected,
    Profile,
    Executor,
}

/// Catálogo sin ids repetidos. `installed` filtra luego los programas disponibles.
pub(crate) fn catalog(settings: &Settings) -> Vec<Executor> {
    catalog_with_sources(settings)
        .into_iter()
        .map(|(executor, _)| executor)
        .collect()
}

/// El mismo catálogo con su procedencia, para que la UI pueda mostrarla.
/// Precedencia: Claude < providers < perfiles < executors; dentro de cada capa gana el último.
/// `Detected` identifica los providers conocidos, aunque su binario todavía no esté instalado.
pub(crate) fn catalog_with_sources(settings: &Settings) -> Vec<(Executor, ExecutorSource)> {
    catalog_from(settings, &detected_codex_models())
}

/// Los modelos de Codex que entran al catálogo. En las pruebas, ninguno: así no dependen de lo
/// que tenga instalado la máquina donde corren (las de los modelos usan `catalog_from`).
fn detected_codex_models() -> Vec<crate::cli_models::CliModel> {
    if cfg!(test) {
        Vec::new()
    } else {
        crate::cli_models::codex_models()
    }
}

/// `catalog_with_sources` con los modelos de Codex a la vista. Claude Code no entra como agente
/// detectado: sus modelos ya están, y uno más «con el modelo por defecto» sobraría. Codex, con su
/// lista de modelos, entra con uno por modelo en vez del genérico; sin lista, como `codex`.
/// Apagar `codex` apaga también sus modelos; cada modelo se puede apagar por su id.
fn catalog_from(
    settings: &Settings,
    codex: &[crate::cli_models::CliModel],
) -> Vec<(Executor, ExecutorSource)> {
    let mut all: Vec<_> = CLAUDE
        .iter()
        .map(|(id, use_for)| {
            (
                Executor {
                    id: id.to_string(),
                    use_for: use_for.to_string(),
                    command: format!("claude --model {id} {{prompt}}"),
                },
                ExecutorSource::Claude,
            )
        })
        .collect();
    let mut insert =
        |executor: Executor, source| match all.iter_mut().find(|(old, _)| old.id == executor.id) {
            Some(old) => *old = (executor, source),
            None => all.push((executor, source)),
        };
    if settings.auto_executors {
        let off = |id: &str| settings.disabled_executors.iter().any(|d| d == id);
        for provider in PROVIDERS {
            let id = slug(provider.name);
            if provider.command == "claude" {
                continue;
            }
            if provider.command == "codex" && !codex.is_empty() {
                if !off(&id) {
                    for model in codex {
                        let executor = crate::cli_models::codex_executor(model);
                        if !off(&executor.id) {
                            insert(executor, ExecutorSource::Detected);
                        }
                    }
                }
                continue;
            }
            if let Some(command) = provider.executor
                && !off(&id)
            {
                insert(
                    Executor {
                        id,
                        use_for: provider.use_for.into(),
                        command: command.into(),
                    },
                    ExecutorSource::Detected,
                );
            }
        }
    }
    for agent in &settings.agents {
        if let (Some(use_for), Some(command)) = (&agent.use_for, &agent.executor) {
            insert(
                Executor {
                    id: agent.id.clone().unwrap_or_else(|| slug(&agent.name)),
                    use_for: use_for.clone(),
                    command: command.clone(),
                },
                ExecutorSource::Profile,
            );
        }
    }
    for executor in &settings.executors {
        insert(executor.clone(), ExecutorSource::Executor);
    }
    all
}

/// Del catálogo, solo los que tienen su programa (la primera palabra del comando) instalado.
fn installed(catalog: &[Executor]) -> Vec<Executor> {
    use crate::agents::{Located, locate};
    catalog
        .iter()
        .filter(|e| {
            let program = e.command.split_whitespace().next().unwrap_or_default();
            matches!(locate(program), Some(Located::Ready(_)))
        })
        .cloned()
        .collect()
}

/// Por qué un ejecutor no se puede usar (None = su programa está instalado).
pub(crate) fn problem(e: &Executor) -> Option<String> {
    use crate::agents::{Located, locate};
    let program = e.command.split_whitespace().next().unwrap_or_default();
    match locate(program) {
        Some(Located::Ready(_)) => None,
        Some(Located::Broken { missing }) => {
            Some(format!("instalación rota (falta {})", missing.display()))
        }
        None => Some(format!("no encuentro `{program}`")),
    }
}

/// Los ejecutores del catálogo que no se ofrecen, y por qué ("junie: no encuentro `junie`").
pub(crate) fn unavailable(catalog: &[Executor]) -> Vec<String> {
    catalog
        .iter()
        .filter_map(|e| Some(format!("{}: {}", e.id, problem(e)?)))
        .collect()
}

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

fn read_trimmed(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    // El Bloc de notas puede dejar un BOM, que `trim` no quita.
    let text = text.trim_start_matches('\u{feff}').trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Las instrucciones para el planificador, con la tarea al final. `schema` va en el texto para los
/// CLIs que no pueden hacerlo cumplir.
fn instructions(
    task: &str,
    executors: &[Executor],
    map: Option<&str>,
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
         Cada prompt tiene que pedirle al agente que, al terminar, haga commit de su trabajo en su rama.\n\
         {}Si conviene, la última subtarea puede ser una revisión del conjunto que dependa de las demás.\n\
         Escribe títulos y prompts en el idioma de la tarea.\n{answer}\nTarea:\n{task}",
        models.join("\n"),
        map.map_or_else(String::new, |m| {
            format!(
                "El repo tiene {m} en la raíz, con su estructura y sus convenciones: léelo antes de \
                 dividir la tarea. No lo repitas en los prompts, que cada agente lo lee igual.\n"
            )
        })
    )
}

/// El `claude -p` que está planificando, para poder cortarlo al cancelar (si no, sigue gastando uso).
pub(crate) type Planner = Arc<Mutex<Option<Child>>>;

/// Corta la planificación en curso, si hay una.
pub(crate) fn cancel(planner: &Planner) {
    if let Some(mut child) = planner.lock().unwrap().take() {
        let _ = child.kill();
        let _ = child.wait();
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
) -> Result<(Vec<Subtask>, Vec<String>), String> {
    let executors = installed(catalog);
    let (schema, name) = (schema(&executors), planner_cli.name.as_str());
    // Claude y Antigravity hacen cumplir el esquema y lo devuelven en `structured_output`.
    let enforced = matches!(planner_cli.binary, "claude" | "agy");
    let map = crate::project_map::find(dir);
    let prompt = instructions(
        task,
        &executors,
        map,
        (!enforced).then_some(schema.as_str()),
    );
    let mut cmd = program(planner_cli)?;
    cmd.args(planner_args(planner_cli, &schema, &prompt));
    let by_stdin = planner_cli.binary != "agy";
    let mut child = cmd
        .current_dir(dir)
        .stdin(if by_stdin {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("no pude abrir {name} ({e})"))?;
    // La tarea va por stdin: en Windows, los shims .cmd tienen reglas de comillas delicadas para los argumentos.
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(prompt.as_bytes())
            .map_err(|e| e.to_string())?;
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
        return Err("cancelado".into()); // `cancel` se lo llevó
    };
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() && stdout.trim().is_empty() {
        return Err(format!("{name} falló: {}", stderr.trim()));
    }
    let offered = executors.iter().map(|e| e.id.clone()).collect();
    let subtasks = if enforced {
        parse_plan(&stdout, &executors, name)
    } else {
        parse_text_plan(&stdout, &executors, name)
    };
    subtasks.map(|subtasks| (subtasks, offered))
}

/// Los argumentos del planificador, sin el programa. Salvo en Antigravity, el prompt llega por stdin.
fn planner_args(p: &PlannerCli, schema: &str, prompt: &str) -> Vec<String> {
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
        // agy no documenta leer el prompt por stdin: va como argumento. Es un binario nativo, sin
        // shim .cmd, así que las comillas no pasan por cmd.
        "agy" => vec![
            "--mode",
            "plan",
            "--output-format",
            "json",
            "--json-schema",
            schema,
            "--disable-slash-commands",
            "-p",
            prompt,
        ],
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

/// Lee lo que imprime `claude -p` o `agy -p` con `--output-format json`: el plan viene en
/// `structured_output`. Claude marca el fallo con `is_error` + `result`; agy, con `status` + `error`.
fn parse_plan(stdout: &str, executors: &[Executor], name: &str) -> Result<Vec<Subtask>, String> {
    #[derive(serde::Deserialize)]
    struct Output {
        #[serde(default)]
        is_error: bool,
        #[serde(default)]
        result: Option<String>,
        #[serde(default)]
        status: Option<String>,
        #[serde(default)]
        error: Option<serde_json::Value>,
        structured_output: Option<Plan>,
    }
    let output: Output = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("no entendí la respuesta de {name} ({e})"))?;
    if output.is_error || output.status.as_ref().is_some_and(|s| s != "SUCCESS") {
        let why = match (output.result, output.error, output.status) {
            (Some(r), _, _) => r,
            (_, Some(serde_json::Value::String(e)), _) => e,
            (_, Some(e), _) => e.to_string(),
            (_, _, s) => s.unwrap_or_default(),
        };
        return Err(format!("{name} no pudo planificar: {why}"));
    }
    let plan = output
        .structured_output
        .ok_or(format!("{name} no devolvió un plan"))?;
    check(plan.subtasks, executors)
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
        _ => return Err(format!("{name} no devolvió un plan: {}", stdout.trim())),
    };
    let plan: Plan = serde_json::from_str(json)
        .map_err(|e| format!("no entendí la respuesta de {name} ({e})"))?;
    check(plan.subtasks, executors)
}

/// Lo mismo para todos los planificadores: el comando que se lanza sale de acá.
fn check(subtasks: Vec<Subtask>, executors: &[Executor]) -> Result<Vec<Subtask>, String> {
    let subtasks: Vec<Subtask> = subtasks.into_iter().take(MAX_SUBTASKS).collect();
    if subtasks.is_empty() {
        return Err("el plan vino vacío".into());
    }
    // El esquema ya lo exige, pero el comando que se lanza sale de acá: no se confía en lo que llegó.
    if let Some(bad) = (subtasks.iter()).find(|s| !executors.iter().any(|e| e.id == s.executor)) {
        return Err(format!(
            "el plan pidió un ejecutor desconocido: {}",
            bad.executor
        ));
    }
    // Solo hacia atrás: así no puede haber ciclos y cada ronda sabe de qué ramas parte.
    for (i, s) in subtasks.iter().enumerate() {
        if let Some(bad) = s.after.iter().find(|&&j| j >= i) {
            return Err(format!(
                "el plan dice que «{}» (subtarea {i}) va después de la {bad}: solo puede depender de subtareas anteriores",
                s.title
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
fn waits(plan: &[Subtask]) -> Vec<Vec<usize>> {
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

/// Los pares de subtareas que correrían en paralelo (ninguna espera a la otra, ni a través de
/// terceras) y pueden chocar: `(a, b, por qué)`, con `a < b`.
/// ponytail: recorre todas las aristas por cada par en cada frame; con 6 subtareas alcanza.
pub(crate) fn clashes(plan: &[Subtask], graph: Option<&FileGraph>) -> Vec<(usize, usize, String)> {
    let waits = waits(plan);
    let mut found = Vec::new();
    for (b, second) in plan.iter().enumerate() {
        for (a, first) in plan.iter().enumerate().take(b) {
            if waits[b].contains(&a) {
                continue;
            }
            let (x, y) = (&first.files, &second.files);
            let shared = x.iter().find(|f| y.contains(f));
            let why = shared.map(|f| format!("tocan {f}")).or_else(|| {
                let g = graph?;
                g.edges.iter().find_map(|e| {
                    let (from, to) = (&g.nodes[e.from].path, &g.nodes[e.to].path);
                    let crossed = (x.contains(from) && y.contains(to))
                        || (y.contains(from) && x.contains(to));
                    crossed.then(|| format!("pueden chocar: {from} usa {to}"))
                })
            });
            if let Some(why) = why {
                found.push((a, b, why));
            }
        }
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
            return Err(discard(format!("no pude fusionar {branch}: {e}")));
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
const CHECK_LIMIT: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Corre `command` con la shell del sistema dentro de `dir`. Si falla, el final de su salida:
/// lo que importa (el error) queda al pie.
pub(crate) fn run_check(dir: &Path, command: &str) -> Result<(), String> {
    run_check_for(dir, command, CHECK_LIMIT)
}

/// `run_check` con un tope de tiempo: pasado `limit`, corta el comando (y lo que lanzó) y falla.
/// Sin ventana de consola: Orion es una app de ventana y `cmd` abriría una.
fn run_check_for(dir: &Path, command: &str, limit: std::time::Duration) -> Result<(), String> {
    let (shell, flag) = if cfg!(windows) {
        ("cmd", "/C")
    } else {
        ("sh", "-c")
    };
    let mut child = crate::update::quiet(shell)
        .args([flag, command])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("no pude correr «{command}»: {e}"))?;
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
                return Err(format!(
                    "«{command}» tardó más de {minutes} min y lo corté: revisa que no se quede \
                     esperando algo"
                ));
            }
            Err(e) => return Err(format!("no pude esperar a «{command}»: {e}")),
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
fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        let pid = child.id().to_string();
        let _ = crate::update::quiet("taskkill")
            .args(["/PID", &pid, "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Las últimas `n` líneas con texto.
fn tail(text: &str, n: usize) -> String {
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

fn program(p: &PlannerCli) -> Result<Command, String> {
    use crate::agents::{Located, locate};
    match locate(p.binary) {
        Some(Located::Ready(path)) => Ok(crate::update::quiet(&path.to_string_lossy())),
        Some(Located::Broken { missing }) => Err(format!(
            "la instalación de {} está rota (falta {}): reinstálala",
            p.name,
            missing.display()
        )),
        None => Err(format!("no encuentro {} (`{}`)", p.name, p.binary)),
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
    let template = (catalog.iter())
        .find(|e| e.id == subtask.executor)
        .map_or_else(
            || format!("claude --model {} {{prompt}}", subtask.executor),
            |e| e.command.clone(),
        );
    if template.contains("{prompt}") {
        template.replace("{prompt}", &quoted)
    } else {
        format!("{template} {quoted}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let all = build_planners(&models);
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
        let plain = build_planners(&[]);
        assert_eq!(plain[0].id, "claude-opus-5-5");
        assert_eq!(plain.iter().filter(|p| p.binary == "codex").count(), 1);
    }

    #[test]
    fn the_team_lists_models_instead_of_the_generic_agents() {
        let models = [codex_model("gpt-a", "GPT-A"), codex_model("gpt-b", "GPT-B")];
        let ids = |settings: &Settings, models: &[CliModel]| -> Vec<String> {
            catalog_from(settings, models)
                .into_iter()
                .map(|(e, _)| e.id)
                .collect()
        };
        let all = ids(&Settings::default(), &models);
        // Claude: sus modelos, sin un «Claude Code» con el modelo por defecto.
        assert!(!all.iter().any(|id| id == "claude-code"));
        assert!(CLAUDE.iter().all(|(id, _)| all.iter().any(|a| a == id)));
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
        let all = build_planners(&[codex_model("gpt-a", "GPT-A")]);
        let args = |id: &str| planner_args(all.iter().find(|p| p.id == id).unwrap(), "{}", "P");
        assert_eq!(args("codex"), ["exec", "--sandbox", "read-only", "-"]);
        assert_eq!(
            args("codex-gpt-a"),
            ["exec", "-m", "gpt-a", "--sandbox", "read-only", "-"]
        );
        assert_eq!(
            args("claude-haiku-5-5")[..3],
            ["-p", "--model", "claude-haiku-5-5"]
        );
        assert_eq!(
            args("gemini"),
            ["--approval-mode", "plan", "-p", "Responde"]
        );
        // El prompt solo va como argumento en Antigravity.
        assert_eq!(args("antigravity").last().map(String::as_str), Some("P"));
        assert!(!args("codex-gpt-a").contains(&"P".to_string()));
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
            agent_command(&SHELLS[0], &plan[0], &all, None),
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
                format!(r#"{{"title":"T","prompt":"p","executor":"claude-haiku-5-5","after":{a}}}"#)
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
            subtask("claude-haiku-5-5")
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
        assert!(!note.contains('`'), "sin comillas invertidas: {note}");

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
            subtask("claude-haiku-5-5")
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
        let text = "Listo:\n```json\n{\"subtasks\":[{\"title\":\"T\",\"prompt\":\"p\",\"executor\":\"claude-haiku-5-5\"}]}\n```";
        assert_eq!(
            parse_text_plan(text, &legacy_catalog(&[]), "Gemini").unwrap()[0].title,
            "T"
        );
        let agy = r#"{"status":"SUCCESS","response":"","structured_output":{"subtasks":[{"title":"T","prompt":"p","executor":"claude-haiku-5-5"}]}}"#;
        assert_eq!(
            parse_plan(agy, &legacy_catalog(&[]), "Antigravity").unwrap()[0].title,
            "T"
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
        assert!(instructions("x", &all, None, None).contains("- junie: mix"));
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
        assert_eq!(
            ids(&base),
            ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"]
        );
        assert_eq!(base[1].command, "claude --model claude-sonnet-5-5 {prompt}");
        // Uno nuevo se agrega; uno con el id de uno de Claude lo reemplaza.
        let own = executor("claude-haiku-5-5", "otro", "mi-haiku {prompt}");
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
    fn every_subtask_starts_by_reading_the_map() {
        let s = Subtask {
            title: "x".into(),
            prompt: "Agrega un test".into(),
            executor: "agente".into(),
            ..Subtask::default()
        };
        let all = legacy_catalog(&[executor("agente", "", "agente {prompt}")]);
        let con = agent_command(&SHELLS[0], &s, &all, Some("AGENTS.md"));
        assert!(con.contains("lee AGENTS.md"), "{con}");
        assert!(con.ends_with("Agrega un test'"), "{con}");
        // Sin mapa en el repo, no se le pide leer nada.
        let sin = agent_command(&SHELLS[0], &s, &all, None);
        assert!(!sin.contains("AGENTS.md"), "{sin}");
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
        assert!(instructions("x", &all, Some("AGENTS.md"), None).contains("AGENTS.md"));
        assert!(!instructions("x", &all, None, None).contains(".md"));
    }

    #[test]
    fn the_template_gets_the_prompt_without_bang_or_percent() {
        let s = |executor: &str| Subtask {
            title: "x".into(),
            prompt: "Corre 100% de los tests! ya".into(),
            executor: executor.into(),
            ..Subtask::default()
        };
        let all = legacy_catalog(&[
            executor("junie", "", "junie --model=mix.normal --prompt={prompt}"),
            executor("opencode", "", "opencode -m deepseek/x --prompt {prompt}"),
            executor("plano", "", "plano --rapido"),
        ]);
        let q = "'";
        let sh = &SHELLS[0];
        let junie = agent_command(sh, &s("junie"), &all, None);
        assert_eq!(
            junie,
            format!("junie --model=mix.normal --prompt={q}Corre 100 de los tests ya{q}")
        );
        let opencode = agent_command(sh, &s("opencode"), &all, None);
        assert_eq!(
            opencode,
            format!("opencode -m deepseek/x --prompt {q}Corre 100 de los tests ya{q}")
        );
        // Sin {prompt}, va al final.
        let plano = agent_command(sh, &s("plano"), &all, None);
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
        let command = agent_command(&SHELLS[0], &plan[0], &[], Some("AGENTS.md"));
        let at = |text: &str| command.find(text).unwrap();
        assert!(at("lee AGENTS.md") < at("Empieza por:"), "{command}");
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
                (0, 2, "pueden chocar: a.md usa b.md".to_string()),
                (1, 2, "tocan c.md".to_string()),
            ]
        );
        // Encadenar los resuelve, también cuando la espera es a través de otra.
        toggle_dependency(&mut plan, 0, 1).unwrap();
        toggle_dependency(&mut plan, 1, 2).unwrap();
        assert!(clashes(&plan, Some(&graph)).is_empty());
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
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "no se cortó"
        );
        cancel(&planner); // sin nada corriendo, no hace nada
    }

    #[test]
    fn the_prompt_goes_in_one_quoted_line() {
        let s = Subtask {
            title: "x".into(),
            prompt: "Arregla \"el\" test\nde l'app".into(),
            executor: "claude-sonnet-5-5".into(),
            ..Subtask::default()
        };
        let command = agent_command(&SHELLS[0], &s, &legacy_catalog(&[]), None);
        // PowerShell (Windows) y zsh (Mac) usan comillas simples, cada una con su escape.
        let expected = if cfg!(windows) {
            "claude --model claude-sonnet-5-5 'Arregla ''el'' test de l''app'"
        } else {
            r"claude --model claude-sonnet-5-5 'Arregla '\''el'\'' test de l'\''app'"
        };
        assert_eq!(command, expected);
    }
}

/// Llama de verdad al planificador (gasta uso de tu cuenta): `cargo test real_plan -- --ignored`.
/// Otro que no sea Opus: `ORION_PLANNER=gemini cargo test real_plan -- --ignored`.
#[cfg(test)]
#[test]
#[ignore]
fn real_plan() {
    let dir = std::env::current_dir().unwrap();
    let (plan, offered) = plan(
        "Agrega un comentario de una línea arriba de fn main en src/main.rs",
        &dir,
        (all_planners().iter())
            .find(|p| std::env::var("ORION_PLANNER").is_ok_and(|id| id == p.id))
            .unwrap_or(&all_planners()[0]),
        &Planner::default(),
        &catalog(&Settings::default()),
    )
    .unwrap();
    assert!(!plan.is_empty());
    // Lo que la ventana deja elegir es lo que se ofreció, y el plan eligió de ahí.
    assert!(plan.iter().all(|s| offered.contains(&s.executor)));
    eprintln!("{plan:#?}");
}
