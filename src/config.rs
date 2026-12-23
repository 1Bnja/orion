//! Configuración del usuario: leer y guardar `orion/config.toml`, en la carpeta de configuración del
//! sistema (en Windows, %APPDATA%).

use crate::assistant::AssistantSettings;
use crate::backdrop::{BACKDROPS, find_backdrop};
use crate::colors::{Overrides, THEMES, Theme, find_theme, parse_hex, to_hex};
use crate::i18n::{Lang, t, tf};
use crate::pty::{SHELLS, find_shell};
use eframe::egui::Color32;
use std::path::PathBuf;
use std::time::SystemTime;

/// La tabla [colors] de config.toml: los overrides válidos, o un ejemplo comentado si no hay.
fn colors_text(settings: &Settings) -> String {
    let mut lines = String::new();
    for (key, value) in settings.colors.fields() {
        if let Some(v) = value
            && parse_hex(v).is_some()
        {
            let v = toml::Value::String(v.clone());
            lines += &format!("{key} = {v}\n");
        }
    }
    if lines.is_empty() {
        return r##"
# Colores de la interfaz, en hex #RRGGBB. Lo que no cambies usa el tema y se
# mantiene al cambiar de tema.
# [colors]
# fg = "#EDEDED"
# bg = "#000000"
# ansi4 = "#52A8FF"
"##
        .into();
    }
    format!(
        r#"
# Colores de la interfaz, en hex #RRGGBB. Lo que no esté usa el tema y se mantiene
# al cambiar de tema.
[colors]
{lines}"#
    )
}

