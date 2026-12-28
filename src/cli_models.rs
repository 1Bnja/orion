//! Los modelos que ofrece cada CLI de agente, para elegirlos por nombre en el orquestador.
//!
//! Codex guarda la lista que le da su servidor en `~/.codex/models_cache.json` (o en `$CODEX_HOME`):
//! la lee de ahí, sin red ni sesión. Los que su servidor marca como ocultos no se ofrecen.
//! Claude Code recibe la familia (`--model opus`) y la resuelve él al último modelo; de su caché
//! (`~/.claude/cache/model-catalog/`) sale solo qué versión es hoy, para mostrarla.
//! OpenCode lista los suyos (incluidos los de Ollama) con `opencode models --verbose`: una línea
//! `provider/modelo` por modelo, seguida de un JSON con su nombre para mostrar.
//! Antigravity CLI lista los suyos con `agy models`: una línea `slug<TAB>Nombre` por modelo.

use crate::agents::{Located, locate};
use crate::config::Executor;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// El nombre con versión del último modelo de una familia de Claude («claude-opus» → «Opus 5.6»).
/// `None` si `id` no es una familia o si Claude Code no dejó su catálogo.
pub(crate) fn claude_version_name(id: &str) -> Option<String> {
    let family = id.strip_prefix("claude-")?;
    // Con guion ya es una versión («claude-opus-5»): no se le busca una más nueva.
    if family.is_empty() || family.contains('-') {
        return None;
    }
    let prefix = format!("{id}-");
    (claude_models().into_iter())
        .find(|m| m.slug.starts_with(&prefix))
        .map(|m| m.name)
}

/// Los modelos actuales de Claude Code, releídos cada 30 s. En las pruebas, ninguno: así no
/// dependen de lo que tenga instalado la máquina.
fn claude_models() -> Vec<CliModel> {
    static CACHE: Mutex<Option<(Instant, Vec<CliModel>)>> = Mutex::new(None);
    if cfg!(test) {
        return Vec::new();
    }
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*cache {
        Some((at, models)) if at.elapsed() < Duration::from_secs(30) => models.clone(),
        _ => {
            let models = read_claude_catalog().unwrap_or_default();
            *cache = Some((Instant::now(), models.clone()));
            models
        }
    }
}

/// El catálogo más reciente: hay un `…-cc.json` por cuenta (los `-ccd` son de la app de escritorio).
/// ponytail: es un archivo interno de Claude Code, sin formato garantizado. Si cambia, se ve «Opus»
/// sin la versión; lo que se ejecuta no depende de él.
fn read_claude_catalog() -> Option<Vec<CliModel>> {
    let dir = crate::usage::claude_home()?.join("cache/model-catalog");
    let newest = (std::fs::read_dir(dir).ok()?.flatten())
        .filter(|f| f.file_name().to_string_lossy().ends_with("-cc.json"))
        .max_by_key(|f| f.metadata().and_then(|m| m.modified()).ok())?;
    let text = std::fs::read_to_string(newest.path()).ok()?;
    Some(parse_claude_catalog(&text))
}

/// Los de la sección `main`: el último de cada familia (los anteriores van en `overflow`).
fn parse_claude_catalog(text: &str) -> Vec<CliModel> {
    let value: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let models = value["catalog"]["config"]["models"].as_array();
    (models.into_iter().flatten())
        .filter(|m| m["section"] == "main")
        .filter_map(|m| {
            let name = m["name"].as_str()?.trim();
            (!name.is_empty()).then_some(CliModel {
                slug: m["id"].as_str()?.into(),
                name: name.into(),
                about: String::new(),
            })
        })
        .collect()
}

/// Un modelo de un CLI.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CliModel {
    /// Lo que se pasa a `-m`.
    pub(crate) slug: String,
    /// Como lo muestra el CLI («GPT-6.2-Sol»).
    pub(crate) name: String,
    /// Para qué sirve, según el CLI (puede venir vacío).
    pub(crate) about: String,
}

