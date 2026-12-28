//! Qué hay para planificar y ejecutar: los planificadores de cada CLI y el catálogo de ejecutores,
//! con lo que está instalado y lo que no.

use super::*;

/// Los ejecutores de Claude, siempre disponibles: id, alias de `--model`, para qué sirve (va en las
/// instrucciones). El alias es la familia, sin versión: Claude Code lo resuelve al último modelo,
/// así que uno nuevo se usa sin actualizar Orion. Una versión fija va en un `[[executor]]`.
pub(super) const CLAUDE: [(&str, &str, &str); 3] = [
    (
        "claude-opus",
        "opus",
        "Diseño, arquitectura y problemas difíciles",
    ),
    ("claude-sonnet", "sonnet", "Funciones, arreglos y tests"),
    (
        "claude-haiku",
        "haiku",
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
    pub(super) fn new(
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
/// Codex, uno por cada modelo que Codex ofrece; igual con OpenCode. Se arma una vez por sesión de Orion: la ventana
/// guarda la posición del elegido, así que la lista no puede cambiar mientras está abierta.
pub(crate) fn all_planners() -> &'static [PlannerCli] {
    static ALL: std::sync::OnceLock<Vec<PlannerCli>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        build_planners(
            &crate::cli_models::codex_models(),
            &crate::cli_models::opencode_models(),
            &crate::cli_models::antigravity_models(),
        )
    })
}