/// Texto de config.toml. Se regenera completo al guardar desde el menú.
/// ponytail: los comentarios que agregues a mano se pierden al guardar; toml_edit los conservaría.
pub(crate) fn config_text(settings: &Settings) -> String {
    // toml::Value escribe el texto con las comillas y escapes correctos (ej. rutas con '\').
    let family = toml::Value::String(settings.font.family.clone());
    let theme = toml::Value::String(settings.theme.clone());
    let themes: Vec<&str> = THEMES.iter().map(|t| t.name).collect();
    let themes = themes.join(", ");
    let colors = colors_text(settings);
    let shell = toml::Value::String(settings.shell.clone());
    let shells: Vec<&str> = SHELLS.iter().map(|s| s.name).collect();
    let shells = shells.join(", ");
    let backdrop = toml::Value::String(settings.backdrop.clone());
    let backdrops: Vec<&str> = BACKDROPS.iter().map(|b| b.0).collect();
    let backdrops = backdrops.join(", ");
    let check_updates = settings.check_updates;
    let status_dots = settings.status_dots;
    let language = match &settings.language {
        Some(code) => format!("language = {}", toml::Value::String(code.clone())),
        None => "# language = \"en\"".into(),
    };
    let languages = Lang::ALL.map(Lang::code).join(", ");
    let ui_scale = settings.ui_scale;
    let auto_executors = settings.auto_executors;
    let disabled_executors = toml::Value::Array(
        settings
            .disabled_executors
            .iter()
            .cloned()
            .map(toml::Value::String)
            .collect(),
    );
    let favorite_models = toml::Value::Array(
        (settings.favorite_models.iter().cloned())
            .map(toml::Value::String)
            .collect(),
    );
    let simple_executor = toml::Value::String(settings.simple_executor.clone());
    let complex_executor = toml::Value::String(settings.complex_executor.clone());
    let renderer = toml::Value::String(settings.renderer.clone());
    let renderers: Vec<&str> = (crate::renderer::GPUS.iter())
        .filter(|g| g.1.available())
        .map(|g| g.0)
        .collect();
    let renderers = renderers.join(", ");
    let grid = toml::Value::String(settings.grid.clone());
    let grids: Vec<&str> = crate::renderer::GRIDS.iter().map(|g| g.0).collect();
    let grids = grids.join(", ");
    let mut themes_extra = String::new();
    for t in &settings.custom_themes {
        themes_extra += &t.to_toml();
    }
    if themes_extra.is_empty() {
        themes_extra = "\n# Temas propios (Apariencia → Guardar como tema).\n# [[custom_theme]]\n# name = \"Mio\"\n# fg = \"#DCE3EE\"\n# bg = \"#121821\"\n# selection = \"#263A5C\"\n".into();
    }
    let assistant = assistant_text(&settings.assistant);
    let mut agents = String::new();
    for agent in &settings.agents {
        let name = toml::Value::String(agent.name.clone());
        let command = toml::Value::String(agent.command.clone());
        let worktree = agent.worktree;
        agents +=
            &format!("\n[[agent]]\nname = {name}\ncommand = {command}\nworktree = {worktree}\n");
        for (key, value) in [
            ("id", &agent.id),
            ("use_for", &agent.use_for),
            ("executor", &agent.executor),
        ] {
            if let Some(value) = value {
                agents += &format!("{key} = {}\n", toml::Value::String(value.clone()));
            }
        }
    }
    if agents.is_empty() {
        agents =
            "\n# [[agent]]\n# name = \"Mi agente\"\n# command = \"mi-agente\"\n# worktree = true\n# id = \"mi-agente\"\n# use_for = \"programar y escribir tests\"\n# executor = \"mi-agente --prompt {prompt}\"\n"
                .into();
    }
    let mut executors = String::new();
    for e in &settings.executors {
        let id = toml::Value::String(e.id.clone());
        let use_for = toml::Value::String(e.use_for.clone());
        let command = toml::Value::String(e.command.clone());
        executors +=
            &format!("\n[[executor]]\nid = {id}\nuse_for = {use_for}\ncommand = {command}\n");
    }
    let mut prices = String::new();
    for p in &settings.prices {
        let model = toml::Value::String(p.model.clone());
        prices += &format!(
            "\n[[price]]\nmodel = {model}\ninput = {}\noutput = {}\n",
            p.input, p.output
        );
        for (key, value) in [
            ("cache_read", p.cache_read),
            ("cache_write", p.cache_write),
            ("cache_write_1h", p.cache_write_1h),
        ] {
            if let Some(value) = value {
                prices += &format!("{key} = {value}\n");
            }
        }
    }
    if prices.is_empty() {
        prices = "# [[price]]\n# model = \"gpt-5-codex\"\n# input = 1.0\n# output = 8.0\n# cache_read = 0.1\n"
            .into();
    }
    let mut limits = String::from(
        "\n# Topes diarios (Configuración → Consumo). tool: total, claude o codex.\n\
         # Configura tokens, usd o ambos por herramienta. Cada valor debe ser mayor que cero.\n",
    );
    if settings.daily_limits.is_empty() {
        limits += "# [[daily_limit]]\n# tool = \"total\"\n# tokens = 1000000\n# usd = 5.0\n";
    }
    for limit in &settings.daily_limits {
        limits += &format!("\n[[daily_limit]]\ntool = \"{}\"\n", limit.tool.key());
        if let Some(tokens) = limit.tokens {
            limits += &format!("tokens = {tokens}\n");
        }
        if let Some(usd) = limit.usd {
            limits += &format!("usd = {usd:?}\n");
        }
    }
    // El modificador de los atajos de Orion: Cmd en Mac, Ctrl en Windows.
    let key = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    let text = format!(
        r#"# Configuración de Orion. Se puede editar aquí o desde el menú ({key}+, o clic derecho).
# Si editas a mano, los cambios se aplican apenas guardas el archivo.

# Idioma de la interfaz. Hay: {languages}. Sin esta línea, el del sistema.
{language}
# Colores. Hay: {themes}.
theme = {theme}
# Material detrás de la terminal (Windows 11 y macOS). Hay: {backdrops}.
# Mica es un tinte suave y casi sólido; acrílico desenfoca lo que hay detrás de la ventana.
backdrop = {backdrop}
# Tamaño de toda la interfaz (letra incluida), sobre la escala de pantalla del sistema:
# 1.0 = la del sistema, 1.5 = 50 % más grande. También con {key}+= y {key}+- ({key}+0 vuelve a 1).
ui_scale = {ui_scale:.2}
# Al abrir, buscar si hay una versión nueva de Orion (se instala solo si tú lo pides).
check_updates = {check_updates}
# En la barra lateral, el estado de cada agente como un punto de color en vez del texto
# (Trabajando, Te espera, Terminó…): ocupa menos, para quien ya sabe qué dice cada color.
status_dots = {status_dots}
# Ofrecer automáticamente los CLIs conocidos como ejecutores cuando estén instalados.
# false conserva los modelos de Claude y los perfiles/ejecutores definidos aquí.
auto_executors = {auto_executors}
# Ids de los CLIs detectados que no quieres en el orquestador (Configuración → Agentes).
# No afecta a tus [[agent]] ni [[executor]].
disabled_executors = {disabled_executors}
# Los modelos de OpenCode que recibe el orquestador (Configuración → Agentes), por id.
# Vacío = OpenCode entra una sola vez, con el modelo que tenga elegido.
favorite_models = {favorite_models}
# Ejecutor que el orquestador preselecciona según la dificultad de cada subtarea
# (Configuración → Agentes). Vacío = lo elige el planificador.
simple_executor = {simple_executor}
complex_executor = {complex_executor}
# Motor gráfico (se aplica al reiniciar). Hay: {renderers}.
# Automático usa el nativo del sistema y, si no arranca, prueba los demás.
renderer = {renderer}
# Con qué se dibuja la grilla de la terminal (se aplica al instante). Hay: {grids}.
# Automático la dibuja en la GPU si el motor es wgpu y hay una tarjeta de verdad; si no, con egui.
grid = {grid}
# Shell de las pestañas nuevas ({key}+Shift+T). Hay: {shells}.
# Para abrir una pestaña con otro proyecto o shell: clic en "+ Nueva pestaña",
# o la paleta ({key}+Shift+P).
shell = {shell}
{colors}
[font]
# Nombre de una fuente instalada (como aparece en Windows), o la ruta a un archivo .ttf/.otf.
# Ejemplos: "Cascadia Mono", "Monocraft", 'C:\fuentes\MiFuente.ttf'
family = {family}
# Las fuentes pixeladas se ven nítidas en múltiplos de su grilla (Monocraft: 18, 27…).
size = {:.1}
# Alto de cada línea respecto de la letra: 1.0 = pegadas, 1.2 = con aire, 1.5 = muy espaciadas.
line_height = {:.2}
{assistant}
# Agentes: cada [[agent]] aparece en la paleta ({key}+Shift+P) y en el menú de
# "+ Nueva pestaña". Abre una pestaña en la carpeta actual y escribe `command`.
# Con worktree = true, antes crea un git worktree en .orion/worktrees/ dentro del repo,
# en una rama nueva (orion/nombre-1, -2…): así varios agentes trabajan en paralelo sin pisarse.
# Para que lleve tu .env y similares, lístalos en un archivo .worktreeinclude en la raíz del repo
# (una ruta relativa por línea, archivos o carpetas).
# Para preparar cada worktree recién creado (instalar dependencias, copiar un .env con lógica…),
# escribe ese comando en .orion/setup; corre una sola vez, justo después de crear el worktree.
# Para usar el mismo perfil en el orquestador, agrega use_for y executor (plantilla interactiva
# con {{prompt}}). id es opcional: por defecto se deriva del nombre ("Mi agente" → "mi-agente").
# Un perfil sin ambos campos sigue siendo solo un acceso en la paleta.

# Ejecutores: el orquestador (palette → "Orquestar tarea con agentes") reparte las subtareas entre ellos.
# Claude Opus planifica y elige, para cada subtarea, el ejecutor más barato que sirva según `use_for`.
# Opus, Sonnet y Haiku vienen siempre incluidos, en su última versión (para fijar una anterior,
# agrega un [[executor]] con `claude --model <modelo> {{prompt}}`). Con auto_executors = true también se
# incluyen los providers con prompt interactivo verificado (Codex, OpenCode, Gemini CLI, etc.).
# Precedencia por id: Claude < providers < [[agent]] < [[executor]]; el último reemplaza al anterior.
# Solo se ofrecen los ejecutores cuyo programa (la primera palabra de `command`) está instalado.
# {{prompt}} se reemplaza por el prompt de la subtarea, en una línea y entre comillas;
# si falta, el prompt se agrega al final. Los ! y % se quitan del prompt.
# El comando debe abrir el agente en modo INTERACTIVO con el prompt inicial, y el agente debe
# terminar haciendo commit en su rama; si no, las subtareas que dependen de él se bloquean.
# Ejemplo (OpenCode):
# [[executor]]
# id = "deepseek-pro"
# use_for = "programar algo normal, barato"
# command = "opencode -m deepseek/deepseek-v4-pro --prompt {{prompt}}"

# Precios para estimar el consumo, en USD por millón de tokens. Los modelos de Claude ya vienen;
# un [[price]] con el nombre de un modelo (con o sin la fecha) reemplaza al de fábrica.
# cache_read y cache_write, si faltan, valen lo que input; cache_write_1h, lo que cache_write.
"#,
        settings.font.size, settings.font.line_height
    );
    // Los precios van primero: su explicación cierra el texto de arriba.
    text + &prices + &limits + &themes_extra + &agents + &executors
}