/// Los modelos visibles de Codex, del mejor al último según su prioridad. Sin caché, vacío.
/// Se vuelve a leer cada 30 s: Codex la renueva sola cuando se usa.
pub(crate) fn codex_models() -> Vec<CliModel> {
    static CACHE: Mutex<Option<(Instant, Vec<CliModel>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*cache {
        Some((at, models)) if at.elapsed() < Duration::from_secs(30) => models.clone(),
        _ => {
            let models = codex_home()
                .and_then(|dir| std::fs::read_to_string(dir.join("models_cache.json")).ok())
                .map(|text| parse_codex_cache(&text))
                .unwrap_or_default();
            *cache = Some((Instant::now(), models.clone()));
            models
        }
    }
}

fn codex_home() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CODEX_HOME").filter(|d| !d.is_empty()) {
        return Some(dir.into());
    }
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(|home| PathBuf::from(home).join(".codex"))
}

/// Los modelos de `models_cache.json` con `visibility = "list"`, ordenados por `priority`.
/// Se descartan los que tienen un nombre que no se puede poner en una shell sin comillas.
pub(crate) fn parse_codex_cache(text: &str) -> Vec<CliModel> {
    #[derive(serde::Deserialize)]
    struct Cache {
        #[serde(default)]
        models: Vec<Entry>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        slug: String,
        #[serde(default)]
        display_name: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        visibility: Option<String>,
        #[serde(default)]
        priority: Option<i64>,
    }
    let Ok(cache) = serde_json::from_str::<Cache>(text) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = (cache.models.into_iter())
        .filter(|m| m.visibility.as_deref() == Some("list") && safe_slug(&m.slug))
        .collect();
    entries.sort_by_key(|m| m.priority.unwrap_or(i64::MAX));
    entries
        .into_iter()
        .map(|m| CliModel {
            name: (m.display_name.filter(|n| !n.trim().is_empty()))
                .unwrap_or_else(|| m.slug.clone()),
            about: m.description.unwrap_or_default().trim().to_string(),
            slug: m.slug,
        })
        .collect()
}

/// Solo letras, números y `-._`: el nombre va tal cual en el comando del agente.
fn safe_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._".contains(c))
}