pub(super) fn build_planners(
    codex: &[crate::cli_models::CliModel],
    opencode: &[crate::cli_models::CliModel],
    antigravity: &[crate::cli_models::CliModel],
) -> Vec<PlannerCli> {
    let claude = |alias: &str, name: &str, about: &str| {
        let id = format!("claude-{alias}");
        let version = crate::cli_models::claude_version_name(&id);
        let name = version.as_deref().unwrap_or(name);
        PlannerCli::new(&id, name, "Claude Code", "claude", about, Some(alias))
    };
    let mut all = vec![
        claude(
            "opus",
            "Opus",
            "Recomendado. El mejor reparto en tareas grandes o con partes que dependen entre sí.",
        ),
        claude(
            "sonnet",
            "Sonnet",
            "Más rápido y consume menos. Ideal para tareas acotadas.",
        ),
        claude(
            "haiku",
            "Haiku",
            "El más económico. Úsalo cuando el reparto es evidente.",
        ),
        claude(
            "fable",
            "Fable",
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
    all.push(PlannerCli::new(
        "opencode",
        "OpenCode",
        "OpenCode",
        "opencode",
        "OpenCode con el modelo que tenga elegido (agente «plan»: solo lectura).",
        None,
    ));
    // ponytail: un modelo de Ollama sin tool-calling puede fallar al leer el repo y planificar a
    // ciegas; no hay forma de saberlo de antemano.
    for model in opencode {
        all.push(PlannerCli {
            id: crate::cli_models::opencode_executor_id(model),
            name: model.name.clone(),
            group: "OpenCode",
            binary: "opencode",
            about: "OpenCode con este modelo (agente «plan»: solo lectura). Los de Ollama pueden fallar al leer el repo si no admiten herramientas.".into(),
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
    for model in antigravity {
        all.push(PlannerCli {
            id: crate::cli_models::antigravity_executor_id(model),
            name: model.name.clone(),
            group: "Antigravity CLI",
            binary: "agy",
            about: "Antigravity CLI de Google con este modelo (modo plan: solo lectura).".into(),
            model: Some(model.slug.clone()),
        });
    }
    all
}

/// Los planificadores con su programa instalado, como índices en `all_planners()`. De los modelos
/// de OpenCode, solo los favoritos.
pub(crate) fn planners(favorites: &[String]) -> Vec<usize> {
    use crate::agents::{Located, locate};
    let all = all_planners();
    (0..all.len())
        .filter(|&i| offered(&all[i], favorites))
        .filter(|&i| matches!(locate(all[i].binary), Some(Located::Ready(_))))
        .collect()
}

pub(super) fn offered(planner: &PlannerCli, favorites: &[String]) -> bool {
    planner.binary != "opencode" || planner.model.is_none() || favorites.contains(&planner.id)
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
    catalog_from(
        settings,
        &detected_codex_models(),
        &detected_opencode_models(),
        &detected_antigravity_models(),
    )
}

/// Los modelos de Codex que entran al catálogo. En las pruebas, ninguno: así no dependen de lo
/// que tenga instalado la máquina donde corren (las de los modelos usan `catalog_from`).
pub(super) fn detected_codex_models() -> Vec<crate::cli_models::CliModel> {
    if cfg!(test) {
        Vec::new()
    } else {
        crate::cli_models::codex_models()
    }
}

/// Lo mismo con OpenCode.
pub(super) fn detected_opencode_models() -> Vec<crate::cli_models::CliModel> {
    if cfg!(test) {
        Vec::new()
    } else {
        crate::cli_models::opencode_models()
    }
}

/// Lo mismo con Antigravity CLI.
pub(super) fn detected_antigravity_models() -> Vec<crate::cli_models::CliModel> {
    if cfg!(test) {
        Vec::new()
    } else {
        crate::cli_models::antigravity_models()
    }
}

/// `catalog_with_sources` con los modelos de cada CLI a la vista. Claude Code no entra como agente
/// detectado: sus modelos ya están, y uno más «con el modelo por defecto» sobraría. Codex y
/// Antigravity, con su lista de modelos, entran con uno por modelo en vez del genérico; sin lista,
/// con el genérico. Con OpenCode entran solo sus modelos favoritos (OpenCode lista más de cien),
/// fijados con `-m`; sin ninguno, como `opencode`.
/// Apagar un proveedor apaga también sus modelos; cada modelo se puede apagar por su id.
pub(super) fn catalog_from(
    settings: &Settings,
    codex: &[crate::cli_models::CliModel],
    opencode: &[crate::cli_models::CliModel],
    antigravity: &[crate::cli_models::CliModel],
) -> Vec<(Executor, ExecutorSource)> {
    let mut all: Vec<_> = CLAUDE
        .iter()
        .map(|(id, alias, use_for)| {
            (
                Executor {
                    id: id.to_string(),
                    use_for: use_for.to_string(),
                    command: format!("claude --model {alias} {{prompt}}"),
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
    let favorites: Vec<_> = (opencode.iter())
        .filter(|m| {
            let id = crate::cli_models::opencode_executor_id(m);
            settings.favorite_models.contains(&id)
        })
        .cloned()
        .collect();
    if settings.auto_executors {
        let off = |id: &str| settings.disabled_executors.iter().any(|d| d == id);
        for provider in PROVIDERS {
            let id = slug(provider.name);
            if provider.command == "claude" {
                continue;
            }
            let per_model: Option<(_, fn(&_) -> Executor)> = match provider.command {
                "codex" if !codex.is_empty() => Some((codex, crate::cli_models::codex_executor)),
                "opencode" if !favorites.is_empty() => {
                    Some((&favorites[..], crate::cli_models::opencode_executor))
                }
                "agy" if !antigravity.is_empty() => {
                    Some((antigravity, crate::cli_models::antigravity_executor))
                }
                _ => None,
            };
            if let Some((models, make)) = per_model {
                if !off(&id) {
                    for executor in models.iter().map(make) {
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
pub(super) fn installed(catalog: &[Executor]) -> Vec<Executor> {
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

/// Busca en un hilo, al abrir Orion, lo que la pestaña del orquestador necesita: los modelos de
/// OpenCode (cerca de 2 s) y dónde está cada CLI. Queda en sus cachés, y así el primer clic no
/// frena la ventana.
pub(crate) fn preload(settings: &Settings) {
    let settings = settings.clone();
    std::thread::spawn(move || {
        for executor in catalog(&settings) {
            problem(&executor);
        }
        planners(&[]);
    });
}

/// Los ejecutores del catálogo que no se ofrecen, y por qué ("junie: no encuentro `junie`").
pub(crate) fn unavailable(catalog: &[Executor]) -> Vec<String> {
    catalog
        .iter()
        .filter_map(|e| Some(format!("{}: {}", e.id, problem(e)?)))
        .collect()
}