/// La tabla [assistant] de config.toml.
fn assistant_text(a: &AssistantSettings) -> String {
    let base_url = toml::Value::String(a.base_url.clone());
    let model = toml::Value::String(a.model.clone());
    let api_key_env = toml::Value::String(a.api_key_env.clone());
    format!(
        r#"
# Asistente (Configuración → Asistente): cuando un comando falla, Cmd+I (Ctrl+Shift+I en
# Windows y Linux) le pregunta a un modelo de lenguaje por qué y cómo arreglarlo; → escribe el
# arreglo en la línea (sin ejecutarlo). Opcional y apagado por defecto.
# auto_suggest = true pregunta solo en cada error, sin esperar al atajo.
# provider: "ollama" (local) u "openai" (cualquier API compatible: DeepSeek, OpenAI, LM Studio…).
# base_url vacío con Ollama = http://localhost:11434. La clave no va aquí: api_key_env es el
# nombre de la variable de entorno que la tiene (ej. "DEEPSEEK_API_KEY").
# Con un proveedor remoto, el comando y el final de su salida salen de tu equipo.
[assistant]
enabled = {}
provider = "{}"
base_url = {base_url}
model = {model}
api_key_env = {api_key_env}
auto_suggest = {}
max_output_lines = {}
"#,
        a.enabled,
        a.provider.key(),
        a.auto_suggest,
        a.max_output_lines
    )
}

/// Guarda la configuración en config.toml (creando la carpeta si hace falta).
pub(crate) fn save_settings(settings: &Settings) -> std::io::Result<()> {
    let path = config_path().ok_or(std::io::ErrorKind::NotFound)?;
    write_atomic(&path, config_text(settings))
}

/// Escribe `path` entero o no lo toca: primero en un temporal al lado y después lo renombra.
/// `fs::write` vacía el archivo antes de escribir; si Orion se cierra justo ahí, queda cortado y
/// la próxima vez no se puede leer. Crea la carpeta si falta.
pub(crate) fn write_atomic(
    path: &std::path::Path,
    contents: impl AsRef<[u8]>,
) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    // Con el pid: dos Orion abiertos no se pisan el temporal a medio escribir.
    name.push(format!(".{}.tmp", std::process::id()));
    let tmp = path.with_file_name(name);
    std::fs::write(&tmp, contents)?;
    // En Windows, `rename` reemplaza el destino si existe (MoveFileEx con REPLACE_EXISTING).
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Guarda una copia de `path` como `<nombre>.bak` antes de que se pise algo que no se pudo leer.
/// Devuelve la ruta de la copia si la hizo.
pub(crate) fn back_up(path: &std::path::Path) -> Option<PathBuf> {
    let mut name = path.file_name()?.to_os_string();
    name.push(".bak");
    let bak = path.with_file_name(name);
    std::fs::copy(path, &bak).ok().map(|_| bak)
}

#[derive(serde::Deserialize, Clone, PartialEq)]
#[serde(default)] // lo que falte en el archivo toma el valor por defecto
pub(crate) struct Settings {
    /// Código de `i18n::Lang`; None = el idioma del sistema.
    pub(crate) language: Option<String>,
    /// Nombre de uno de los temas de `colors::THEMES`.
    pub(crate) theme: String,
    /// Nombre de una de las shells de `pty::SHELLS`.
    pub(crate) shell: String,
    /// Nombre de uno de los fondos de `backdrop::BACKDROPS`.
    pub(crate) backdrop: String,
    /// Al abrir, revisar si hay una versión nueva en GitHub.
    pub(crate) check_updates: bool,
    /// El estado de los agentes en la barra lateral: un punto de color en vez del texto.
    pub(crate) status_dots: bool,
    /// Escala de la interfaz sobre la del sistema (el zoom de egui).
    pub(crate) ui_scale: f32,
    /// Incluir los providers con plantilla interactiva en el catálogo del orquestador.
    pub(crate) auto_executors: bool,
    /// Ids de providers detectados que el usuario sacó del orquestador.
    pub(crate) disabled_executors: Vec<String>,
    /// Ids de los modelos de OpenCode marcados como favoritos: los únicos que van al orquestador.
    pub(crate) favorite_models: Vec<String>,
    /// Id del ejecutor preferido para las subtareas simples; vacío = el que elija el planificador.
    pub(crate) simple_executor: String,
    /// Lo mismo para las complejas.
    pub(crate) complex_executor: String,
    /// Graphics backend, applied on restart.
    pub(crate) renderer: String,
    /// Con qué se dibuja la grilla de la terminal (`renderer::GRIDS`). Se aplica en vivo.
    pub(crate) grid: String,
    /// Cambios de color de la interfaz ([colors]); lo que falte usa el tema.
    pub(crate) colors: ColorSettings,
    pub(crate) font: FontSettings,
    /// Temas propios ([[custom_theme]] en el archivo).
    #[serde(rename = "custom_theme", default)]
    pub(crate) custom_themes: Vec<SavedTheme>,
    /// Perfiles de agente ([[agent]] en el archivo).
    #[serde(rename = "agent")]
    pub(crate) agents: Vec<Agent>,
    /// Ejecutores extra del orquestador ([[executor]] en el archivo).
    #[serde(rename = "executor")]
    pub(crate) executors: Vec<Executor>,
    /// Precios por modelo ([[price]] en el archivo), sobre los de fábrica de `usage`.
    #[serde(rename = "price")]
    pub(crate) prices: Vec<Price>,
    #[serde(rename = "daily_limit")]
    pub(crate) daily_limits: Vec<DailyLimit>,
    /// El asistente de la terminal ([assistant] en el archivo).
    pub(crate) assistant: AssistantSettings,
}

#[derive(serde::Deserialize, Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LimitTool {
    #[default]
    Total,
    Claude,
    Codex,
}

impl LimitTool {
    pub(crate) const ALL: [Self; 3] = [Self::Total, Self::Claude, Self::Codex];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Total => t("Total"),
            _ => self.product(),
        }
    }

    /// El nombre sin traducir: el del programa, como lo anota `usage`.
    pub(crate) const fn product(self) -> &'static str {
        match self {
            Self::Total => "Total",
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Total => "total",
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

/// Un tope en tokens, dólares o ambos para la misma herramienta.
#[derive(serde::Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct DailyLimit {
    #[serde(default)]
    pub(crate) tool: LimitTool,
    pub(crate) tokens: Option<u64>,
    pub(crate) usd: Option<f64>,
}

/// USD por millón de tokens de un modelo. Las claves de caché son opcionales.
#[derive(serde::Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Price {
    pub(crate) model: String,
    pub(crate) input: f64,
    pub(crate) output: f64,
    pub(crate) cache_read: Option<f64>,
    pub(crate) cache_write: Option<f64>,
    pub(crate) cache_write_1h: Option<f64>,
}