/// El id del ejecutor de Codex con ese modelo («codex-gpt-6-2-sol»).
pub(crate) fn codex_executor_id(model: &CliModel) -> String {
    let slug = (model.slug.split(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    format!("codex-{slug}")
}

/// Un ejecutor de Codex fijo en `model`, en modo interactivo como el de Codex sin modelo.
pub(crate) fn codex_executor(model: &CliModel) -> Executor {
    let use_for = if model.about.is_empty() {
        format!(
            "implementar cambios, depurar y escribir tests con Codex ({})",
            model.name
        )
    } else {
        format!("{} (Codex con {})", model.about, model.name)
    };
    Executor {
        id: codex_executor_id(model),
        use_for,
        command: format!("codex -m {} {{prompt}}", model.slug),
    }
}

/// Los modelos que conoce OpenCode (`opencode models`). Si falla (no está instalado, o sale con
/// error), vacío, y el fallo también se cachea.
/// `opencode models` tarda cerca de 2 s y la ventana lo pregunta en cada frame: como `locate`,
/// solo la primera vez espera; después contesta con lo último y, pasados 30 s, renueva en un hilo.
/// Esa primera vez la hace `orchestrator::preload` al abrir Orion.
pub(crate) fn opencode_models() -> Vec<CliModel> {
    static CACHE: Mutex<Option<(Instant, Vec<CliModel>)>> = Mutex::new(None);
    let lock = || CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let mut cache = lock();
    match &mut *cache {
        Some((at, models)) => {
            if at.elapsed() >= Duration::from_secs(30) {
                // Se marca antes de lanzar el hilo: así no sale uno por frame.
                *at = Instant::now();
                std::thread::spawn(move || {
                    let found = list_opencode_models();
                    *lock() = Some((Instant::now(), found));
                });
            }
            models.clone()
        }
        None => {
            let models = list_opencode_models();
            *cache = Some((Instant::now(), models.clone()));
            models
        }
    }
}

fn list_opencode_models() -> Vec<CliModel> {
    // Con su ruta: en Windows npm lo instala como `opencode.cmd`, y `Command` por nombre solo
    // encuentra `.exe`.
    let Some(Located::Ready(path)) = locate("opencode") else {
        return Vec::new();
    };
    // Un OpenCode sin `--verbose` sale con error: entonces, la lista sin nombres.
    let run = |args: &[&str]| {
        crate::process::quiet(&path.to_string_lossy())
            .args(args)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| parse_opencode_models(&String::from_utf8_lossy(&out.stdout)))
    };
    run(&["models", "--verbose"])
        .or_else(|| run(&["models"]))
        .unwrap_or_default()
}

/// Una línea `provider/modelo` por modelo, que puede ir seguida (con `--verbose`) de un JSON
/// indentado con su `name` («DeepSeek V4.1 Flash 1017»); sin JSON, el nombre es el slug.
/// Se ignoran las vacías y las que no son de esa forma o llevan algo que una shell interpretaría;
/// sin repetidos. El modelo puede llevar más `/` (`openrouter/anthropic/claude`).
pub(crate) fn parse_opencode_models(stdout: &str) -> Vec<CliModel> {
    let mut models: Vec<CliModel> = Vec::new();
    // El modelo al que pertenecen las líneas de JSON que siguen, y esas líneas.
    let mut current: Option<CliModel> = None;
    let mut json = String::new();
    let mut flush = |current: &mut Option<CliModel>, json: &mut String| {
        if let Some(mut model) = current.take() {
            let name = serde_json::from_str::<serde_json::Value>(json)
                .ok()
                .and_then(|v| v["name"].as_str().map(str::trim).map(String::from))
                .filter(|n| !n.is_empty());
            if let Some(name) = name {
                model.name = name;
            }
            if !models.iter().any(|m| m.slug == model.slug) {
                models.push(model);
            }
        }
        json.clear();
    };
    // Dentro del JSON: de una línea que empieza con `{` hasta la `}` sin indentar que lo cierra.
    let mut in_json = false;
    for raw in stdout.lines() {
        if in_json || raw.starts_with('{') {
            in_json = raw != "}";
            json.push_str(raw);
            json.push('\n');
            continue;
        }
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        flush(&mut current, &mut json);
        let valid = line
            .split_once('/')
            .is_some_and(|(provider, model)| !provider.is_empty() && !model.is_empty());
        if valid && safe_model(line) {
            current = Some(CliModel {
                slug: line.into(),
                name: line.into(),
                about: String::new(),
            });
        }
    }
    flush(&mut current, &mut json);
    models
}

/// Como `safe_slug`, más `/` y `:` (`ollama/qwen3:8b`): no tienen significado para una shell.
fn safe_model(slug: &str) -> bool {
    !slug.is_empty()
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._/:".contains(c))
}

/// El id del ejecutor de OpenCode con ese modelo («opencode-ollama-qwen3-8b»).
pub(crate) fn opencode_executor_id(model: &CliModel) -> String {
    let slug = (model.slug.split(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    format!("opencode-{slug}")
}

/// Un ejecutor de OpenCode con el modelo fijado, interactivo como el genérico. El `-m` gana sobre
/// el modelo que tenga elegido OpenCode.
pub(crate) fn opencode_executor(model: &CliModel) -> Executor {
    Executor {
        id: opencode_executor_id(model),
        use_for: format!("programar con OpenCode ({})", model.name),
        command: format!("opencode -m {} --prompt {{prompt}}", model.slug),
    }
}

/// Los modelos que ofrece Antigravity CLI (`agy models`), cacheados 30 s y refrescados en un hilo
/// para no frenar la ventana.
pub(crate) fn antigravity_models() -> Vec<CliModel> {
    static CACHE: Mutex<Option<(Instant, Vec<CliModel>)>> = Mutex::new(None);
    let lock = || CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let mut cache = lock();
    match &mut *cache {
        Some((at, models)) => {
            if at.elapsed() >= Duration::from_secs(30) {
                *at = Instant::now();
                std::thread::spawn(move || {
                    let found = list_antigravity_models();
                    *lock() = Some((Instant::now(), found));
                });
            }
            models.clone()
        }
        None => {
            let models = list_antigravity_models();
            *cache = Some((Instant::now(), models.clone()));
            models
        }
    }
}

fn list_antigravity_models() -> Vec<CliModel> {
    let Some(Located::Ready(path)) = locate("agy") else {
        return Vec::new();
    };
    crate::process::quiet(&path.to_string_lossy())
        .arg("models")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| parse_antigravity_models(&String::from_utf8_lossy(&out.stdout)))
        .unwrap_or_default()
}

/// Una línea `slug\tNombre` por modelo (como imprime `agy models`), ignorando encabezados como
/// `Fetching available models...`, slugs inseguros para la shell y duplicados.
pub(crate) fn parse_antigravity_models(stdout: &str) -> Vec<CliModel> {
    let mut models: Vec<CliModel> = Vec::new();
    for raw in stdout.lines() {
        let Some((slug, name)) = raw.split_once('\t') else {
            continue;
        };
        let slug = slug.trim();
        let name = name.trim();
        if !safe_slug(slug) || models.iter().any(|m| m.slug == slug) {
            continue;
        }
        models.push(CliModel {
            slug: slug.into(),
            name: if name.is_empty() {
                slug.into()
            } else {
                name.into()
            },
            about: String::new(),
        });
    }
    models
}

/// El id del ejecutor de Antigravity con ese modelo («antigravity-gemini-4-neon-high»).
pub(crate) fn antigravity_executor_id(model: &CliModel) -> String {
    let slug = (model.slug.split(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    format!("antigravity-{slug}")
}

/// Un ejecutor de Antigravity fijo en `model`, en modo interactivo como el genérico.
pub(crate) fn antigravity_executor(model: &CliModel) -> Executor {
    Executor {
        id: antigravity_executor_id(model),
        use_for: format!("programar con Antigravity ({})", model.name),
        command: format!("agy --model {} -i {{prompt}}", model.slug),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CACHE: &str = r#"{
        "fetched_at": "2026-12-01T00:00:00Z",
        "models": [
            {"slug": "gpt-b", "display_name": "GPT-B", "description": "Rápido", "visibility": "list", "priority": 2},
            {"slug": "oculto", "display_name": "Oculto", "visibility": "hide", "priority": 0},
            {"slug": "gpt-a", "display_name": "GPT-A", "description": " El mejor ", "visibility": "list", "priority": 1, "otro": [1, 2]},
            {"slug": "a;rm -rf", "display_name": "Malo", "visibility": "list", "priority": 3},
            {"slug": "gpt-c", "visibility": "list"}
        ]
    }"#;

    #[test]
    fn lists_the_visible_models_by_priority() {
        let models = parse_codex_cache(CACHE);
        let slugs: Vec<_> = models.iter().map(|m| m.slug.as_str()).collect();
        assert_eq!(slugs, ["gpt-a", "gpt-b", "gpt-c"]);
        assert_eq!(models[0].name, "GPT-A");
        assert_eq!(models[0].about, "El mejor");
        // Sin nombre para mostrar, el slug.
        assert_eq!(models[2].name, "gpt-c");
    }

    #[test]
    fn a_broken_or_empty_cache_has_no_models() {
        for text in ["", "no es json", "{}", r#"{"models": []}"#, "[]"] {
            assert!(parse_codex_cache(text).is_empty(), "{text:?}");
        }
    }

    #[test]
    fn the_executor_passes_the_model_and_keeps_the_prompt() {
        let model = &parse_codex_cache(CACHE)[0];
        let executor = codex_executor(model);
        assert_eq!(executor.id, "codex-gpt-a");
        assert_eq!(executor.command, "codex -m gpt-a {prompt}");
        assert!(executor.use_for.contains("El mejor"));
        let dotted = CliModel {
            slug: "gpt-6.2-sol".into(),
            name: "GPT-6.2-Sol".into(),
            about: String::new(),
        };
        assert_eq!(codex_executor_id(&dotted), "codex-gpt-6-2-sol");
        assert!(codex_executor(&dotted).use_for.contains("GPT-6.2-Sol"));
    }

    #[test]
    fn opencode_models_are_one_provider_slash_model_per_line() {
        let out = "opencode/big-pickle

  ollama/qwen3:8b  
sin-barra
/x
a/
x;rm/y
ollama/$(id)
opencode/big-pickle
foo/bar/baz

";
        let slugs: Vec<_> = parse_opencode_models(out)
            .into_iter()
            .map(|m| m.slug)
            .collect();
        assert_eq!(
            slugs,
            ["opencode/big-pickle", "ollama/qwen3:8b", "foo/bar/baz"]
        );
        assert!(parse_opencode_models("").is_empty());
    }

    #[test]
    fn verbose_opencode_output_gives_the_display_name() {
        let out = r#"deepseek/deepseek-flash
{
  "id": "deepseek-flash",
  "name": "DeepSeek V4.1 Flash 1017",
  "limit": {
    "context": 1048576
  }
}
ollama/qwen3:8b
{
  "id": "qwen3:8b"
}
x;rm/y
{
  "name": "Malo"
}
"#;
        let models = parse_opencode_models(out);
        let pairs: Vec<_> = (models.iter())
            .map(|m| (m.slug.as_str(), m.name.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("deepseek/deepseek-flash", "DeepSeek V4.1 Flash 1017"),
                ("ollama/qwen3:8b", "ollama/qwen3:8b"),
            ]
        );
    }

    #[test]
    fn the_opencode_executor_pins_the_model() {
        let model = &parse_opencode_models("ollama/qwen3:8b")[0];
        assert_eq!(opencode_executor_id(model), "opencode-ollama-qwen3-8b");
        assert_eq!(
            opencode_executor(model).command,
            "opencode -m ollama/qwen3:8b --prompt {prompt}"
        );
    }

    #[test]
    fn antigravity_models_parse_tab_separated_lines_and_build_executor() {
        let out = "Fetching available models...
gemini-4-neon-high\tGemini Neon (High)
gemini-4-neon-high\tDuplicado
bad;slug\tMalo
claude-sonnet-5-5-high\tClaude Sonnet 5.5 (High)
solo-slug\t
";
        let models = parse_antigravity_models(out);
        let pairs: Vec<_> = (models.iter())
            .map(|m| (m.slug.as_str(), m.name.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("gemini-4-neon-high", "Gemini Neon (High)"),
                ("claude-sonnet-5-5-high", "Claude Sonnet 5.5 (High)"),
                ("solo-slug", "solo-slug"),
            ]
        );
        let ex = antigravity_executor(&models[0]);
        assert_eq!(ex.id, "antigravity-gemini-4-neon-high");
        assert_eq!(ex.command, "agy --model gemini-4-neon-high -i {prompt}");
        assert!(ex.use_for.contains("Gemini Neon (High)"));
        assert!(parse_antigravity_models("").is_empty());
    }

    #[test]
    fn the_claude_catalog_gives_the_current_version_of_each_family() {
        let text = r#"{"version":2,"catalog":{"config":{"models":[
            {"id":"claude-opus-5-6","name":"Opus 5.6","section":"main"},
            {"id":"claude-opus-5-5","name":"Opus 5.5","section":"overflow"},
            {"id":"claude-sin-nombre-1","section":"main"},
            {"id":"claude-haiku-5-5","name":"Haiku 5.5","section":"main"}
        ]}}}"#;
        let models = parse_claude_catalog(text);
        let names: Vec<_> = models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Opus 5.6", "Haiku 5.5"]);
        for text in ["", "no es json", "{}", "[]", r#"{"catalog":{"config":[]}}"#] {
            assert!(parse_claude_catalog(text).is_empty(), "{text:?}");
        }
    }

    /// El catálogo de verdad de esta máquina: `cargo test real_claude_models -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_claude_models() {
        let models = read_claude_catalog().expect("no encontré el catálogo de Claude Code");
        for family in ["opus", "sonnet", "haiku", "fable"] {
            let prefix = format!("claude-{family}-");
            let model = models.iter().find(|m| m.slug.starts_with(&prefix));
            eprintln!("{family} · {:?}", model.expect(family).name);
        }
    }

    /// Lee la caché de verdad de esta máquina: `cargo test real_codex_models -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_codex_models() {
        let models = codex_models();
        assert!(!models.is_empty(), "no encontré models_cache.json de Codex");
        for model in &models {
            eprintln!("{} · {} · {}", model.slug, model.name, model.about);
        }
    }
}