/// Un tema guardado por el usuario: colores completos, no solo overrides.
#[derive(serde::Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct SavedTheme {
    pub(crate) name: String,
    pub(crate) fg: String,
    pub(crate) bg: String,
    pub(crate) selection: String,
    #[serde(default)]
    pub(crate) mono: bool,
    pub(crate) cursor: Option<String>,
    pub(crate) sidebar: Option<String>,
    pub(crate) accent: Option<String>,
    pub(crate) line: Option<String>,
    pub(crate) hover: Option<String>,
    pub(crate) ansi0: String,
    pub(crate) ansi1: String,
    pub(crate) ansi2: String,
    pub(crate) ansi3: String,
    pub(crate) ansi4: String,
    pub(crate) ansi5: String,
    pub(crate) ansi6: String,
    pub(crate) ansi7: String,
    pub(crate) ansi8: String,
    pub(crate) ansi9: String,
    pub(crate) ansi10: String,
    pub(crate) ansi11: String,
    pub(crate) ansi12: String,
    pub(crate) ansi13: String,
    pub(crate) ansi14: String,
    pub(crate) ansi15: String,
}

impl SavedTheme {
    /// Snapshot of the resolved theme under a new name.
    pub(crate) fn from_resolved(name: String, theme: &Theme) -> Self {
        let ansi = |i: usize| to_hex(theme.ansi[i]);
        Self {
            name,
            fg: to_hex(theme.fg),
            bg: to_hex(theme.bg),
            selection: to_hex(theme.selection),
            mono: theme.mono,
            cursor: Some(to_hex(theme.cursor())),
            sidebar: Some(to_hex(theme.sidebar())),
            accent: Some(to_hex(theme.accent())),
            line: Some(to_hex(theme.line())),
            hover: Some(to_hex(theme.hover())),
            ansi0: ansi(0),
            ansi1: ansi(1),
            ansi2: ansi(2),
            ansi3: ansi(3),
            ansi4: ansi(4),
            ansi5: ansi(5),
            ansi6: ansi(6),
            ansi7: ansi(7),
            ansi8: ansi(8),
            ansi9: ansi(9),
            ansi10: ansi(10),
            ansi11: ansi(11),
            ansi12: ansi(12),
            ansi13: ansi(13),
            ansi14: ansi(14),
            ansi15: ansi(15),
        }
    }

    fn ansi_hex(&self) -> [&str; 16] {
        [
            &self.ansi0,
            &self.ansi1,
            &self.ansi2,
            &self.ansi3,
            &self.ansi4,
            &self.ansi5,
            &self.ansi6,
            &self.ansi7,
            &self.ansi8,
            &self.ansi9,
            &self.ansi10,
            &self.ansi11,
            &self.ansi12,
            &self.ansi13,
            &self.ansi14,
            &self.ansi15,
        ]
    }

    /// Parses into a runtime Theme. `name` should already be `'static` (leak once when applying).
    pub(crate) fn as_theme(&self, name: &'static str) -> Option<Theme> {
        let mut ansi = [Color32::BLACK; 16];
        for (slot, hex) in ansi.iter_mut().zip(self.ansi_hex()) {
            *slot = parse_hex(hex)?;
        }
        Some(Theme {
            name,
            fg: parse_hex(&self.fg)?,
            bg: parse_hex(&self.bg)?,
            selection: parse_hex(&self.selection)?,
            ansi,
            mono: self.mono,
            cursor: self.cursor.as_deref().and_then(parse_hex),
            derived: crate::colors::Derived {
                sidebar: self.sidebar.as_deref().and_then(parse_hex),
                accent: self.accent.as_deref().and_then(parse_hex),
                line: self.line.as_deref().and_then(parse_hex),
                hover: self.hover.as_deref().and_then(parse_hex),
            },
        })
    }

    fn to_toml(&self) -> String {
        let name = toml::Value::String(self.name.clone());
        let opt = |key: &str, value: &Option<String>| {
            value
                .as_ref()
                .filter(|v| parse_hex(v).is_some())
                .map(|v| format!("{key} = {}\n", toml::Value::String(v.clone())))
                .unwrap_or_default()
        };
        let mut body = format!(
            "\n[[custom_theme]]\nname = {name}\nfg = {}\nbg = {}\nselection = {}\nmono = {}\n",
            toml::Value::String(self.fg.clone()),
            toml::Value::String(self.bg.clone()),
            toml::Value::String(self.selection.clone()),
            self.mono,
        );
        body += &opt("cursor", &self.cursor);
        body += &opt("sidebar", &self.sidebar);
        body += &opt("accent", &self.accent);
        body += &opt("line", &self.line);
        body += &opt("hover", &self.hover);
        for (i, hex) in self.ansi_hex().into_iter().enumerate() {
            body += &format!("ansi{i} = {}\n", toml::Value::String(hex.to_string()));
        }
        body
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(t("theme.name vacío").into());
        }
        for (key, value) in [
            ("fg", self.fg.as_str()),
            ("bg", self.bg.as_str()),
            ("selection", self.selection.as_str()),
        ] {
            if parse_hex(value).is_none() {
                return Err(tf(
                    "theme.{clave}: '{valor}' no es #RRGGBB",
                    &[("clave", key), ("valor", value)],
                ));
            }
        }
        for (i, hex) in self.ansi_hex().into_iter().enumerate() {
            if parse_hex(hex).is_none() {
                return Err(tf(
                    "theme.{clave}: '{valor}' no es #RRGGBB",
                    &[("clave", &format!("ansi{i}")), ("valor", hex)],
                ));
            }
        }
        Ok(())
    }
}

/// Algo que ejecuta subtareas del orquestador, además de los modelos de Claude.
#[derive(serde::Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Executor {
    /// Cómo lo nombra el plan y lo muestra la ventana.
    pub(crate) id: String,
    /// Para qué tareas conviene (le llega al planificador).
    pub(crate) use_for: String,
    /// Lo que se escribe en la shell; `{prompt}` es donde va el prompt.
    pub(crate) command: String,
}

#[derive(serde::Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Agent {
    pub(crate) name: String,
    /// Id del ejecutor; si falta se deriva del nombre.
    pub(crate) id: Option<String>,
    /// Con `executor`, habilita este perfil para el orquestador.
    pub(crate) use_for: Option<String>,
    /// Plantilla interactiva con `{prompt}`, independiente del comando de la paleta.
    pub(crate) executor: Option<String>,
    /// Lo que se escribe en la shell para lanzarlo.
    pub(crate) command: String,
    /// Antes de lanzarlo, crear un git worktree en una rama nueva.
    #[serde(default)]
    pub(crate) worktree: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: None,
            theme: THEMES[0].name.into(),
            shell: SHELLS[0].name.into(),
            backdrop: BACKDROPS[0].0.into(),
            check_updates: true,
            status_dots: false,
            ui_scale: 1.0,
            auto_executors: true,
            disabled_executors: Vec::new(),
            favorite_models: Vec::new(),
            simple_executor: "claude-haiku".into(),
            complex_executor: "claude-opus".into(),
            renderer: crate::renderer::GPUS[0].0.into(),
            grid: crate::renderer::GRIDS[0].0.into(),
            colors: ColorSettings::default(),
            font: FontSettings::default(),
            custom_themes: Vec::new(),
            agents: Vec::new(),
            executors: Vec::new(),
            prices: Vec::new(),
            daily_limits: Vec::new(),
            assistant: AssistantSettings::default(),
        }
    }
}

/// Overrides de color de la interfaz, en hex "#RRGGBB". None = el color del tema.
#[derive(serde::Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub(crate) struct ColorSettings {
    pub(crate) fg: Option<String>,
    pub(crate) bg: Option<String>,
    pub(crate) selection: Option<String>,
    pub(crate) sidebar: Option<String>,
    pub(crate) accent: Option<String>,
    pub(crate) line: Option<String>,
    pub(crate) hover: Option<String>,
    pub(crate) ansi0: Option<String>,
    pub(crate) ansi1: Option<String>,
    pub(crate) ansi2: Option<String>,
    pub(crate) ansi3: Option<String>,
    pub(crate) ansi4: Option<String>,
    pub(crate) ansi5: Option<String>,
    pub(crate) ansi6: Option<String>,
    pub(crate) ansi7: Option<String>,
    pub(crate) ansi8: Option<String>,
    pub(crate) ansi9: Option<String>,
    pub(crate) ansi10: Option<String>,
    pub(crate) ansi11: Option<String>,
    pub(crate) ansi12: Option<String>,
    pub(crate) ansi13: Option<String>,
    pub(crate) ansi14: Option<String>,
    pub(crate) ansi15: Option<String>,
}

impl ColorSettings {
    /// Las claves de [colors] con su valor, en el orden en que se muestran y guardan.
    pub(crate) fn fields(&self) -> [(&'static str, &Option<String>); 23] {
        [
            ("fg", &self.fg),
            ("bg", &self.bg),
            ("selection", &self.selection),
            ("sidebar", &self.sidebar),
            ("accent", &self.accent),
            ("line", &self.line),
            ("hover", &self.hover),
            ("ansi0", &self.ansi0),
            ("ansi1", &self.ansi1),
            ("ansi2", &self.ansi2),
            ("ansi3", &self.ansi3),
            ("ansi4", &self.ansi4),
            ("ansi5", &self.ansi5),
            ("ansi6", &self.ansi6),
            ("ansi7", &self.ansi7),
            ("ansi8", &self.ansi8),
            ("ansi9", &self.ansi9),
            ("ansi10", &self.ansi10),
            ("ansi11", &self.ansi11),
            ("ansi12", &self.ansi12),
            ("ansi13", &self.ansi13),
            ("ansi14", &self.ansi14),
            ("ansi15", &self.ansi15),
        ]
    }

    /// Lo mismo que `fields`, pero para editarlos en el menú.
    pub(crate) fn fields_mut(&mut self) -> [(&'static str, &mut Option<String>); 23] {
        [
            ("fg", &mut self.fg),
            ("bg", &mut self.bg),
            ("selection", &mut self.selection),
            ("sidebar", &mut self.sidebar),
            ("accent", &mut self.accent),
            ("line", &mut self.line),
            ("hover", &mut self.hover),
            ("ansi0", &mut self.ansi0),
            ("ansi1", &mut self.ansi1),
            ("ansi2", &mut self.ansi2),
            ("ansi3", &mut self.ansi3),
            ("ansi4", &mut self.ansi4),
            ("ansi5", &mut self.ansi5),
            ("ansi6", &mut self.ansi6),
            ("ansi7", &mut self.ansi7),
            ("ansi8", &mut self.ansi8),
            ("ansi9", &mut self.ansi9),
            ("ansi10", &mut self.ansi10),
            ("ansi11", &mut self.ansi11),
            ("ansi12", &mut self.ansi12),
            ("ansi13", &mut self.ansi13),
            ("ansi14", &mut self.ansi14),
            ("ansi15", &mut self.ansi15),
        ]
    }

    /// Vuelve todos los colores al tema.
    pub(crate) fn clear(&mut self) {
        for (_, value) in self.fields_mut() {
            *value = None;
        }
    }

    /// Los overrides ya convertidos a Color32. Un hex inválido se ignora (usa el tema).
    pub(crate) fn overrides(&self) -> Overrides {
        let mut overrides = Overrides::default();
        for (key, value) in self.fields() {
            let color = value.as_deref().and_then(parse_hex);
            match key {
                "fg" => overrides.fg = color,
                "bg" => overrides.bg = color,
                "selection" => overrides.selection = color,
                "sidebar" => overrides.sidebar = color,
                "accent" => overrides.accent = color,
                "line" => overrides.line = color,
                "hover" => overrides.hover = color,
                _ => {
                    if let Some(i) = key
                        .strip_prefix("ansi")
                        .and_then(|n| n.parse::<usize>().ok())
                    {
                        overrides.ansi[i] = color;
                    }
                }
            }
        }
        overrides
    }

    /// Revisa que cada valor sea "#RRGGBB"; el error nombra la clave.
    pub(crate) fn validate(&self) -> Result<(), String> {
        for (key, value) in self.fields() {
            if let Some(v) = value
                && parse_hex(v).is_none()
            {
                return Err(tf(
                    "colors.{clave}: '{valor}' no es un color #RRGGBB",
                    &[("clave", key), ("valor", v)],
                ));
            }
        }
        Ok(())
    }
}

#[derive(serde::Deserialize, Clone, PartialEq)]
#[serde(default)]
pub(crate) struct FontSettings {
    pub(crate) family: String,
    pub(crate) size: f32,
    /// Interlineado: alto de la fila = alto de la letra × esto (la letra va centrada).
    pub(crate) line_height: f32,
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            family: crate::fonts::default_family().into(),
            size: 14.0,
            line_height: 1.2,
        }
    }
}

/// Windows: %APPDATA%\orion\config.toml. macOS: ~/Library/Application Support/orion/config.toml.
/// Linux: $XDG_CONFIG_HOME/orion/config.toml, o ~/.config/orion/config.toml sin esa variable.
pub(crate) fn config_path() -> Option<PathBuf> {
    #[cfg(windows)]
    let appdata = PathBuf::from(std::env::var_os("APPDATA")?);
    #[cfg(target_os = "macos")]
    let appdata = PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support");
    #[cfg(not(any(windows, target_os = "macos")))]
    let appdata = match std::env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    Some(appdata.join("orion").join("config.toml"))
}

/// Tamaño mínimo de la ventana.
pub(crate) const MIN_WINDOW: [f32; 2] = [720.0, 480.0];

/// Lo que se guarda en window.json, al lado de config.toml.
// ponytail: la posición no se guarda: con varios monitores la ventana puede quedar fuera de pantalla.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, Debug)]
pub(crate) struct WindowState {
    /// Tamaño sin maximizar, en píxeles lógicos (sin el zoom de egui).
    pub(crate) size: [f32; 2],
    pub(crate) maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            size: [1280.0, 800.0],
            maximized: false,
        }
    }
}

impl WindowState {
    /// El estado según la ventana de ahora. Maximizada, se conserva el último tamaño sin maximizar.
    pub(crate) fn resized(self, size: [f32; 2], maximized: bool) -> Self {
        let size = if maximized { self.size } else { size };
        Self { size, maximized }.at_least_min()
    }

    fn at_least_min(mut self) -> Self {
        self.size = [0, 1].map(|i| self.size[i].max(MIN_WINDOW[i]));
        self
    }
}

fn parse_window(text: &str) -> Option<WindowState> {
    serde_json::from_str(text)
        .ok()
        .map(WindowState::at_least_min)
}

/// Un archivo de estado al lado de config.toml. En los tests no hay ninguno: no leen ni pisan los
/// del usuario.
pub(crate) fn data_file(name: &str) -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    config_path().map(|p| p.with_file_name(name))
}

fn window_path() -> Option<PathBuf> {
    data_file("window.json")
}

/// El tamaño de la última vez; si no hay window.json o no se entiende, el de siempre.
pub(crate) fn load_window() -> WindowState {
    let text = window_path().and_then(|p| std::fs::read_to_string(p).ok());
    text.and_then(|t| parse_window(&t)).unwrap_or_default()
}

/// Si no se puede escribir, Orion abre la próxima vez con el tamaño anterior.
pub(crate) fn save_window(state: WindowState) {
    if let (Some(path), Ok(text)) = (window_path(), serde_json::to_string_pretty(&state)) {
        let _ = write_atomic(&path, text);
    }
}

/// Cuándo se modificó config.toml por última vez (para notar que lo guardaste).
pub(crate) fn config_modified() -> Option<SystemTime> {
    std::fs::metadata(config_path()?).ok()?.modified().ok()
}

/// Mínimo y máximo de `ui_scale`.
pub(crate) const UI_SCALE: (f32, f32) = (0.5, 3.0);

/// Los ids con versión de los modelos de Claude que traía Orion hasta la 1.4, y el de su familia,
/// que es el de ahora. `None` si `id` no es uno de esos.
pub(crate) fn unversioned_claude(id: &str) -> Option<&'static str> {
    match id {
        "claude-opus-5-5" => Some("claude-opus"),
        "claude-sonnet-5-5" => Some("claude-sonnet"),
        "claude-haiku-5-5" => Some("claude-haiku"),
        "claude-fable-5-2" => Some("claude-fable"),
        _ => None,
    }
}

impl Settings {
    /// Pasa el id de un ejecutor de Claude con versión al de su familia. Si definiste uno propio con
    /// ese id, queda: es la forma de fijar una versión.
    pub(crate) fn update_executor_id(&self, id: &mut String) {
        let own = (self.executors.iter().any(|e| e.id == *id))
            || (self.agents.iter())
                .filter(|a| a.use_for.is_some() && a.executor.is_some())
                .any(|a| match &a.id {
                    Some(own) => own == id,
                    None => crate::agents::slug(&a.name) == *id,
                });
        if let Some(new) = unversioned_claude(id).filter(|_| !own) {
            *id = new.into();
        }
    }
}

/// Interpreta el texto de config.toml. El error dice la línea y qué está mal, en una sola línea.
/// Los valores absurdos (tamaño 0, interlineado 50) se llevan al rango que funciona.
pub(crate) fn parse_settings(text: &str) -> Result<Settings, String> {
    let mut settings: Settings = toml::from_str(text).map_err(|e| {
        let line = e
            .span()
            .map_or(0, |s| text[..s.start].matches('\n').count() + 1);
        tf(
            "línea {line}: {error}",
            &[("line", &line.to_string()), ("error", e.message().trim())],
        )
    })?;
    settings.font.size = settings.font.size.clamp(6.0, 72.0);
    settings.font.line_height = settings.font.line_height.clamp(1.0, 3.0);
    settings.ui_scale = settings.ui_scale.clamp(UI_SCALE.0, UI_SCALE.1);
    settings.assistant.max_output_lines = settings.assistant.max_output_lines.clamp(5, 400);
    let mut simple = std::mem::take(&mut settings.simple_executor);
    let mut complex = std::mem::take(&mut settings.complex_executor);
    settings.update_executor_id(&mut simple);
    settings.update_executor_id(&mut complex);
    (settings.simple_executor, settings.complex_executor) = (simple, complex);
    settings.colors.validate()?;
    if let Some(code) = &settings.language {
        let lang = Lang::from_code(code)
            .ok_or_else(|| tf("no conozco el idioma \"{valor}\"", &[("valor", code)]))?;
        settings.language = Some(lang.code().into());
    }
    let mut tools = std::collections::HashSet::new();
    for limit in &settings.daily_limits {
        let tool = limit.tool.key();
        if !tools.insert(limit.tool) {
            return Err(tf(
                "daily_limit: hay más de un tope para {tool}",
                &[("tool", tool)],
            ));
        }
        if limit.tokens.is_none() && limit.usd.is_none() {
            return Err(tf(
                "daily_limit ({tool}): indica tokens o usd",
                &[("tool", tool)],
            ));
        }
        if limit.tokens == Some(0) {
            return Err(tf(
                "daily_limit ({tool}): tokens debe ser mayor que cero",
                &[("tool", tool)],
            ));
        }
        if limit.usd.is_some_and(|usd| !usd.is_finite() || usd <= 0.0) {
            return Err(tf(
                "daily_limit ({tool}): usd debe ser finito y mayor que cero",
                &[("tool", tool)],
            ));
        }
    }
    for custom in &settings.custom_themes {
        custom.validate()?;
    }
    // El nombre queda escrito como en la lista ("dracula" → "Dracula").
    if let Some(i) = find_theme(&settings.theme) {
        settings.theme = THEMES[i].name.into();
    } else if let Some(custom) = settings
        .custom_themes
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(settings.theme.trim()))
    {
        settings.theme = custom.name.clone();
    } else {
        return Err(tf(
            "no hay un tema \"{valor}\"",
            &[("valor", &settings.theme)],
        ));
    }
    let shell = find_shell(&settings.shell).ok_or_else(|| {
        tf(
            "no conozco la shell \"{valor}\"",
            &[("valor", &settings.shell)],
        )
    })?;
    settings.shell = SHELLS[shell].name.into();
    let backdrop = find_backdrop(&settings.backdrop).ok_or_else(|| {
        tf(
            "no hay un fondo \"{valor}\"",
            &[("valor", &settings.backdrop)],
        )
    })?;
    settings.backdrop = BACKDROPS.iter().find(|b| b.1 == backdrop).unwrap().0.into();
    let gpu = crate::renderer::find_gpu(&settings.renderer).ok_or_else(|| {
        tf(
            "no conozco el motor gráfico \"{valor}\"",
            &[("valor", &settings.renderer)],
        )
    })?;
    settings.renderer = gpu.name().into();
    let grid = crate::renderer::find_grid(&settings.grid).ok_or_else(|| {
        tf(
            "no conozco la forma de dibujar la grilla \"{valor}\"",
            &[("valor", &settings.grid)],
        )
    })?;
    settings.grid = grid.name().into();
    Ok(settings)
}

/// Vuelve a leer config.toml (lo editaste a mano).
pub(crate) fn reload_settings() -> Result<Settings, String> {
    let path = config_path().ok_or_else(|| t("no encuentro la carpeta de configuración"))?;
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    parse_settings(&text)
}

/// Lee la configuración. Si no existe la crea; si tiene errores, usa los valores por defecto (una
/// coma mal puesta no debería impedir abrir la terminal) y devuelve el error: la ventana lo avisa y
/// no guarda encima hasta que el archivo se arregle, para no pisar lo que tenía.
pub(crate) fn load_settings() -> (Settings, Option<String>) {
    let Some(path) = config_path() else {
        return (Settings::default(), None);
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => match parse_settings(&text) {
            Ok(settings) => (settings, None),
            Err(e) => (Settings::default(), Some(e)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Primera vez: dejamos el archivo con los valores por defecto para que sea fácil encontrarlo.
            let settings = Settings::default();
            let _ = save_settings(&settings);
            (settings, None)
        }
        Err(e) => (
            Settings::default(),
            Some(tf("no lo pude leer: {e}", &[("e", &e.to_string())])),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versioned_claude_executors_move_to_their_family() {
        let old = "simple_executor = 'claude-haiku-5-5'\ncomplex_executor = 'claude-opus-5-5'\n";
        let s = parse_settings(old).unwrap();
        assert_eq!(s.simple_executor, "claude-haiku");
        assert_eq!(s.complex_executor, "claude-opus");
        // Con un ejecutor propio de ese id, la versión está fijada a propósito.
        let own = "[[executor]]\nid = 'claude-opus-5-5'\nuse_for = 'x'\ncommand = 'claude --model claude-opus-5-5'";
        let s = parse_settings(&format!("{old}{own}")).unwrap();
        assert_eq!(s.complex_executor, "claude-opus-5-5");
        // Otro id y el vacío («lo elige el planificador») quedan igual.
        let s = parse_settings("simple_executor = ''\ncomplex_executor = 'codex'").unwrap();
        assert_eq!(
            (s.simple_executor.as_str(), s.complex_executor.as_str()),
            ("", "codex")
        );
    }

    #[test]
    fn language_is_saved_and_read_back() {
        assert_eq!(parse_settings("").unwrap().language, None);
        let settings = parse_settings("language = 'PT'").unwrap();
        assert_eq!(settings.language.as_deref(), Some("pt"));
        let back = parse_settings(&config_text(&settings)).unwrap();
        assert_eq!(back.language, settings.language);
        let default = config_text(&Settings::default());
        assert_eq!(parse_settings(&default).unwrap().language, None);
        assert!(parse_settings("language = 'ja'").is_err());
    }

    #[test]
    fn write_atomic_replaces_the_file_whole_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("orion-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // Crea la carpeta si falta, y reemplaza un archivo que ya existe.
        let path = dir.join("sub").join("estado.json");
        write_atomic(&path, "uno").unwrap();
        write_atomic(&path, "dos").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "dos");
        let names: Vec<String> = (std::fs::read_dir(path.parent().unwrap()).unwrap())
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["estado.json"]);
        // La copia de algo que no se pudo leer queda al lado, con `.bak`.
        let bak = back_up(&path).unwrap();
        assert_eq!(bak.file_name().unwrap(), "estado.json.bak");
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), "dos");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn window_json_se_escribe_y_se_vuelve_a_leer() {
        let state = WindowState::default().resized([1600.0, 900.0], false);
        // Maximizada: se guarda el tamaño de antes.
        let state = state.resized([2560.0, 1400.0], true);
        assert_eq!((state.size, state.maximized), ([1600.0, 900.0], true));
        let text = serde_json::to_string(&state).unwrap();
        assert_eq!(parse_window(&text), Some(state));
        assert_eq!(parse_window("{roto"), None);
    }

    #[test]
    fn la_ventana_leida_respeta_el_minimo() {
        let read = parse_window(r#"{"size":[100,-5],"maximized":false}"#).unwrap();
        assert_eq!(read.size, MIN_WINDOW);
    }

    #[test]
    fn config_parses_and_fills_defaults() {
        let s: Settings = toml::from_str(&config_text(&Settings::default())).unwrap();
        assert_eq!(
            (s.font.family.as_str(), s.font.size),
            (crate::fonts::default_family(), 14.0)
        );
        // Lo que falta toma el valor por defecto; un entero sirve como tamaño.
        let s: Settings = toml::from_str("[font]\nfamily = \"Monocraft\"").unwrap();
        assert_eq!((s.font.family.as_str(), s.font.size), ("Monocraft", 14.0));
        let s: Settings = toml::from_str("[font]\nsize = 16").unwrap();
        assert_eq!(s.font.size, 16.0);
        // Un config viejo, sin line_height, toma el valor por defecto.
        assert_eq!(s.font.line_height, 1.2);
        assert!(s.auto_executors); // los configs anteriores activan la detección automática
        assert!(s.disabled_executors.is_empty());
    }

    #[test]
    fn bad_config_gives_a_short_error_and_odd_values_are_clamped() {
        let err = parse_settings("[font]\nfamily = \"Monocraft\"\nsize = grande\n").err();
        assert!(
            err.as_deref().is_some_and(|e| e.starts_with("línea 3:")),
            "{err:?}"
        );
        let s = parse_settings("ui_scale = 9\n[font]\nsize = 0\nline_height = 50").unwrap();
        assert_eq!(
            (s.font.size, s.font.line_height, s.ui_scale),
            (6.0, 3.0, 3.0)
        );
        // Tema: sin importar mayúsculas; uno que no existe es un error.
        assert_eq!(
            parse_settings("theme = 'dracula'").unwrap().theme,
            "Dracula"
        );
        let err = parse_settings("theme = 'Nope'").err().unwrap();
        assert!(err.contains("Nope"), "{err}");
        // La shell, escrita como en la lista (las de Windows y Mac son distintas: se usa la última).
        let last = SHELLS[SHELLS.len() - 1].name;
        let text = format!("shell = '{}'", last.to_lowercase());
        assert_eq!(parse_settings(&text).unwrap().shell, last);
        assert!(parse_settings("shell = 'nada'").is_err());
        assert_eq!(
            parse_settings("backdrop = 'acrilico'").unwrap().backdrop,
            "Acrílico"
        );
        assert!(parse_settings("backdrop = 'vidrio'").is_err());
    }

    #[test]
    fn daily_limits_reload_and_reject_invalid_settings() {
        let text = r#"
[[daily_limit]]
tokens = 1000000
usd = 5

[[daily_limit]]
tool = "codex"
usd = 0.25

[[daily_limit]]
tool = "claude"
tokens = 800000
"#;
        let settings = parse_settings(text).unwrap();
        assert_eq!(settings.daily_limits[0].tool, LimitTool::Total);
        assert_eq!(settings.daily_limits[0].usd, Some(5.0));
        assert_eq!(
            parse_settings(&config_text(&settings))
                .unwrap()
                .daily_limits,
            settings.daily_limits
        );
        assert!(
            parse_settings(&config_text(&Settings::default()))
                .unwrap()
                .daily_limits
                .is_empty()
        );
        for invalid in [
            "",
            "tokens = 0",
            "tokens = -1",
            "usd = 0",
            "usd = nan",
            "usd = inf",
            "usd = -1.0",
            "tool = 'gemini'\ntokens = 1",
            "tokens = 1\n[[daily_limit]]\ntokens = 2",
        ] {
            assert!(
                parse_settings(&format!("[[daily_limit]]\n{invalid}")).is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn saved_prices_come_back() {
        // El ejemplo va comentado.
        let text = config_text(&Settings::default());
        assert!(parse_settings(&text).unwrap().prices.is_empty());
        let s = Settings {
            prices: vec![Price {
                model: "gpt-x".into(),
                input: 1.25,
                output: 10.0,
                cache_read: Some(0.125),
                cache_write: None,
                cache_write_1h: None,
            }],
            ..Settings::default()
        };
        assert_eq!(parse_settings(&config_text(&s)).unwrap().prices, s.prices);
    }

    #[test]
    fn color_overrides_parse_and_bad_hex_says_which_key() {
        let s = parse_settings("[colors]\nfg = '#010203'\nansi4 = '#A0B0C0'").unwrap();
        let o = s.colors.overrides();
        assert_eq!(o.fg, parse_hex("#010203"));
        assert_eq!(o.ansi[4], parse_hex("#A0B0C0"));
        assert_eq!(o.bg, None);
        let err = parse_settings("[colors]\nbg = '#12'").err().unwrap();
        assert_eq!(err, "colors.bg: '#12' no es un color #RRGGBB");
        let err = parse_settings("[colors]\nansi7 = 'nope'").err().unwrap();
        assert!(err.starts_with("colors.ansi7:"), "{err}");
    }

    #[test]
    fn color_overrides_save_and_load() {
        let mut s = Settings::default();
        s.colors.bg = Some("#123456".into());
        let text = config_text(&s);
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.colors, s.colors);
        // Sin overrides, la tabla va comentada (el ejemplo no se lee como configuración).
        let text = config_text(&Settings::default());
        assert!(text.contains("# [colors]"));
        assert!(!text.lines().any(|l| l.trim() == "[colors]"));
    }

    #[test]
    fn saved_config_round_trips() {
        // Lo que guarda el menú se vuelve a leer igual, incluidas rutas con '\' y comillas.
        let mut s = Settings::default();
        let back: Settings = toml::from_str(&config_text(&s)).unwrap();
        assert!(back.agents.is_empty() && back.executors.is_empty()); // el ejemplo va comentado
        s.agents = vec![Agent {
            name: "Revisor".into(),
            id: Some("revisor-propio".into()),
            use_for: Some(r#"revisar "tests" en C:\repo"#.into()),
            executor: Some(r#"mi-agente --modo "revisar" --prompt {prompt}"#.into()),
            command: r#"mi-agente --modo "revisar""#.into(),
            worktree: true,
        }];
        s.disabled_executors = vec!["codex".into(), r#"raro "id" \x"#.into()];
        s.favorite_models = vec!["opencode-deepseek-deepseek-v4-pro".into()];
        s.assistant = AssistantSettings {
            enabled: true,
            provider: crate::assistant::Protocol::OpenAi,
            base_url: "https://api.deepseek.com".into(),
            model: r#"deep "seek""#.into(),
            api_key_env: "DEEPSEEK_API_KEY".into(),
            auto_suggest: true,
            max_output_lines: 25,
        };
        s.simple_executor = "codex".into();
        s.complex_executor = String::new(); // «lo elige el planificador» también se guarda
        s.executors = vec![Executor {
            id: "junie".into(),
            use_for: r#"cambios "grandes" en C:\repo"#.into(),
            command: "junie --model=mix.normal --prompt={prompt}".into(),
        }];
        for family in ["Monocraft", r#"C:\fuentes\Mi "Fuente".otf"#] {
            s.font.family = family.into();
            s.font.size = 18.0;
            s.font.line_height = 1.35;
            s.ui_scale = 1.25;
            for auto in [true, false] {
                s.auto_executors = auto;
                let back = parse_settings(&config_text(&s)).unwrap();
                assert!(back == s, "no volvió igual: {family}, auto={auto}");
            }
        }
    }

    #[test]
    fn old_profiles_keep_optional_executor_fields_absent_when_saved() {
        let settings =
            parse_settings("[[agent]]\nname = 'Solo paleta'\ncommand = 'mi-agente'").unwrap();
        let agent = &settings.agents[0];
        assert_eq!(agent.id, None);
        assert_eq!(agent.use_for, None);
        assert_eq!(agent.executor, None);
        assert!(!agent.worktree);
        let text = config_text(&settings);
        for key in ["id", "use_for", "executor"] {
            assert!(
                !text
                    .lines()
                    .any(|line| line.starts_with(&format!("{key} =")))
            );
        }
        assert!(parse_settings(&text).unwrap() == settings);
    }

    #[test]
    fn unified_profiles_round_trip_with_implicit_and_explicit_ids() {
        let settings = parse_settings(
            r#"
auto_executors = false
[[agent]]
name = "Mi agente"
command = "mi-agente"
use_for = "programar"
executor = "mi-agente --prompt {prompt}"
[[agent]]
name = "Otro agente"
command = "otro"
id = "mi-id"
executor = "otro {prompt}"
"#,
        )
        .unwrap();
        assert!(!settings.auto_executors);
        assert!(parse_settings(&config_text(&settings)).unwrap() == settings);
    }
}
