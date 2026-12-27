//! La app: las pestañas, la configuración y lo que pasa en cada frame.
//!
//! Cada pestaña es una terminal o un grafo de commits (`graph`). Una terminal tiene uno o más
//! paneles (splits) y cada panel es una `Session` (su shell, su grilla, sus bloques). `session`, `panes`, `render` y `menu` son submódulos: al ser hijos de `app`,
//! pueden usar los campos privados de `Orion`.

/// En macOS los atajos de Orion van con Cmd y Control queda para la terminal (Ctrl+C interrumpe).
const MAC: bool = cfg!(target_os = "macos");

/// Nombre de un atajo para tooltips y la paleta: `keys!("+Shift+P")` es "Ctrl+Shift+P" en
/// Windows y "Cmd+Shift+P" en Mac. Con texto antes y después:
/// `keys!("Paleta   ", "+Shift+P", "")` es "Paleta   Ctrl+Shift+P".
macro_rules! keys {
    ($rest:literal) => {
        keys!("", $rest, "")
    };
    ($before:literal, $rest:literal, $after:literal) => {
        if cfg!(target_os = "macos") {
            concat!($before, "Cmd", $rest, $after)
        } else {
            concat!($before, "Ctrl", $rest, $after)
        }
    };
}

mod agentbar;
mod assist;
mod chrome;
mod file_graph;
mod frame_stats;
mod graph;
mod graph_actions;
mod graph_panels;
mod home;
#[cfg(target_os = "macos")]
mod macmenu;
mod menu;
mod motion;
mod orchestrate;
mod overlay;
mod palette;
mod panes;
mod popmenu;
mod project;
mod render;
mod restore;
mod review;
mod session;
mod settings;
mod settings_agents;
mod settings_assistant;
mod settings_usage;
mod sidebar;
mod titlebar;
mod usage_panel;

use crate::blocks::Status;
use crate::colors::{surface, theme};
use crate::config::{
    Settings, UI_SCALE, WindowState, config_modified, load_window, reload_settings, save_window,
};
use crate::fonts::{apply_font, is_font_file};
use crate::i18n::{t, tf};
use crate::logo::Logo;
use crate::pty::{Error, find_shell, usable_shell};
use crate::update::{self, State as UpdateState, Updater};
use alacritty_terminal::term::TermMode;
use eframe::egui;
use menu::SettingsMenu;
use palette::Palette;
use panes::{Side, Split};
use portable_pty::{Child, MasterPty};
use project::Project;
use session::{AgentStatus, AgentWatch, Session};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime};

/// Lo que muestra una pestaña.
enum Content {
    /// Una shell. Va en un `Split` de una sola hoja: los splits de la vista combinan pestañas
    /// (ver `Orion::view`), así cada terminal tiene su fila en la barra lateral.
    Terminal(Split<Session>),
    /// El grafo de commits de `Tab::repo`: sin shell, sin splits y sin teclado para una terminal.
    Graph(Box<graph::GraphTab>),
    /// El mapa de archivos y dependencias de una carpeta (`FileGraphTab`).
    FileGraph(Box<file_graph::FileGraphTab>),
    /// El orquestador del repo: su estado vive en `Orion::orchestrate` (lo busca por esta ruta),
    /// así cerrar la pestaña no pierde el plan. Como el Grafo, sin shell ni splits.
    Orchestrate(PathBuf),
}

/// Una pestaña: una fila de la barra lateral y, en la vista, un panel.
struct Tab {
    /// Fijo mientras viva (el índice en `Orion::tabs` cambia al cerrar otras): la vista lo usa.
    id: u64,
    content: Content,
    /// El `id` de su shell (en una pestaña Grafo no apunta a nada).
    focus: u64,
    /// Raíz del repo al que pertenece (para agrupar la barra lateral); None = terminal suelta.
    repo: Option<PathBuf>,
    /// El agente con que se abrió, para distinguir varias pestañas de un mismo proyecto.
    agent: Option<String>,
    /// Original launch command, retained for the tab logo after command blocks are cleared.
    agent_command: Option<String>,
    /// La carpeta del worktree si la pestaña nació en uno (para no limpiarlo mientras se usa).
    worktree: Option<PathBuf>,
    /// La rama de ese worktree, anotada al crearlo: la banda y la barra lateral la muestran sin
    /// volver a preguntarle a git en cada frame.
    branch: Option<String>,
    /// El resumen de lo que se le pidió al agente (el título de su subtarea del plan).
    task: Option<String>,
    /// El modelo con que corre, en limpio ("Opus 5.5"); solo lo traen los del orquestador.
    model: Option<String>,
    /// Desde cuándo trabaja su agente.
    started: Option<Instant>,
    /// Lo último que el agente puso de título a su terminal («Responder al mensaje de…»): se
    /// guarda para seguir mostrándolo cuando cierre y la shell vuelva a titular con la carpeta.
    titled: Option<String>,
    /// El `id` del panel donde Orion escribió el agente (con splits el foco cambia); su
    /// `Session::agent` dice cómo va. None = pestaña que no es de agente.
    agent_run: Option<u64>,
    /// Lo que hace su agente en este frame (`agent_activity`). Se calcula una vez por frame en
    /// `Orion::logic`, después de leer la salida: la barra lateral, la banda y el orquestador
    /// lo leen de aquí en vez de mirar la pantalla cada uno.
    /// ponytail: una pestaña abierta después de `logic` lo tiene en None hasta el frame siguiente.
    activity: Option<agentbar::Activity>,
    /// El `id` de la pestaña de la que cuelga (la terminal de «Probar» cuelga de su agente): la
    /// barra lateral la pone justo debajo, con sangría. Si esa pestaña ya no existe, no cuenta.
    parent: Option<u64>,
    /// Ya se avisó que el agente terminó con error (para no repetir el aviso cada frame).
    agent_notified: bool,
    /// El cwd con que se calculó `repo` por última vez (ver `repo_to_check`).
    repo_cwd: Option<PathBuf>,
    /// El repo de ese cwd, que un hilo le está preguntando a git.
    repo_check: Option<Receiver<Option<PathBuf>>>,
    /// El nombre que le puso la persona: reemplaza al título en la fila. Dura lo que la pestaña
    /// (no se guarda en disco).
    custom_title: Option<String>,
    /// El tinte de su fila en la barra lateral (ver `sidebar::TabColor`). Tampoco se guarda.
    color: Option<sidebar::TabColor>,
    /// Volvió al abrir Orion con un agente: espera que elijas retomar o empezar de cero (ver
    /// `restore`).
    restore: Option<restore::Pending>,
}

impl Tab {
    fn new(session: Session) -> Self {
        let focus = session.id;
        Self::with(Content::Terminal(Split::new(session)), focus)
    }

    /// Una pestaña Grafo del repo `repo`.
    fn graph(repo: PathBuf) -> Self {
        let graph = Box::new(graph::GraphTab::new(repo.clone()));
        let mut tab = Self::with(Content::Graph(graph), 0);
        tab.repo = Some(repo);
        tab
    }

    /// Una pestaña con el mapa de archivos de `root`.
    fn file_graph(root: PathBuf, repo: Option<PathBuf>) -> Self {
        let fg = Box::new(file_graph::FileGraphTab::new(root));
        let mut tab = Self::with(Content::FileGraph(fg), 0);
        tab.repo = repo;
        tab
    }

    /// La pestaña del orquestador de `repo` (ver `Content::Orchestrate`).
    fn orchestrate(repo: PathBuf) -> Self {
        let mut tab = Self::with(Content::Orchestrate(repo.clone()), 0);
        tab.repo = Some(repo);
        tab
    }

    fn with(content: Content, focus: u64) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            repo: None,
            agent: None,
            agent_command: None,
            worktree: None,
            branch: None,
            task: None,
            model: None,
            started: None,
            titled: None,
            agent_run: None,
            activity: None,
            parent: None,
            agent_notified: false,
            repo_cwd: None,
            repo_check: None,
            custom_title: None,
            color: None,
            restore: None,
            focus,
            content,
        }
    }

    /// Los paneles, si es una terminal.
    fn panes(&self) -> Option<&Split<Session>> {
        match &self.content {
            Content::Terminal(panes) => Some(panes),
            Content::Graph(_) | Content::FileGraph(_) | Content::Orchestrate(_) => None,
        }
    }

    /// Cómo se llama mientras la arrastras: quién trabaja en ella o su título.
    fn drag_title(&self) -> String {
        if let Some(name) = &self.custom_title {
            return name.clone();
        }
        (self.who()).unwrap_or_else(|| tab_label(None, plain_title(&self.title())))
    }

    /// Su lugar dentro del grupo de su repo en la barra lateral (ver `grouped_order`). Las
    /// sueltas (sin repo) no tienen espacios reservados: quedan en el orden en que se abrieron.
    fn slot(&self) -> Slot {
        let Some(repo) = &self.repo else {
            return Slot::Terminal;
        };
        match &self.content {
            // Solo el mapa del repo entero ocupa su espacio; el de un worktree es una pestaña más.
            Content::FileGraph(fg) if same_path_key(fg.root()) == same_path_key(repo) => {
                Slot::FileGraph
            }
            Content::Graph(_) => Slot::Graph,
            Content::Orchestrate(_) => Slot::Orchestrate,
            _ if self.agent.is_some() || self.agent_run.is_some() || self.worktree.is_some() => {
                Slot::Agent
            }
            _ => Slot::Terminal,
        }
    }

    /// Si es una terminal (la única que puede compartir la vista con otras).
    fn is_terminal(&self) -> bool {
        matches!(self.content, Content::Terminal(_))
    }

    fn panes_mut(&mut self) -> Option<&mut Split<Session>> {
        match &mut self.content {
            Content::Terminal(panes) => Some(panes),
            Content::Graph(_) | Content::FileGraph(_) | Content::Orchestrate(_) => None,
        }
    }

    /// El panel con foco; None en una pestaña Grafo.
    fn focused(&self) -> Option<&Session> {
        self.panes()?.get(self.focus)
    }

    fn focused_mut(&mut self) -> Option<&mut Session> {
        let focus = self.focus;
        self.panes_mut()?.get_mut(focus)
    }

    /// El título del panel con foco, o "Grafo" / "Mapa de archivos" / "Orquestador".
    fn title(&self) -> String {
        match &self.content {
            Content::Terminal(_) => self
                .focused()
                .map_or_else(|| t("Grafo").into(), Session::title),
            Content::Graph(_) => t("Grafo").into(),
            Content::Orchestrate(_) => t("Orquestador").into(),
            Content::FileGraph(fg) => {
                if self.repo.is_some() {
                    t("Mapa de archivos").into()
                } else {
                    tf(
                        "Mapa · {carpeta}",
                        &[("carpeta", folder_name(fg.root()).as_str())],
                    )
                }
            }
        }
    }

    /// El logo del agente de esta pestaña (ver `agent_logo`).
    fn logo(&self) -> Option<Logo> {
        self.pane_logo(self.focused()?)
    }

    /// El logo que le toca a un panel suyo (ver `agent_logo`).
    fn pane_logo(&self, session: &Session) -> Option<Logo> {
        let running = matches!(session.activity(), Some(Status::Running(_)))
            .then(|| session.last_command())
            .flatten();
        let launched = self.agent_command.as_deref();
        agent_logo(running, launched, &session.title())
    }

    /// Cómo va el agente de esta pestaña; None si no es de agente (o su panel ya se cerró).
    pub(super) fn agent_status(&self) -> Option<AgentStatus> {
        let pane = self.agent_run?;
        Some(self.panes()?.get(pane)?.agent?.status)
    }

    /// Quién trabaja en la pestaña, para la primera línea de su fila y de su banda. Las
    /// pestañas de un plan se llaman como su subtarea, que ya se muestra aparte: ahí el que
    /// trabaja es el modelo.
    fn who(&self) -> Option<String> {
        let agent = self.agent.clone();
        let named_after_task = agent
            .as_deref()
            .is_some_and(|a| self.task.as_deref() == Some(a));
        if named_after_task {
            self.model.clone().or(agent)
        } else {
            agent
        }
    }

    /// Lo que se le pidió al agente, en palabras: el título de su subtarea del plan o, si lo
    /// abriste a mano, lo último que el agente puso de título a su terminal.
    fn task_line(&self) -> Option<String> {
        self.task.clone().or_else(|| self.titled.clone())
    }

    /// Anota el título del agente si dice en qué anda (ver `says_what_it_does`).
    fn remember_title(&mut self) {
        // Solo mientras el agente corre: antes y después, el título es el de la shell.
        if self.activity.is_none() {
            return;
        }
        let Some(session) = self.focused() else {
            return;
        };
        let (raw, cwd) = (session.title(), session.cwd.clone());
        let title = without_folder(plain_title(&raw), cwd.as_deref()).to_string();
        if says_what_it_does(&title, self.agent.as_deref(), cwd.as_deref()) {
            self.titled = Some(title);
        }
    }

    /// Qué está haciendo el agente de la pestaña, si sigue abierto (ver `agentbar::Activity`).
    /// None si la pestaña no es de agente o el suyo ya terminó.
    /// Primero se mira si te pide algo: un diálogo de permiso queda en pantalla aunque el
    /// programa se siga redibujando.
    fn agent_activity(&self) -> Option<agentbar::Activity> {
        let session = self.panes()?.get(self.agent_run?)?;
        let live = matches!(
            self.shown_status()?,
            AgentStatus::Starting | AgentStatus::Running
        );
        if !live {
            return None;
        }
        Some(if session.asks_for_action() {
            agentbar::Activity::Asking
        } else if session.busy() {
            agentbar::Activity::Working
        } else {
            agentbar::Activity::Answered
        })
    }

    /// Cómo va el agente, tal como se muestra. Mientras corre es lo que dicen las marcas; una
    /// vez que terminó, manda el último comando de su panel: si lo volviste a lanzar a mano (u
    /// otro programa), se ve en marcha, y no «Falló» por cómo salió el primero. El orquestador
    /// sigue mirando `agent_status`, que ya no cambia después de terminar.
    fn shown_status(&self) -> Option<AgentStatus> {
        let session = self.panes()?.get(self.agent_run?)?;
        let status = session.agent?.status;
        if !matches!(status, AgentStatus::Done(_)) {
            return Some(status);
        }
        Some(match session.activity() {
            Some(Status::Running(_)) => AgentStatus::Running,
            Some(Status::Done(code, _)) => AgentStatus::Done(code),
            _ => status,
        })
    }

    /// La banda que va arriba del panel `pane`: de dónde salió (la carpeta del repo o la rama de
    /// su worktree) y, si el agente corre ahí, con qué modelo, qué se le pidió y cómo va.
    /// `project` es si en su repo hay algún agente abierto. Una pestaña de agente siempre la
    /// lleva; una terminal, solo si es la del repo donde trabajan los agentes (la «padre»), que
    /// hay que poder distinguir de sus ramas. En las demás, la franja solo le quitaría filas.
    fn band(&self, pane: u64, project: bool) -> Option<agentbar::Band> {
        if self.agent.is_none() && !(project && self.repo.is_some()) {
            return None;
        }
        let session = self.panes()?.get(pane)?;
        let folder = self.repo.as_deref().or(session.cwd.as_deref());
        let place = match (&self.worktree, &self.branch) {
            (Some(_), Some(branch)) => agentbar::Place::Worktree(branch.clone()),
            (Some(path), None) => agentbar::Place::Worktree(folder_name(path)),
            (None, _) => agentbar::Place::Parent(folder.map(folder_name).unwrap_or_default()),
        };
        // El agente corre en un solo panel: los demás son terminales en la misma carpeta.
        let mine = self.agent_run == Some(pane);
        let status = mine.then(|| self.shown_status()).flatten();
        let working = matches!(status, Some(AgentStatus::Starting | AgentStatus::Running));
        let who = mine.then(|| self.who()).flatten();
        Some(agentbar::Band {
            place,
            logo: mine.then(|| self.pane_logo(session)).flatten(),
            // El modelo, salvo que ya sea el nombre que se muestra (ver `who`).
            model: (self.model.clone()).filter(|model| mine && Some(model) != who.as_ref()),
            summary: mine.then(|| self.task_line()).flatten(),
            agent: who,
            status,
            activity: self.activity.filter(|_| mine),
            since: working.then(|| self.started.map(|t| t.elapsed())).flatten(),
            can_finish: false,
        })
    }
}

/// Los títulos que pone una shell sola, sin nada corriendo: no son la tarea de nadie.
const SHELL_NAMES: [&str; 9] = [
    "sh",
    "bash",
    "zsh",
    "fish",
    "nu",
    "pwsh",
    "powershell",
    "cmd",
    "wsl",
];

/// Si el título que puso un programa cuenta en qué anda. Los agentes ponen ahí lo que están
/// haciendo («Responder al mensaje de…»); una shell pone la carpeta, y el agente, su nombre:
/// eso ya se ve en la fila, así que no es noticia.
fn says_what_it_does(title: &str, agent: Option<&str>, cwd: Option<&std::path::Path>) -> bool {
    let title = title.trim();
    let path = title.starts_with('~') || title.contains(std::path::MAIN_SEPARATOR);
    if title.is_empty() || path {
        return false;
    }
    // El nombre de una shell es lo que queda de título cuando no corre nada.
    let lower = title.to_lowercase();
    if SHELL_NAMES.contains(&lower.trim_end_matches(".exe")) {
        return false;
    }
    // Que lo nombre alcanza: varios lo escriben con un símbolo que gira delante («◐ Codex»).
    let names_agent = agent.is_some_and(|a| lower.contains(&a.to_lowercase()));
    let is_folder = (cwd.map(folder_name)).is_some_and(|folder| folder.eq_ignore_ascii_case(title));
    !names_agent && !is_folder
}

/// El título de un agente sin la carpeta que algunos le pegan detrás («Saluda al usuario |
/// josedh»): en la fila la carpeta ya está en el nombre de su grupo.
fn without_folder<'a>(title: &'a str, cwd: Option<&std::path::Path>) -> &'a str {
    let Some(folder) = cwd.map(folder_name) else {
        return title;
    };
    match title.rsplit_once('|') {
        Some((task, tail)) if tail.trim().eq_ignore_ascii_case(&folder) => task.trim(),
        _ => title,
    }
}

pub(crate) struct Orion {
    /// Las pestañas abiertas, de arriba abajo.
    tabs: Vec<Tab>,
    /// `ORION_FRAME_STATS=1`: cuántos frames y cuánta CPU, cada 5 segundos.
    frame_stats: frame_stats::FrameStats,
    /// La pestaña con el foco: la que recibe el teclado.
    active: usize,
    /// Qué pestañas se ven y cómo se reparten la ventana (ids de `Tab`). La activa siempre está;
    /// las demás siguen vivas en la barra lateral aunque no se vean. None = no hay pestañas.
    view: Option<Split<u64>>,
    /// La vista de terminales que tapó un Grafo (que va solo): vuelve al elegir una de ellas.
    stash: Option<Split<u64>>,
    /// El `id` de la pestaña activa la última vez que se acomodó la vista (ver `sync_view`).
    shown: u64,
    /// Dónde se dibujó cada pestaña de la vista en el último frame (para Ctrl+Alt+flechas).
    view_rects: Vec<(u64, egui::Rect)>,
    /// Cuántas veces empezaste a arrastrar una terminal: cada arrastre anima desde cero.
    drag_count: u64,
    /// Si en el frame anterior se arrastraba una terminal.
    dragging: bool,
    /// Lo último que mostró la vista previa al arrastrar: se mantiene en los huecos entre
    /// lugares, para que no parpadee.
    drop_last: Option<(u64, Option<Side>)>,
    settings: Settings,
    menu: SettingsMenu,
    palette: Palette,
    /// Un orquestador por proyecto (repo raíz); cada uno se ve en su pestaña
    /// (`Content::Orchestrate`).
    orchestrate: orchestrate::Orchestrators,
    /// Tokens y costo de hoy y de los agentes del plan.
    usage: crate::usage::Monitor,
    project: Project,
    /// La ventana "Ver cambios" de una pestaña con worktree.
    review: Option<review::Review>,
    /// Proyectos guardados (projects.json).
    saved: Vec<project::Saved>,
    /// Si la ventana tenía el foco en el frame anterior (para avisar cambios a la app de la pestaña).
    focused: bool,
    /// La barra lateral de pestañas está oculta: la terminal usa todo el ancho.
    sidebar_hidden: bool,
    /// Cuánto se ve la barra lateral en este frame, de 0 a 1: entre medio, se está deslizando.
    sidebar_shown: f32,
    /// Aviso breve ("Salida copiada") y desde cuándo se muestra.
    toast: Option<(String, Instant)>,
    /// La limpieza de worktrees en curso: avisa su resumen al terminar.
    cleaning: Option<Receiver<String>>,
    /// Actualización manual del caché del grafo de archivos en curso: avisa su resumen al terminar.
    graph_cache_job: Option<Receiver<String>>,
    /// Avisos de los hilos que terminan de cerrar pestañas (ver `close_tab`). Un solo canal para
    /// todos: varios cierres seguidos no se pisan.
    closing: (mpsc::Sender<String>, Receiver<String>),
    /// Por qué panel empieza a procesar salida este frame (ver `OUTPUT_BUDGET`).
    output_turn: usize,
    /// Pestañas de agente que esperan a que su worktree termine de crearse.
    worktree_jobs: Vec<WorktreeJob>,
    /// Qué se quiere cerrar con un agente trabajando adentro: espera a que lo confirmes.
    close_ask: Option<CloseAsk>,
    /// Ya confirmaste cerrar Orion: el próximo pedido de cierre no vuelve a preguntar.
    quit_confirmed: bool,
    /// Último título que le pusimos a la ventana (para cambiarlo solo cuando hace falta).
    window_title: String,
    /// El error de config.toml, si lo tiene: mientras tanto no se guarda encima (se perdería lo
    /// que el archivo tenía). Se borra cuando el archivo se vuelve a leer bien.
    config_error: Option<String>,
    /// Fecha de config.toml la última vez que lo miramos, y cuándo fue eso.
    config_modified: Option<SystemTime>,
    config_checked: Instant,
    /// Some = se muestra el medidor de rendimiento.
    perf: Option<Perf>,
    /// La ventana nativa (HWND en Windows, NSView en macOS): para pedirle Mica o acrílico.
    window: Option<crate::backdrop::Window>,
    /// El tamaño de la ventana en el último frame, para saber cuándo cambió.
    window_size: Option<egui::Vec2>,
    /// Cuándo volver a limpiar la capa GDI (ver `clear_gdi_layer`).
    gdi_recheck: Option<Instant>,
    /// Lo último guardado en window.json.
    window_state: WindowState,
    /// Desde cuándo `window_state` cambió sin guardarse (ver `WINDOW_SAVE_DELAY`).
    window_unsaved: Option<Instant>,
    updater: Updater,
    /// Buscaste actualizaciones a mano: avisar también si está al día o si falló.
    /// (La revisión automática al abrir es silenciosa: sin internet no hay nada que molestar.)
    update_asked: bool,
    /// Fallback grid size when no tab is open yet (from the initial window estimate).
    default_grid: (u16, u16),
    /// Guarda las pestañas en session.json para volver a abrirlas (ver `restore`).
    session: restore::Saver,
    /// Mac: la barra de menú del sistema, con las opciones de Orion.
    #[cfg(target_os = "macos")]
    mac_menu: macmenu::MacMenu,
}

/// Medidor de rendimiento (paleta → "Mostrar rendimiento"): cuánto tarda cada frame y cuántos hay por segundo.
struct Perf {
    /// Tiempo de CPU por frame en ms, promediado para que el número no salte.
    avg_ms: f32,
    frames: u32,
    fps: u32,
    since: Instant,
}

impl Perf {
    fn new() -> Self {
        Self {
            avg_ms: 0.0,
            frames: 0,
            fps: 0,
            since: Instant::now(),
        }
    }

    /// Suma un frame que tardó `cpu` segundos (lo mide eframe: nuestro código + preparar los triángulos).
    fn frame(&mut self, cpu: f32) {
        self.avg_ms = self.avg_ms * 0.9 + cpu * 1000.0 * 0.1;
        self.frames += 1;
        if self.since.elapsed() >= Duration::from_secs(1) {
            (self.fps, self.frames, self.since) = (self.frames, 0, Instant::now());
        }
    }
}

/// Space between the terminal panes and the window edges, and between two panes.
const PANE_GAP: f32 = 8.0;
/// Cuántas pestañas caben a la vez en la vista: con más, cada terminal queda angosta.
const MAX_PANES: usize = 4;
/// Corner radius of a terminal pane.
const PANE_RADIUS: f32 = 10.0;

/// Cada cuánto se revisa si config.toml cambió.
/// ponytail: se pregunta la fecha del archivo (stdlib); el crate `notify` avisaría al instante, sin preguntar.
const CONFIG_POLL: Duration = Duration::from_secs(1);
/// Cuánto tiene que quedarse quieto el tamaño de la ventana para guardarlo en window.json.
const WINDOW_SAVE_DELAY: Duration = Duration::from_millis(500);
/// Cuánto después de un cambio de tamaño se vuelve a limpiar la capa GDI de la ventana.
/// ponytail: medido a ojo; si al abrir todavía se ve claro, subirlo.
const GDI_RECHECK: Duration = Duration::from_millis(500);

/// Algo que se pidió sobre las pestañas o los paneles en este frame.
#[derive(Clone)]
enum Action {
    /// Pestaña nueva con esa shell (índice en `pty::SHELLS`), o con la de config.toml.
    NewTab(Option<usize>),
    CloseTab(usize),
    SelectTab(usize),
    /// Dividir el panel con foco: a la derecha (true) o hacia abajo.
    Split(bool),
    /// Dividir el panel con foco por su lado largo: un panel ancho, a la derecha; uno alto,
    /// hacia abajo. Así, de a uno, los cuatro quedan en una grilla de 2 × 2.
    SplitAuto,
    ClosePane,
    /// Mover el foco al panel de al lado, ej. (1, 0) = el de la derecha.
    Focus(egui::Vec2),
    /// Abrir o cerrar la paleta de comandos.
    Palette,
    /// Mostrar u ocultar la barra lateral de pestañas.
    ToggleSidebar,
    OpenSettings,
    OpenUsageSettings,
    /// Abrir Configuración en la sección Agentes.
    AddAgent,
    /// Cambiar el tamaño de la letra en tantos puntos.
    FontSize(f32),
    /// Usar el tema con ese índice en `colors::THEMES`.
    Theme(usize),
    TogglePerf,
    /// Usar el fondo con ese índice en `backdrop::BACKDROPS`.
    Backdrop(usize),
    CheckUpdates,
    /// Bajar e instalar esa versión.
    InstallUpdate(String),
    RestartForUpdate,
    /// Abrir el agente con ese índice en `settings.agents`.
    Agent(usize),
    /// Abrir el agente preinstalado con ese índice en `agents::PROVIDERS`.
    Provider(usize),
    /// Abrir (o enfocar) la pestaña del orquestador (una tarea → varios agentes, cada uno con su
    /// modelo) del repo de la pestaña actual.
    Orchestrate,
    /// Abrir (o enfocar) el orquestador de ese repo (su espacio en el cuadro del proyecto, en el
    /// sidebar; también el de un proyecto guardado que no tiene pestañas).
    ProjectOrchestrate(PathBuf),
    /// Lo mismo con su Grafo de git.
    ProjectGraph(PathBuf),
    /// Un agente en la carpeta de ese repo, desde el «+» de su cuadro.
    ProjectAgent(PathBuf, AgentChoice),
    /// Una terminal sola en ese repo, desde el «+» de su cuadro.
    ProjectTerminal(PathBuf),
    /// Abrir la ventana de "Nuevo proyecto": un repo y un agente, en su propia pestaña.
    NewProject,
    /// Otro agente en el repo de esa pestaña (el `bool` es si va en un worktree nuevo).
    InProject(usize, AgentChoice, bool),
    /// Una terminal sola en el repo de esa pestaña.
    TerminalIn(usize),
    /// Borrar los worktrees de Orion que ya no usa ninguna pestaña (y su rama, si se puede).
    CleanWorktrees,
    /// Reabrir el proyecto guardado con ese índice en `Orion::saved`.
    OpenSaved(usize),
    /// Quitarlo de los proyectos guardados.
    ForgetSaved(usize),
    /// Abrir "Ver cambios" de la pestaña con worktree.
    Review(usize),
    /// Abrir (o enfocar, si ya está) la pestaña Grafo del repo de esa pestaña.
    Graph(usize),
    /// Abrir (o enfocar, si ya está) la pestaña Mapa de archivos de esa pestaña.
    FileGraph(usize),
    /// Reanalizar el grafo de dependencias de la carpeta/repo de esa pestaña y guardar el caché.
    RefreshGraphCache(usize),
    /// Eliminar los cachés de grafos de carpetas que ya no existen.
    PruneGraphCaches,
    /// Lo mismo, del repo entero (su espacio en la barra lateral): `FileGraph` de una pestaña
    /// de agente abriría el de su worktree.
    RepoFileGraph(PathBuf),
    /// Poner al día el mapa del proyecto (`AGENTS.md`) del repo de esa pestaña.
    UpdateMap(usize),
    /// Fusionar la rama de esa pestaña en la rama del repo principal.
    Merge(usize),
    /// Borrar el worktree y la rama de esa pestaña, y cerrarla.
    Discard(usize),
    /// Ponerle ese nombre a la pestaña (None, o vacío: volver al título automático).
    Rename(usize, Option<String>),
    /// Teñir la fila de la pestaña (None = sin color).
    SetColor(usize, Option<sidebar::TabColor>),
    /// Otra terminal en el worktree de esa pestaña, colgada de su agente (ver
    /// `new_worktree_terminal`).
    NewWorktreeTerminal(usize),
}

/// Un agente esperando su worktree: su panel, por dónde llega la carpeta, y qué lanzar ahí.
struct WorktreeJob {
    pane: u64,
    rx: Receiver<Result<PathBuf, String>>,
    name: String,
    command: String,
}

/// Un agente que se puede elegir para un proyecto: uno de los que Orion detecta solo, o un
/// perfil `[[agent]]` de config.toml.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AgentChoice {
    Provider(usize),
    Profile(usize),
}

impl AgentChoice {
    fn name(self, settings: &Settings) -> &str {
        match self {
            Self::Provider(i) => crate::agents::PROVIDERS[i].name,
            Self::Profile(i) => &settings.agents[i].name,
        }
    }

    fn logo(self, settings: &Settings) -> Logo {
        match self {
            Self::Provider(i) => crate::agents::PROVIDERS[i].logo,
            Self::Profile(i) => crate::agents::logo_for(&settings.agents[i].command),
        }
    }

    fn command(self, settings: &Settings) -> String {
        match self {
            Self::Provider(i) => crate::agents::PROVIDERS[i].command.into(),
            Self::Profile(i) => settings.agents[i].command.clone(),
        }
    }

    /// Si por defecto el proyecto nace en un git worktree y una rama nueva: cuando el repo ya tiene
    /// una pestaña abierta (`busy`) para no pisarla, o cuando el perfil lo pide.
    fn worktree(self, settings: &Settings, busy: bool) -> bool {
        match self {
            Self::Provider(_) => busy,
            Self::Profile(i) => busy || settings.agents[i].worktree,
        }
    }
}

/// El lugar de una pestaña dentro del grupo de su repo, en el orden en que van: primero los tres
/// espacios reservados del proyecto (siempre en este orden, se hayan abierto cuando sea), después
/// los agentes y al final las terminales del repo (así van en su cuadro, en el sidebar).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Slot {
    /// El mapa de archivos del repo entero.
    FileGraph,
    Graph,
    Orchestrate,
    /// Una pestaña de agente: con `agent`/`agent_run` o en un worktree.
    Agent,
    /// Una terminal del repo (o cualquier otra pestaña que no sea de un agente).
    Terminal,
}

/// El orden en que la barra lateral muestra las pestañas, dado el repo de cada una: los repos en el
/// orden en que aparecen y, al final, las terminales sueltas. Dentro de un grupo, por su `Slot` y,
/// en el mismo, por orden de apertura. `parents[i]`: el índice de la pestaña de la que cuelga
/// `i`; cada hija va justo después de su padre, en el orden en que se abrieron.
fn grouped_order(
    repos: &[Option<&PathBuf>],
    slots: &[Slot],
    parents: &[Option<usize>],
) -> Vec<usize> {
    let parent = |i: usize| parents.get(i).copied().flatten();
    let mut firsts: Vec<&PathBuf> = Vec::new();
    for r in repos.iter().flatten() {
        if !firsts.contains(r) {
            firsts.push(r);
        }
    }
    let mut order: Vec<usize> = (0..repos.len()).filter(|&i| parent(i).is_none()).collect();
    // Estable: dentro de un repo se conserva el orden en que se abrieron.
    order.sort_by_key(|&i| {
        let group = repos[i]
            .and_then(|r| firsts.iter().position(|x| *x == r))
            .unwrap_or(usize::MAX);
        (group, slots.get(i).copied().unwrap_or(Slot::Terminal))
    });
    let children = |p: usize| (0..repos.len()).filter(move |&i| parent(i) == Some(p));
    order
        .into_iter()
        .flat_map(|p| std::iter::once(p).chain(children(p)))
        .collect()
}

/// El logo de una pestaña; None si es una terminal sin agente. Manda lo que está corriendo en
/// el panel con foco (`running`, por si abriste el agente a mano); si no es un agente conocido,
/// el comando con que Orion abrió la pestaña (`launched`; genérico si no lo reconoce). Lo último,
/// que el título sea el nombre de un agente: al limpiar la pantalla se pierden los bloques.
fn agent_logo(running: Option<&str>, launched: Option<&str>, title: &str) -> Option<Logo> {
    let known = |command| crate::agents::provider_for(command).map(|p| p.logo);
    let titled = || {
        let name = plain_title(title);
        let mut providers = crate::agents::PROVIDERS.iter();
        providers.find(|p| p.name == name).map(|p| p.logo)
    };
    running
        .and_then(known)
        .or_else(|| launched.map(crate::agents::logo_for))
        .or_else(titled)
}

/// El título sin el símbolo de estado que algunos agentes ponen delante (el "✳" de Claude Code
/// o un indicador giratorio): junto al logo sería un segundo ícono.
fn plain_title(title: &str) -> &str {
    let glyph = |c: char| {
        // Los símbolos que ponen delante, incluidos los que giran (Claude Code, Codex).
        "✳✢✶✻✽∗·✦◇◐◓◑◒◴◷◶◵◰◳◲◱\u{fe0f}".contains(c) || ('\u{2800}'..='\u{28ff}').contains(&c)
    };
    let rest = title.trim_start_matches(glyph).trim_start();
    if rest.is_empty() { title } else { rest }
}

/// El nombre que escribió la persona, sin espacios de sobra; None si quedó vacío (= volver al
/// título automático).
fn custom_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Lo que dice la primera línea de la fila: el nombre personalizado, si hay, o el automático.
fn row_title(custom: Option<&str>, auto: String) -> String {
    custom.map_or(auto, str::to_string)
}

/// Lo que dice la fila de una pestaña: el agente y la carpeta, salvo que el título ya nombre al agente
/// (varios agentes ponen su nombre de título de la terminal).
fn tab_label(agent: Option<&str>, title: &str) -> String {
    match agent {
        Some(a) if !title.to_lowercase().contains(&a.to_lowercase()) => format!("{a} · {title}"),
        _ => title.to_string(),
    }
}

/// La carpeta en que hay que volver a buscar el repo de una pestaña, si hace falta: las
/// terminales sueltas siguen su cwd, y solo cuando cambió desde la última vez (`checked`), para
/// no llamar a git cada frame. Un worktree tiene repo fijo (el suyo no es el repo, es su rama),
/// y un agente también, salvo que todavía no tenga ninguno (`known`): se abrió desde una pestaña
/// que aún no decía en qué carpeta estaba, y sin esto quedaría fuera del grupo de su repo para
/// siempre.
fn repo_to_check<'a>(
    worktree: bool,
    agent: bool,
    known: bool,
    cwd: Option<&'a std::path::Path>,
    checked: Option<&std::path::Path>,
) -> Option<&'a std::path::Path> {
    let fixed = worktree || (agent && known);
    cwd.filter(|&c| !fixed && checked != Some(c))
}

/// Una ruta en una forma que sirva para compararla (git usa `/`, Windows `\`, y no distingue mayúsculas).
fn same_path_key(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// El nombre de la carpeta (o la ruta entera si no tiene).
fn folder_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into(),
    )
}

impl Orion {
    /// Prepara la app cuando egui ya creó la ventana: la fuente y la primera pestaña.
    pub(crate) fn new(
        cc: &eframe::CreationContext<'_>,
        settings: Settings,
        config_error: Option<String>,
        grid: (u16, u16),
    ) -> Result<Self, Error> {
        crate::renderer::note_adapter(cc);
        // La grilla en la GPU solo existe sobre wgpu: con OpenGL no hay `wgpu_render_state` y
        // queda egui. `ORION_GRID` la cambia sin tocar config.toml, para comparar las dos.
        if let Some(render_state) = &cc.wgpu_render_state {
            // Los mismos valores que `NativeOptions` (los de eframe por defecto, ver `main`):
            // si no coinciden, la grilla no se vería igual que el resto de egui.
            let options = render::gpu::Options {
                dithering: true,
                system_fonts: true,
            };
            if let Err(error) = render::gpu::install(render_state, options) {
                eprintln!("orion: la grilla en la GPU no arrancó ({error}); se dibuja con egui");
            }
        }
        let forced = std::env::var("ORION_GRID").ok();
        let grid_renderer = (forced.as_deref().and_then(crate::renderer::find_grid))
            .or_else(|| crate::renderer::find_grid(&settings.grid))
            .unwrap_or(crate::renderer::Grid::Auto);
        crate::renderer::set_grid(grid_renderer);
        apply_font(&cc.egui_ctx, &settings.font.family);
        menu::apply_theme(&cc.egui_ctx, &settings);
        motion::install(&cc.egui_ctx);
        // Sobre la escala de Windows, que eframe ya respeta (pixels_per_point = sistema × zoom).
        cc.egui_ctx.set_zoom_factor(settings.ui_scale);
        // Real OS windows for child viewports (settings), not popups trapped in the terminal.
        cc.egui_ctx.set_embed_viewports(false);
        crate::orchestrator::preload(&settings);
        let mut orion = Self {
            // Start on the empty home; the first terminal opens from a shortcut or the sidebar.
            tabs: Vec::new(),
            frame_stats: frame_stats::FrameStats::from_env(),
            active: 0,
            view: None,
            stash: None,
            shown: 0,
            view_rects: Vec::new(),
            drag_count: 0,
            dragging: false,
            drop_last: None,
            orchestrate: orchestrate::Orchestrators::restore(&settings),
            settings,
            menu: SettingsMenu::default(),
            palette: Palette::default(),
            usage: Default::default(),
            project: Default::default(),
            review: None,
            saved: project::load_saved(),
            focused: true,
            sidebar_hidden: false,
            sidebar_shown: 1.0,
            toast: None,
            cleaning: None,
            graph_cache_job: None,
            closing: mpsc::channel(),
            output_turn: 0,
            worktree_jobs: Vec::new(),
            close_ask: None,
            quit_confirmed: false,
            window_title: String::new(),
            config_modified: config_modified(),
            config_checked: Instant::now(),
            config_error,
            perf: None,
            window: crate::backdrop::Window::of(cc),
            window_size: None,
            gdi_recheck: None,
            window_state: load_window(),
            window_unsaved: None,
            updater: Updater::new(),
            update_asked: false,
            default_grid: grid,
            session: restore::Saver::new(),
            #[cfg(target_os = "macos")]
            mac_menu: macmenu::MacMenu::install(&cc.egui_ctx),
        };
        orion.apply_window_look();
        orion.restore_session(&cc.egui_ctx);
        if orion.orchestrate.paused() {
            orion.show_toast(t(
                "Quedó un plan sin terminar: ábrelo en Orquestar tarea con agentes",
            ));
        }
        if let Some(note) = orion.orchestrate.take_unread_note() {
            orion.show_toast(note);
        }
        // Después de los otros avisos: es el que más importa.
        if let Some(e) = &orion.config_error {
            let text = tf(
                "Error en config.toml, {error}. Se usan los valores por defecto y no se guarda nada encima hasta que lo arregles (se vuelve a leer solo).",
                &[("error", &e.to_string())],
            );
            orion.show_toast(text);
        }
        // Al abrir, revisar si hay una versión nueva. En debug (`cargo run`) no: sería la del .exe de desarrollo.
        if orion.settings.check_updates && !cfg!(debug_assertions) {
            orion.updater.check(&cc.egui_ctx);
        }
        Ok(orion)
    }

    /// Los índices de `tabs` en el orden en que los muestra la barra lateral (y en que se navega).
    fn tab_order(&self) -> Vec<usize> {
        let repos: Vec<Option<&PathBuf>> = self.tabs.iter().map(|t| t.repo.as_ref()).collect();
        let slots: Vec<Slot> = self.tabs.iter().map(Tab::slot).collect();
        let parents: Vec<Option<usize>> = (0..self.tabs.len()).map(|i| self.parent_of(i)).collect();
        grouped_order(&repos, &slots, &parents)
    }

    /// El índice de la pestaña de la que cuelga la `i`, si sigue abierta. Solo un nivel: si el
    /// padre cuelga a su vez de otra, la `i` se muestra suelta (así ninguna queda fuera del orden).
    fn parent_of(&self, i: usize) -> Option<usize> {
        let id = self.tabs.get(i)?.parent?;
        let p = self.tabs.iter().position(|t| t.id == id)?;
        (p != i && self.tabs[p].parent.is_none()).then_some(p)
    }

    /// La pestaña `by` lugares después de la activa, en el orden de la barra (con vuelta).
    fn tab_step(&self, by: isize) -> usize {
        let order = self.tab_order();
        if order.is_empty() {
            return 0;
        }
        let at = order.iter().position(|&i| i == self.active).unwrap_or(0) as isize;
        order[(at + by).rem_euclid(order.len() as isize) as usize]
    }

    /// El tema que sigue al actual (menú de Mac).
    #[cfg(target_os = "macos")]
    fn next_theme(&self) -> usize {
        let current = crate::colors::find_theme(&self.settings.theme).unwrap_or(0);
        (current + 1) % crate::colors::THEMES.len()
    }

    /// Mac: lo elegido en la barra de menú del sistema. El `bool` es Configuración, que abre o
    /// cierra la ventana como Cmd+, (macOS se queda con esa tecla para el menú).
    #[cfg(target_os = "macos")]
    fn menu_bar(&mut self, ctx: &egui::Context) -> (Option<Action>, bool) {
        use macmenu::Command;
        // El menú se arma una vez: si cambió el idioma, se arma de nuevo con los textos nuevos.
        if self.mac_menu.stale() {
            self.mac_menu = macmenu::MacMenu::install(ctx);
        }
        let Some(command) = self.mac_menu.next() else {
            return (None, false);
        };
        ctx.request_repaint(); // por si hay otro comando en la cola
        let action = match command {
            Command::Settings => return (None, true),
            Command::Quit => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return (None, false);
            }
            Command::CheckUpdates => Action::CheckUpdates,
            Command::NewTab => Action::NewTab(None),
            Command::NewProject => Action::NewProject,
            Command::SplitRight => Action::Split(true),
            Command::SplitDown => Action::Split(false),
            Command::ClosePane => Action::ClosePane,
            Command::Palette => Action::Palette,
            Command::ToggleSidebar => Action::ToggleSidebar,
            Command::NextTheme => Action::Theme(self.next_theme()),
            Command::FontBigger => Action::FontSize(1.0),
            Command::FontSmaller => Action::FontSize(-1.0),
        };
        (Some(action), false)
    }

    /// Fuera de Mac no hay barra de menú del sistema: todo está en la ventana.
    #[cfg(not(target_os = "macos"))]
    fn menu_bar(&mut self, _ctx: &egui::Context) -> (Option<Action>, bool) {
        (None, false)
    }

    /// El panel con foco de la pestaña activa; None en el inicio o en una pestaña Grafo.
    fn session(&mut self) -> Option<&mut Session> {
        self.tabs.get_mut(self.active)?.focused_mut()
    }

    fn show_toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    /// Abre una pestaña nueva del mismo tamaño que la actual, y la deja activa.
    /// `kind`: qué shell (índice en `pty::SHELLS`); None = la de config.toml.
    /// `cwd`: dónde arranca la shell; None = la carpeta de Orion (el home, si se abrió desde el menú).
    fn new_tab(&mut self, ctx: &egui::Context, kind: Option<usize>, cwd: Option<&std::path::Path>) {
        self.new_tab_in(ctx, kind, cwd);
    }

    /// Igual que `new_tab`, pero devuelve el índice de la pestaña creada (para configurarla o
    /// escribirle un comando).
    fn new_tab_in(
        &mut self,
        ctx: &egui::Context,
        kind: Option<usize>,
        cwd: Option<&std::path::Path>,
    ) -> Option<usize> {
        let grid = self
            .tabs
            .get(self.active)
            .and_then(|t| t.focused())
            .map(|s| s.grid)
            .unwrap_or(self.default_grid);
        let kind = kind.unwrap_or_else(|| default_shell(&self.settings));
        match Session::new_in(ctx, grid, kind, cwd) {
            Ok(mut session) => {
                session.cwd = cwd.map(PathBuf::from);
                self.tabs.push(Tab::new(session));
                self.active = self.tabs.len() - 1;
                Some(self.active)
            }
            Err(e) => {
                self.show_toast(tf(
                    "No pude abrir otra pestaña: {error}",
                    &[("error", &e.to_string())],
                ));
                None
            }
        }
    }

    /// Pestaña nueva que lanza un agente: en la carpeta actual o, si el perfil lo pide, en un worktree nuevo.
    fn open_agent(&mut self, ctx: &egui::Context, index: usize) {
        let Some(agent) = self.settings.agents.get(index).cloned() else {
            return;
        };
        let cwd = self
            .tabs
            .get(self.active)
            .and_then(|t| t.focused()?.cwd.clone());
        self.launch_agent(ctx, cwd, &agent.name, agent.worktree, |_| {
            agent.command.clone()
        });
    }

    /// Pestaña nueva con un agente de `agents::PROVIDERS`, en la carpeta actual.
    fn open_provider(&mut self, ctx: &egui::Context, index: usize) {
        let Some(provider) = crate::agents::PROVIDERS.get(index) else {
            return;
        };
        let cwd = self
            .tabs
            .get(self.active)
            .and_then(|t| t.focused()?.cwd.clone());
        self.launch_agent(ctx, cwd, provider.name, false, |_| {
            provider.command.to_string()
        });
    }

    /// Pestaña nueva que corre `command` (armado para su shell) en `cwd` o, con `worktree`, en un
    /// worktree nuevo de ese repo. Devuelve false si no se pudo (y ya avisó por qué).
    fn launch_agent(
        &mut self,
        ctx: &egui::Context,
        cwd: Option<PathBuf>,
        name: &str,
        worktree: bool,
        command: impl Fn(&crate::pty::ShellKind) -> String,
    ) -> bool {
        let repo = cwd
            .as_deref()
            .and_then(|d| crate::agents::repo_root(d).ok());
        // El worktree se crea en un hilo (`git worktree add` y copiar lo de `.worktreeinclude`
        // tardan): la pestaña se abre ya en el repo y el agente se escribe cuando esté listo.
        let pending = match (worktree, &cwd, &repo) {
            (false, ..) => None,
            (true, Some(cwd), Some(_)) => {
                let (tx, rx) = mpsc::channel();
                let (cwd, name, ctx) = (cwd.clone(), name.to_string(), ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(crate::agents::create_worktree(&cwd, &name, None));
                    ctx.request_repaint();
                });
                Some(rx)
            }
            (true, ..) => {
                let tip = t("abre el agente desde una pestaña de PowerShell dentro del repo");
                self.show_toast(tf(
                    "No sé en qué repo estás: {consejo}",
                    &[("consejo", tip)],
                ));
                return false;
            }
        };
        // La shell arranca ya en la carpeta, no en el home esperando un `cd`: con worktree ese
        // `cd` llega recién cuando el hilo termina (y nunca si falla), y mientras tanto la pestaña
        // quedaba en la carpeta por defecto (#122). Con varios agentes siempre hay worktree.
        let start = cwd.as_deref().filter(|d| d.is_dir());
        // Si no se pudo arrancar ahí (no existe), se escribe el `cd` y la shell dice por qué falla.
        let dir = cwd.clone().filter(|_| start.is_none());
        let tabs = self.tabs.len();
        self.new_tab(ctx, None, start);
        if self.tabs.len() == tabs {
            return false;
        }
        let tab = &mut self.tabs[self.active];
        tab.repo = repo;
        let Some(session) = tab.focused_mut() else {
            return false; // `new_tab` siempre abre una terminal
        };
        let shell = &crate::pty::SHELLS[session.kind];
        // Claude Code con un id propio: así se puede retomar si Orion se cierra.
        let command = crate::agents::with_session_id(&command(shell));
        if let Some(rx) = pending {
            let job = WorktreeJob {
                pane: session.id,
                rx,
                name: name.to_string(),
                command,
            };
            self.worktree_jobs.push(job);
            return true;
        }
        let input = crate::agents::launch_input(shell, dir.as_deref(), &command);
        session.write(input.as_bytes());
        // Una terminal sola (sin comando) no es un agente. Si hubo que escribir un `cd`, el agente
        // es el segundo comando.
        let agent = !command.is_empty();
        if agent {
            session.agent = Some(AgentWatch::new(usize::from(dir.is_some())));
        }
        tab.agent = agent.then(|| name.to_string());
        tab.agent_command = agent.then_some(command);
        tab.started = agent.then(Instant::now);
        tab.agent_run = agent.then_some(tab.focus);
        true
    }

    /// Una terminal libre más en el worktree de la pestaña `i`, colgada del agente: si `i` es una
    /// terminal colgada, de su mismo padre. No escribe ningún comando (el de `.orion/run` es solo
    /// de «Probar»), así que cada una arranca limpia en esa carpeta.
    fn new_worktree_terminal(&mut self, ctx: &egui::Context, i: usize) {
        let Some(tab) = self.tabs.get(i) else {
            return;
        };
        let (Some(repo), Some(worktree)) = (tab.repo.clone(), tab.worktree.clone()) else {
            return;
        };
        let (branch, own_parent, id) = (tab.branch.clone(), tab.parent, tab.id);
        // Una hija cuyo padre ya se cerró no tiene a quién colgar: queda suelta, como ella.
        let parent = match self.parent_of(i) {
            Some(p) => Some(self.tabs[p].id),
            None if own_parent.is_none() => Some(id),
            None => None,
        };
        if let Some(new) = self.new_tab_in(ctx, None, Some(&worktree)) {
            let tab = &mut self.tabs[new];
            tab.repo = Some(repo);
            tab.worktree = Some(worktree);
            tab.branch = branch;
            tab.parent = parent;
        }
    }

    /// Los worktrees que terminaron de crearse: su pestaña entra y lanza el agente. Si falló, la
    /// pestaña queda como una terminal en el repo y se avisa.
    fn finish_worktrees(&mut self) {
        let mut i = 0;
        while i < self.worktree_jobs.len() {
            let result = match self.worktree_jobs[i].rx.try_recv() {
                Err(TryRecvError::Empty) => {
                    i += 1;
                    continue;
                }
                Ok(result) => result,
                Err(TryRecvError::Disconnected) => Err(t("se cortó al crearlo").into()),
            };
            let job = self.worktree_jobs.swap_remove(i);
            let path = match result {
                Ok(path) => path,
                Err(e) => {
                    self.show_toast(tf(
                        "No pude crear el worktree: {error}",
                        &[("error", &e.to_string())],
                    ));
                    continue;
                }
            };
            let found = (self.tabs.iter_mut())
                .find(|t| t.panes().is_some_and(|p| p.get(job.pane).is_some()));
            let Some(tab) = found else {
                continue; // cerraste la pestaña mientras tanto; el worktree queda para «Limpiar»
            };
            let Some(session) = tab.panes_mut().and_then(|p| p.get_mut(job.pane)) else {
                continue;
            };
            let shell = &crate::pty::SHELLS[session.kind];
            let input = crate::agents::launch_input(shell, Some(&path), &job.command);
            session.write(input.as_bytes());
            let agent = !job.command.is_empty();
            if agent {
                session.agent = Some(AgentWatch::new(1)); // antes va el `cd`
            }
            tab.agent = agent.then_some(job.name);
            tab.agent_command = agent.then_some(job.command);
            tab.branch = crate::agents::worktree_branch(&path);
            tab.worktree = Some(path);
            tab.started = agent.then(Instant::now);
            tab.agent_run = agent.then_some(job.pane);
        }
    }

    /// Si ya hay una pestaña abierta en ese repo.
    fn repo_busy(&self, repo: &std::path::Path) -> bool {
        self.tabs.iter().any(|t| t.repo.as_deref() == Some(repo))
    }

    /// Los agentes detectados, sin los que el usuario ya definió como `[[agent]]` (mismo comando).
    fn providers(&self) -> Vec<usize> {
        let defined = |cmd: &str| self.settings.agents.iter().any(|a| a.command == cmd);
        crate::agents::installed()
            .iter()
            .copied()
            .filter(|&i| !defined(crate::agents::PROVIDERS[i].command))
            .collect()
    }

    /// Los agentes detectados pero con la instalación rota, y la ruta que falta (solo para el menú).
    fn broken_providers(&self) -> Vec<(usize, PathBuf)> {
        let defined = |cmd: &str| self.settings.agents.iter().any(|a| a.command == cmd);
        let mut broken = crate::agents::broken();
        broken.retain(|(i, _)| !defined(crate::agents::PROVIDERS[*i].command));
        broken
    }

    /// Los agentes que se pueden elegir para un proyecto, en el orden del menú.
    fn agent_choices(&self) -> Vec<AgentChoice> {
        let mut choices: Vec<AgentChoice> = self
            .providers()
            .into_iter()
            .map(AgentChoice::Provider)
            .collect();
        choices.extend((0..self.settings.agents.len()).map(AgentChoice::Profile));
        choices
    }

    /// El logo del agente de un proyecto guardado, que solo recuerda su nombre. None si ese
    /// agente ya no está ni en `PROVIDERS` ni en config.toml.
    fn saved_logo(&self, agent: &str) -> Option<Logo> {
        let profile = self.settings.agents.iter().find(|a| a.name == agent);
        profile
            .map(|a| crate::agents::logo_for(&a.command))
            .or_else(|| {
                let mut providers = crate::agents::PROVIDERS.iter();
                providers.find(|p| p.name == agent).map(|p| p.logo)
            })
    }

    /// Abre la ventana de "Nuevo proyecto", empezando en el repo de la pestaña actual si lo hay.
    fn open_project(&mut self) {
        let choices = self.agent_choices();
        self.project.open = true;
        self.project.error = None;
        // La carpeta de la vez anterior, o el repo de la pestaña actual; se vuelve a mirar si es repo.
        let cwd = self.session().and_then(|s| s.cwd.clone());
        let dir = self
            .project
            .dir
            .clone()
            .or(cwd.filter(|c| crate::agents::repo_root(c).is_ok()));
        if let Some(dir) = dir {
            self.project.set_dir(dir);
        }
        // Marcado de entrada: el agente que usaste por última vez si sigue disponible; si no, el primero.
        let last = self.saved.first().map(|s| s.agent.as_str());
        let name_of = |c: &AgentChoice| c.name(&self.settings).to_string();
        let pick = choices
            .iter()
            .find(|c| Some(c.name(&self.settings)) == last)
            .or(choices.first());
        self.project.picked = pick.map(name_of).into_iter().collect();
        self.refresh_worktree();
    }

    /// Abre una pestaña de proyecto: el agente `choice` en `dir`, o en un worktree nuevo.
    fn launch_project(
        &mut self,
        ctx: &egui::Context,
        dir: PathBuf,
        choice: AgentChoice,
        worktree: bool,
    ) {
        let name = choice.name(&self.settings).to_string();
        let command = choice.command(&self.settings);
        // La ventana se cierra solo si salió bien; si no, sigue abierta para corregir.
        if self.launch_agent(ctx, Some(dir.clone()), &name, worktree, move |_| {
            command.clone()
        }) {
            self.project.open = false;
            self.project.error = None;
            // Una carpeta que no es repo hace de proyecto igual: la pestaña se agrupa bajo ella.
            let tab = &mut self.tabs[self.active];
            let dir = tab.repo.get_or_insert(dir).clone();
            project::Saved::upsert(
                &mut self.saved,
                project::Saved {
                    dir,
                    agent: name,
                    worktree,
                },
            );
            project::save_saved(&self.saved);
        } else {
            self.project.error = Some(t("No se pudo abrir el proyecto (ver el aviso).").into());
        }
    }

    /// Reabre un proyecto guardado: su repo con el mismo agente y worktree.
    fn open_saved(&mut self, ctx: &egui::Context, index: usize) {
        let Some(saved) = self.saved.get(index).cloned() else {
            return;
        };
        let choice = self
            .agent_choices()
            .into_iter()
            .find(|c| c.name(&self.settings) == saved.agent);
        match choice {
            _ if !saved.dir.is_dir() => self.show_toast(t("La carpeta del proyecto ya no existe")),
            None => self.show_toast(tf(
                "El agente {agente} ya no está disponible",
                &[("agente", saved.agent.as_str())],
            )),
            Some(choice) => self.launch_project(ctx, saved.dir, choice, saved.worktree),
        }
    }

    /// Borra los worktrees `orion/…` de los repos conocidos que ninguna pestaña usa. Los que tienen
    /// cambios sin guardar se dejan; la rama solo se borra si su trabajo ya está en la rama actual.
    fn clean_worktrees(&mut self, ctx: &egui::Context) {
        if self.cleaning.is_some() {
            return;
        }
        // Un worktree a medio crear todavía no está en ninguna pestaña (lo pone `finish_worktrees`)
        // y, recién creado, parece vacío e integrado: se borraría con el agente por entrar.
        if self.creating_worktrees() {
            return self.show_toast(t(
                "Hay worktrees creándose: limpia cuando terminen de arrancar los agentes",
            ));
        }
        let mut repos: Vec<PathBuf> = self.saved.iter().map(|s| s.dir.clone()).collect();
        repos.extend(self.tabs.iter().filter_map(|t| t.repo.clone()));
        repos.sort();
        repos.dedup();
        let in_use: Vec<String> = (self.worktrees_in_use().iter())
            .map(|p| same_path_key(p))
            .collect();
        // En su hilo: son varios git por worktree y borrar carpetas; con muchos, la ventana se congelaba.
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let (mut removed, mut kept) = (0, 0);
            for repo in &repos {
                for (path, branch) in crate::agents::orion_worktrees(repo) {
                    if in_use.contains(&same_path_key(&path)) {
                        continue;
                    }
                    match crate::agents::remove_worktree(repo, &path, &branch) {
                        Ok(_) => removed += 1,
                        Err(_) => kept += 1,
                    }
                }
            }
            let kept = if kept > 0 {
                tf(
                    " ({n} con cambios sin guardar, se dejaron)",
                    &[("n", &kept.to_string())],
                )
            } else {
                String::new()
            };
            let _ = tx.send(tf(
                "Worktrees limpiados: {quitados}{detalle}",
                &[("quitados", &removed.to_string()), ("detalle", &kept)],
            ));
            ctx.request_repaint();
        });
        self.cleaning = Some(rx);
        self.show_toast(t("Limpiando worktrees…"));
    }

    /// Los worktrees donde una pestaña tiene una shell: ni «Limpiar worktrees» ni el Grafo los borran.
    fn worktrees_in_use(&self) -> Vec<PathBuf> {
        self.tabs
            .iter()
            .filter_map(|t| t.worktree.clone())
            .collect()
    }

    /// Si hay un worktree creándose en un hilo, que todavía no es de ninguna pestaña: el de un
    /// agente que se abrió con worktree, o el de una subtarea del orquestador que arranca.
    fn creating_worktrees(&self) -> bool {
        !self.worktree_jobs.is_empty() || self.orchestrate.starting()
    }

    /// Pone al día `AGENTS.md` en el repo de la pestaña `i`: la estructura entre los marcadores y
    /// los punteros de los agentes instalados que buscan otro nombre. Lo demás del archivo no se
    /// toca, y el resultado queda sin commitear: se revisa en la pestaña Grafo como cualquier cambio.
    fn update_map(&mut self, i: usize) {
        let Some(repo) = self.tabs.get(i).and_then(|t| t.repo.clone()) else {
            return self.show_toast(t("Esta pestaña no está en un repo"));
        };
        match crate::project_map::update(&repo) {
            Ok(summary) => self.show_toast(summary.text()),
            Err(e) => self.show_toast(tf(
                "No pude actualizar el mapa: {error}",
                &[("error", &e.to_string())],
            )),
        }
    }

    /// Cierra una pestaña (y las shells de todos sus paneles). Si era la última, queda el inicio vacío.
    /// La fila se va en este frame; matar las shells y revisar el worktree (hasta 1 s por shell y
    /// varios git) corre en un hilo que avisa por `closing`.
    /// ponytail: si Orion se cierra antes de que el hilo termine, un worktree vacío queda en disco;
    /// lo borra «Limpiar worktrees».
    fn close_tab(&mut self, ctx: &egui::Context, index: usize) {
        let (worktree, repo, shells) = self.detach_tab(ctx, index);
        // Otra terminal sigue en ese worktree (un split): ni se borra ni hay nada que avisar.
        let shared = |path: &std::path::Path| {
            let key = same_path_key(path);
            (self.tabs.iter())
                .any(|t| t.worktree.as_deref().map(same_path_key) == Some(key.clone()))
        };
        let worktree = worktree.filter(|path| !shared(path)).zip(repo);
        let tx = self.closing.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            kill_shells(shells);
            if let Some(text) = worktree.and_then(|(path, repo)| drop_empty_worktree(&repo, &path))
            {
                let _ = tx.send(text);
                ctx.request_repaint();
            }
        });
    }

    /// Quita una pestaña, mata sus shells y espera a que salgan. No toca su worktree ni avisa.
    /// ponytail: espera en el hilo de la ventana (hasta 1 s por shell) porque quien la llama borra
    /// el worktree justo después y en Windows la shell viva bloquea la carpeta. Si molesta, mover
    /// también ese borrado a un hilo, como `close_tab`.
    fn remove_tab(&mut self, ctx: &egui::Context, index: usize) {
        let (.., shells) = self.detach_tab(ctx, index);
        kill_shells(shells);
    }

    /// Saca una pestaña de la lista y devuelve su worktree, su repo y sus shells, todavía vivas
    /// (ver `kill_shells`).
    fn detach_tab(
        &mut self,
        ctx: &egui::Context,
        index: usize,
    ) -> (Option<PathBuf>, Option<PathBuf>, Vec<Dying>) {
        let tab = self.tabs.remove(index);
        let shells = match tab.content {
            Content::Terminal(panes) => (panes.into_leaves().into_iter())
                .map(|session| (session.shell.master, session.shell.child))
                .collect(),
            Content::Orchestrate(dir) => {
                self.orchestrate.closed(&dir);
                Vec::new()
            }
            Content::Graph(_) | Content::FileGraph(_) => Vec::new(),
        };
        if self.tabs.is_empty() {
            self.active = 0;
            if self.window_title != "Orion" {
                ctx.send_viewport_cmd(egui::ViewportCommand::Title("Orion".into()));
                self.window_title = "Orion".into();
            }
        } else {
            self.active = active_after_close(self.active, index, self.tabs.len());
        }
        (tab.worktree, tab.repo, shells)
    }

    /// Enfoca la pestaña Grafo del repo de la pestaña `i`, o abre una (queda activa: así carga).
    fn open_graph(&mut self, i: usize) {
        if let Some(repo) = self.tabs.get(i).and_then(|t| t.repo.clone()) {
            self.open_repo_graph(repo);
        }
    }

    /// Abre (o enfoca, si ya está) la pestaña Grafo de ese repo.
    fn open_repo_graph(&mut self, repo: PathBuf) {
        let graph =
            |t: &Tab| matches!(t.content, Content::Graph(_)) && t.repo == Some(repo.clone());
        self.active = match self.tabs.iter().position(graph) {
            Some(open) => open,
            None => {
                self.tabs.push(Tab::graph(repo));
                self.tabs.len() - 1
            }
        };
    }

    /// Resuelve la carpeta objetivo de una pestaña para el mapa de archivos y su caché.
    fn tab_folder(&self, i: usize) -> Option<PathBuf> {
        let tab = self.tabs.get(i)?;
        tab.worktree
            .clone()
            .or_else(|| tab.repo.clone())
            .or_else(|| tab.focused().and_then(|s| s.cwd.clone()))
            .or_else(|| match &tab.content {
                Content::FileGraph(fg) => Some(fg.root().to_path_buf()),
                _ => None,
            })
    }

    /// Abre (o enfoca, si ya está) la pestaña con el mapa de archivos de la pestaña `i`.
    fn open_file_graph(&mut self, i: usize) {
        let Some(tab) = self.tabs.get(i) else {
            return;
        };
        let repo = tab.repo.clone();
        let Some(target) = self.tab_folder(i) else {
            self.show_toast(t("No sé en qué carpeta estás"));
            return;
        };
        self.open_file_graph_at(target, repo);
    }

    /// Enfoca la pestaña con el mapa de archivos de `target`, o abre una.
    fn open_file_graph_at(&mut self, target: PathBuf, repo: Option<PathBuf>) {
        let target_key = same_path_key(&target);
        let existing = self.tabs.iter().position(|t| match &t.content {
            Content::FileGraph(fg) => same_path_key(fg.root()) == target_key,
            _ => false,
        });
        self.active = match existing {
            Some(open) => open,
            None => {
                self.tabs.push(Tab::file_graph(target, repo));
                self.tabs.len() - 1
            }
        };
    }

    /// Actualiza desde cero el caché de dependencias de la carpeta/repo de la pestaña `i`.
    fn refresh_graph_cache(&mut self, ctx: &egui::Context, i: usize) {
        if self.graph_cache_job.is_some() {
            return;
        }
        let Some(target) = self.tab_folder(i) else {
            self.show_toast(t("No sé en qué carpeta estás"));
            return;
        };
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let msg = match crate::file_graph::load_fresh(&target) {
                Ok(loaded) => tf(
                    "Caché actualizado: {n} archivos · {m} vínculos",
                    &[
                        ("n", &loaded.graph.nodes.len().to_string()),
                        ("m", &loaded.graph.edges.len().to_string()),
                    ],
                ),
                Err(e) => tf(
                    "No pude actualizar el caché de dependencias: {error}",
                    &[("error", &e)],
                ),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
        self.graph_cache_job = Some(rx);
        self.show_toast(t("Actualizando caché de dependencias…"));
    }

    /// Elimina del caché centralizado los grafos de carpetas que ya no existen en disco.
    fn prune_graph_caches(&mut self) {
        let msg = match crate::file_graph::prune_missing() {
            Ok(0) => t("No había cachés de grafos obsoletos").to_string(),
            Ok(1) => t("Se eliminó 1 caché de grafo obsoleto").to_string(),
            Ok(n) => tf(
                "Se eliminaron {n} cachés de grafos obsoletos",
                &[("n", &n.to_string())],
            ),
            Err(e) => tf(
                "No pude limpiar los cachés de grafos: {error}",
                &[("error", &e)],
            ),
        };
        self.show_toast(msg);
    }

    /// Abre "Ver cambios" para la pestaña `i` (que tiene worktree).
    fn open_review(&mut self, i: usize) {
        let Some(tab) = self.tabs.get(i) else { return };
        let (Some(repo), Some(worktree)) = (&tab.repo, &tab.worktree) else {
            return;
        };
        match review::Review::load(repo, worktree.clone()) {
            Ok(review) => self.review = Some(review),
            Err(e) => self.show_toast(tf(
                "No pude leer los cambios: {error}",
                &[("error", &e.to_string())],
            )),
        }
    }

    /// Fusiona la rama de la pestaña `i` en la rama del repo principal y avisa el resultado.
    /// ponytail: git en el hilo de la ventana (tarda poco).
    fn merge_tab(&mut self, i: usize) {
        let Some(tab) = self.tabs.get(i) else { return };
        let (Some(repo), Some(worktree)) = (&tab.repo, &tab.worktree) else {
            return;
        };
        let result = crate::agents::current_branch(worktree).and_then(|branch| {
            let into = crate::agents::current_branch(repo)?;
            crate::agents::merge_branch(repo, &branch).map(|_| {
                tf(
                    "{rama} fusionada en {destino}",
                    &[("rama", &branch), ("destino", &into)],
                )
            })
        });
        self.review = None;
        self.show_toast(
            result.unwrap_or_else(|e| tf("No se fusionó: {error}", &[("error", &e.to_string())])),
        );
    }

    /// Borra el worktree y la rama de la pestaña `i` y la cierra. La confirmación ya la dio la ventana.
    /// ponytail: git en el hilo de la ventana (tarda poco).
    fn discard_tab(&mut self, ctx: &egui::Context, i: usize) {
        let Some(tab) = self.tabs.get_mut(i) else {
            return;
        };
        let (Some(repo), Some(worktree)) = (tab.repo.clone(), tab.worktree.take()) else {
            return;
        };
        let branch = crate::agents::current_branch(&worktree);
        // Primero se cierran las shells (en Windows bloquean la carpeta): la de la pestaña y las
        // de los splits que abriste en el mismo worktree. Sin el aviso de worktree.
        self.remove_tab(ctx, i);
        let key = same_path_key(&worktree);
        let inside = |t: &Tab| t.worktree.as_deref().map(same_path_key) == Some(key.clone());
        while let Some(n) = self.tabs.iter().position(inside) {
            self.remove_tab(ctx, n);
        }
        self.review = None;
        let result =
            branch.and_then(|b| crate::agents::discard_worktree(&repo, &worktree, &b).map(|_| b));
        self.show_toast(match result {
            Ok(branch) => tf("Rama {rama} descartada", &[("rama", &branch)]),
            Err(e) => tf(
                "No pude descartar el worktree: {error}",
                &[("error", &e.to_string())],
            ),
        });
    }

    /// Divide la vista: una terminal nueva, en la misma carpeta que la del foco, al lado (`right`)
    /// o debajo. Es una pestaña más (tiene su fila en la barra lateral) y queda con el foco.
    fn split(&mut self, ctx: &egui::Context, right: bool) {
        self.split_in(ctx, right, None);
    }

    /// Igual que `split`, pero permite fijar la carpeta inicial (`dir`) en vez de usar el `cwd`
    /// de la pestaña activa, y devuelve el índice de la pestaña nueva.
    fn split_in(
        &mut self,
        ctx: &egui::Context,
        right: bool,
        dir: Option<&std::path::Path>,
    ) -> Option<usize> {
        let tab = self.tabs.get(self.active)?;
        if self.view_full() {
            self.show_toast(t(FULL_VIEW));
            return None;
        }
        let &Session { kind, .. } = tab.focused()?; // una pestaña Grafo no se divide
        let from = tab.id;
        let grid = tab.focused().map_or(self.default_grid, |s| s.grid);
        // Arranca ya en esa carpeta: un `cd` escrito quedaría como su último comando.
        let cwd = dir
            .filter(|d| d.is_dir())
            .map(PathBuf::from)
            .or_else(|| (tab.focused().and_then(|s| s.cwd.clone())).filter(|d| d.is_dir()));
        // Se agrupa con la de origen: mismo repo y, si está en un worktree, el mismo.
        let (repo, worktree, branch) = (tab.repo.clone(), tab.worktree.clone(), tab.branch.clone());
        let mut session = match Session::new_in(ctx, grid, kind, cwd.as_deref()) {
            Ok(session) => session,
            Err(e) => {
                self.show_toast(tf(
                    "No pude abrir otra terminal: {error}",
                    &[("error", &e.to_string())],
                ));
                return None;
            }
        };
        session.cwd = cwd;
        let mut tab = Tab::new(session);
        (tab.repo, tab.worktree, tab.branch) = (repo, worktree, branch);
        let id = tab.id;
        self.tabs.push(tab);
        let side = if right { Side::Right } else { Side::Bottom };
        self.move_tab(from, id, Some(side));
        Some(self.tabs.len() - 1)
    }

    /// Si la vista ya tiene `MAX_PANES` pestañas: no se divide más.
    fn view_full(&self) -> bool {
        (self.view.as_ref()).is_some_and(|v| v.leaves().len() >= MAX_PANES)
    }

    /// Divide el panel con foco por su lado largo (ver `Action::SplitAuto`).
    fn split_auto(&mut self, ctx: &egui::Context) {
        let focus = self.tabs.get(self.active).map(|t| t.id);
        let rect = (self.view_rects.iter()).find(|(id, _)| Some(*id) == focus);
        let right = rect.is_none_or(|(_, r)| r.width() >= r.height());
        self.split(ctx, right);
    }

    /// Pone la pestaña `id` del lado `side` del panel `target` o, sin lado, en su lugar (ver
    /// `moved`), y le da el foco. Sobre un Grafo, que va solo, la vista se acomoda sola (ver
    /// `sync_view`).
    fn move_tab(&mut self, target: u64, id: u64, side: Option<Side>) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        if !(self.tabs.iter()).any(|t| t.id == target && t.is_terminal()) {
            self.active = index;
            return;
        }
        let Some(view) = &self.view else {
            return;
        };
        if side.is_some() && view.get(id).is_none() && self.view_full() {
            return self.show_toast(t(FULL_VIEW));
        }
        if let Some(next) = moved(view, target, id, side) {
            self.view = Some(next);
            (self.active, self.shown) = (index, id);
        }
    }

    /// Saca la pestaña `id` de la vista sin cerrarla: sigue corriendo en la barra lateral. El
    /// foco pasa al panel de al lado. Si es la única que se ve, no hace nada.
    fn hide(&mut self, id: u64) {
        let Some(view) = &mut self.view else {
            return;
        };
        if view.leaves().len() < 2 || view.get(id).is_none() {
            return;
        }
        // El foco pasa al vecino más cercano: el de la izquierda, arriba, derecha o abajo.
        let dirs = [(-1.0, 0.0), (0.0, -1.0), (1.0, 0.0), (0.0, 1.0)];
        let next = dirs
            .into_iter()
            .find_map(|(x, y)| panes::neighbor(&self.view_rects, id, egui::vec2(x, y)));
        view.remove(id);
        let next = next
            .filter(|&n| view.get(n).is_some())
            .unwrap_or(*view.leaves()[0]);
        if let Some(index) = self.tabs.iter().position(|t| t.id == next) {
            (self.active, self.shown) = (index, next);
        }
    }

    /// Acomoda la vista a la pestaña activa, que pudo cambiar desde cualquier lado (la barra, un
    /// atajo, una pestaña nueva, el orquestador). Si ya se ve, solo se queda con el foco; si no,
    /// toma el lugar del panel que lo tenía. Un Grafo va solo: la vista de terminales que tapa
    /// se guarda en `stash` y vuelve al elegir una de ellas.
    fn sync_view(&mut self) {
        let tabs = &self.tabs;
        let alive = |id: u64| tabs.iter().any(|t| t.id == id);
        let terminal = |id: u64| tabs.iter().any(|t| t.id == id && t.is_terminal());
        // Lo que se cerró sale de la vista.
        for tree in [&mut self.view, &mut self.stash] {
            if let Some(split) = tree {
                let dead: Vec<u64> = split
                    .leaves()
                    .into_iter()
                    .copied()
                    .filter(|&id| !alive(id))
                    .collect();
                for id in dead {
                    split.remove(id);
                }
                if split.leaves().is_empty() {
                    *tree = None;
                }
            }
        }
        // Cerraste la que tenía el foco: lo toma otra de las que se siguen viendo.
        if !alive(self.shown)
            && let Some(&first) = self.view.as_ref().and_then(|v| v.leaves().first().copied())
            && let Some(index) = tabs.iter().position(|t| t.id == first)
        {
            (self.active, self.shown) = (index, first);
        }
        let Some(focus) = tabs.get(self.active).map(|t| t.id) else {
            (self.view, self.stash) = (None, None);
            return;
        };
        arrange_view(&mut self.view, &mut self.stash, self.shown, focus, terminal);
        self.shown = focus;
    }

    /// Atajos de pestañas y paneles. Se "consumen": así no llegan a la shell.
    /// `COMMAND` es Ctrl en Windows y Cmd en Mac.
    fn shortcuts(&self, ui: &mut egui::Ui) -> Option<Action> {
        use egui::{Key, Modifiers};
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let _count = self.tabs.len();
        ui.input_mut(|i| {
            // En Mac estos cinco son del menú del sistema (ver `macmenu`): un solo camino.
            if !MAC {
                if i.consume_key(cmd_shift, Key::P) {
                    return Some(Action::Palette);
                }
                if i.consume_key(cmd_shift, Key::T) {
                    return Some(Action::NewTab(None));
                }
                if i.consume_key(cmd_shift, Key::O) {
                    return Some(Action::NewProject);
                }
                // Splits: D = a la derecha, E = hacia abajo. W saca el panel de la vista.
                if i.consume_key(cmd_shift, Key::D) {
                    return Some(Action::Split(true));
                }
                if i.consume_key(cmd_shift, Key::E) {
                    return Some(Action::Split(false));
                }
                if i.consume_key(cmd_shift, Key::W) {
                    return Some(Action::ClosePane);
                }
                // Ctrl+B: mostrar u ocultar la barra lateral (en Mac es Cmd+B, del menú del sistema).
                if i.consume_key(Modifiers::COMMAND, Key::B) {
                    return Some(Action::ToggleSidebar);
                }
            }
            // Ctrl+Alt+flechas (Cmd+Option en Mac): pasar al panel de al lado.
            let arrows = [
                (Key::ArrowLeft, egui::vec2(-1.0, 0.0)),
                (Key::ArrowRight, egui::vec2(1.0, 0.0)),
                (Key::ArrowUp, egui::vec2(0.0, -1.0)),
                (Key::ArrowDown, egui::vec2(0.0, 1.0)),
            ];
            for (key, dir) in arrows {
                if i.consume_key(Modifiers::COMMAND | Modifiers::ALT, key) {
                    return Some(Action::Focus(dir));
                }
            }
            // Ctrl+Tab también en Mac: Cmd+Tab es del sistema (cambiar de app).
            // Primero Ctrl+Shift+Tab: si no, Ctrl+Tab también lo atraparía.
            if i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab) {
                return Some(Action::SelectTab(self.tab_step(-1)));
            }
            if i.consume_key(Modifiers::CTRL, Key::Tab) {
                return Some(Action::SelectTab(self.tab_step(1)));
            }
            // Alt+1 … Alt+9 (Cmd+1 … Cmd+9 en Mac): ir a esa pestaña.
            const NUMBERS: [Key; 9] = [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
                Key::Num7,
                Key::Num8,
                Key::Num9,
            ];
            let tab_mod = if MAC {
                Modifiers::COMMAND
            } else {
                Modifiers::ALT
            };
            let n = NUMBERS
                .iter()
                .position(|&key| i.consume_key(tab_mod, key))?;
            // El número es la posición en la barra, no el orden de apertura.
            self.tab_order().get(n).map(|&tab| Action::SelectTab(tab))
        })
    }

    fn apply_action(&mut self, ctx: &egui::Context, action: Action) {
        // Home (no tabs): only actions that open something or tweak the chrome.
        if self.tabs.is_empty()
            && !matches!(
                action,
                Action::NewTab(_)
                    | Action::Agent(_)
                    | Action::Provider(_)
                    | Action::Orchestrate
                    | Action::NewProject
                    | Action::OpenSaved(_)
                    | Action::ForgetSaved(_)
                    | Action::Palette
                    | Action::ToggleSidebar
                    | Action::ProjectOrchestrate(_)
                    | Action::ProjectGraph(_)
                    | Action::ProjectAgent(..)
                    | Action::ProjectTerminal(_)
                    | Action::OpenSettings
                    | Action::OpenUsageSettings
                    | Action::AddAgent
                    | Action::FontSize(_)
                    | Action::Theme(_)
                    | Action::TogglePerf
                    | Action::Backdrop(_)
                    | Action::CheckUpdates
                    | Action::InstallUpdate(_)
                    | Action::RestartForUpdate
                    | Action::CleanWorktrees
                    | Action::PruneGraphCaches
            )
        {
            return;
        }
        match action {
            Action::NewTab(kind) => self.new_tab(ctx, kind, None),
            Action::Agent(i) => self.open_agent(ctx, i),
            Action::Provider(i) => self.open_provider(ctx, i),
            Action::Orchestrate => self.open_orchestrate(),
            Action::ProjectOrchestrate(repo) => self.open_orchestrate_tab(repo),
            Action::ProjectGraph(repo) => self.open_repo_graph(repo),
            Action::ProjectAgent(repo, choice) => self.launch_project(ctx, repo, choice, false),
            Action::ProjectTerminal(repo) => {
                self.launch_agent(ctx, Some(repo), "terminal", false, |_| String::new());
            }
            Action::NewProject => self.open_project(),
            Action::InProject(tab, choice, worktree) => {
                if let Some(repo) = self.tabs.get(tab).and_then(|t| t.repo.clone()) {
                    self.launch_project(ctx, repo, choice, worktree);
                }
            }
            Action::TerminalIn(tab) => {
                if let Some(repo) = self.tabs.get(tab).and_then(|t| t.repo.clone()) {
                    self.launch_agent(ctx, Some(repo), "terminal", false, |_| String::new());
                }
            }
            Action::CleanWorktrees => self.clean_worktrees(ctx),
            Action::OpenSaved(i) => self.open_saved(ctx, i),
            Action::Review(i) => self.open_review(i),
            Action::Graph(i) => self.open_graph(i),
            Action::FileGraph(i) => self.open_file_graph(i),
            Action::RefreshGraphCache(i) => self.refresh_graph_cache(ctx, i),
            Action::PruneGraphCaches => self.prune_graph_caches(),
            Action::RepoFileGraph(repo) => self.open_file_graph_at(repo.clone(), Some(repo)),
            Action::UpdateMap(i) => self.update_map(i),
            Action::Merge(i) => self.merge_tab(i),
            Action::Discard(i) => self.discard_tab(ctx, i),
            Action::Rename(i, name) => {
                if let Some(tab) = self.tabs.get_mut(i) {
                    tab.custom_title = name.as_deref().and_then(custom_name);
                }
            }
            Action::SetColor(i, color) => {
                if let Some(tab) = self.tabs.get_mut(i) {
                    tab.color = color;
                }
            }
            Action::NewWorktreeTerminal(i) => self.new_worktree_terminal(ctx, i),
            Action::ForgetSaved(i) => {
                if i < self.saved.len() {
                    self.saved.remove(i);
                    project::save_saved(&self.saved);
                }
            }
            Action::CloseTab(i) => match self.tabs.get(i) {
                Some(tab) if working(tab) => self.close_ask = Some(CloseAsk::Tab(tab.id)),
                _ => self.close_tab(ctx, i),
            },
            Action::SelectTab(i) => self.active = i,
            Action::Split(right) => self.split(ctx, right),
            Action::SplitAuto => self.split_auto(ctx),
            Action::ClosePane => self.hide(self.tabs[self.active].id),
            Action::Focus(dir) => {
                let from = self.tabs[self.active].id;
                let next = panes::neighbor(&self.view_rects, from, dir)
                    .and_then(|id| self.tabs.iter().position(|t| t.id == id));
                if let Some(index) = next {
                    self.active = index;
                }
            }
            Action::Palette => self.palette.toggle(),
            Action::ToggleSidebar => self.sidebar_hidden = !self.sidebar_hidden,
            Action::OpenSettings => self.open_menu(),
            Action::OpenUsageSettings => {
                self.open_section_settings(ctx, settings::Section::Consumo);
            }
            Action::AddAgent => self.open_agents_settings(ctx),
            Action::FontSize(delta) => {
                let mut new = self.settings.clone();
                new.font.size = (new.font.size + delta).clamp(8.0, 48.0);
                self.change_settings(ctx, new);
            }
            Action::TogglePerf => {
                self.perf = if self.perf.is_some() {
                    None
                } else {
                    Some(Perf::new())
                };
            }
            Action::CheckUpdates => {
                self.update_asked = true;
                self.updater.check(ctx);
            }
            Action::InstallUpdate(version) => self.updater.install(ctx, version),
            Action::RestartForUpdate => match update::restart() {
                Ok(()) => {
                    // La versión nueva ya arrancó: preguntar y quedarse dejaría dos Orion abiertos.
                    self.quit_confirmed = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => self.show_toast(tf(
                    "No pude reiniciar: {error}",
                    &[("error", &e.to_string())],
                )),
            },
            Action::Backdrop(i) => {
                let mut new = self.settings.clone();
                new.backdrop = crate::backdrop::BACKDROPS[i].0.into();
                self.change_settings(ctx, new);
            }
            Action::Theme(i) => {
                let mut new = self.settings.clone();
                menu::switch_theme(&mut new, crate::colors::THEMES[i].name);
                self.change_settings(ctx, new);
            }
        }
    }

    /// Si guardaste config.toml desde otro editor, lo vuelve a leer y aplica los cambios.
    fn watch_config(&mut self, ctx: &egui::Context) {
        // egui duerme si nada pasa: le pedimos despertar para volver a mirar.
        ctx.request_repaint_after(CONFIG_POLL);
        if self.config_checked.elapsed() < CONFIG_POLL {
            return;
        }
        self.config_checked = Instant::now();
        let modified = config_modified();
        if modified == self.config_modified {
            return;
        }
        self.config_modified = modified;
        match reload_settings() {
            // Si es lo mismo que ya tenemos (ej. lo acaba de guardar el menú), no hay nada que avisar.
            Ok(new) if new == self.settings && self.config_error.is_none() => {}
            Ok(new) => {
                self.config_error = None;
                self.apply_settings(ctx, new);
                self.show_toast(t("Configuración recargada"));
            }
            // Mientras tenga errores se sigue usando la configuración anterior, y no se guarda encima.
            Err(e) => {
                self.show_toast(tf(
                    "Error en config.toml, {error}",
                    &[("error", &e.to_string())],
                ));
                self.config_error = Some(e);
            }
        }
    }

    /// Avisos de este frame: los del panel que estás mirando se descartan (ya lo ves);
    /// los demás marcan su pestaña y panel. Si Orion no está en primer plano, parpadea en la barra de tareas.
    fn collect_alerts(&mut self, ctx: &egui::Context) {
        let (active, focused) = (self.active, self.focused);
        let mut new_alert = false;
        let mut failed = None;
        for (t, tab) in self.tabs.iter_mut().enumerate() {
            let focus = tab.focus;
            // Un agente que termina con error avisa una sola vez, como cualquier otra alerta.
            if let (Some(AgentStatus::Done(Some(code))), false) =
                (tab.agent_status(), tab.agent_notified)
                && code != 0
                && let Some(name) = tab.agent.clone()
                && let Some(pane) = tab.agent_run
                && let Some(session) = tab.panes_mut().and_then(|p| p.get_mut(pane))
            {
                session.alert = Some(tf(
                    "El agente {nombre} terminó con error (código {codigo})",
                    &[("nombre", &name), ("codigo", &code.to_string())],
                ));
                failed = session.alert.clone();
                tab.agent_notified = true;
            }
            for session in tab.panes_mut().into_iter().flat_map(Split::leaves_mut) {
                let Some(alert) = session.alert.take() else {
                    continue;
                };
                if !(focused && t == active && session.id == focus) {
                    session.attention = Some(alert);
                    new_alert = true;
                }
            }
        }
        if let Some(text) = failed {
            self.show_toast(text);
        }
        // Lo que estás mirando ya no pide atención.
        if focused && let Some(session) = self.session() {
            session.attention = None;
        }
        if new_alert && !focused {
            let blink = egui::UserAttentionType::Informational;
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(blink));
        }
    }

    /// Dibuja las pestañas de la vista en `area`, una por panel.
    /// Devuelve true si algún panel pidió abrir la configuración.
    fn draw_panes(&mut self, ui: &mut egui::Ui, area: egui::Rect) -> bool {
        self.sync_view();
        let ctx = ui.ctx().clone();
        // Con el menú o la paleta abiertos, la rueda y el mouse son para ellos. Mientras se
        // renombra una pestaña, tampoco: la terminal activa pide el foco en cada frame y se lo
        // quitaría al campo del nombre.
        let renaming = sidebar::renaming(&ctx);
        let menu_open = self.menu.open || self.palette.open || self.project.open || renaming;
        // The panes float inside the frame: a gap on the right, below and between them. The
        // title bar and the sidebar already frame the other two sides.
        let left = PANE_GAP * (1.0 - self.sidebar_shown);
        let inner = egui::Rect::from_min_max(
            area.min + egui::vec2(left, 0.0),
            area.max - egui::Vec2::splat(PANE_GAP),
        );
        // Con una ventana de Orion encima, el teclado no es del Grafo ni del orquestador.
        let keys = !(self.menu.open
            || self.palette.open
            || self.project.open
            || self.review.is_some()
            || renaming);
        let Some(view) = &self.view else {
            return false;
        };
        let mut rects = Vec::new();
        view.layout(inner, PANE_GAP, &mut rects);
        self.view_rects = rects.clone();
        let index = |tabs: &[Tab], id: u64| tabs.iter().position(|t| t.id == id);
        // Un Grafo o un mapa de archivos va solo.
        if let [(id, _)] = rects[..]
            && let Some(i) = index(&self.tabs, id)
            && !self.tabs[i].is_terminal()
        {
            self.draw_alone(ui, area, inner, i, keys);
            self.drop_tab(ui, &rects);
            return false;
        }
        // Las bandas se arman antes de tomar cada pestaña para dibujar: necesitan leerlas todas
        // (su repo, su rama, su agente) y adentro del bucle solo queda prestada una.
        let bands: Vec<(u64, agentbar::Band)> = rects
            .iter()
            .filter_map(|&(id, _)| {
                let tab = self.tabs.iter().find(|t| t.id == id)?;
                // Si en este repo hay agentes: solo entonces la terminal del repo lleva banda,
                // para que se vea cuál es la «padre» y cuáles son las ramas.
                let project = tab.repo.as_deref().is_some_and(|repo| {
                    (self.tabs.iter()).any(|t| t.repo.as_deref() == Some(repo) && t.agent.is_some())
                });
                let mut band = tab.band(tab.focus, project)?;
                band.can_finish = self.orchestrate.working_subtask(tab.focus).is_some();
                Some((id, band))
            })
            .collect();
        // The frame goes one pixel under each pane, so no seam shows between them.
        let holes = rects.iter().map(|(_, rect)| rect.shrink(1.0));
        let frame = surface(theme().sidebar());
        chrome::paint_around(ui.painter(), area, holes, PANE_RADIUS - 1.0, frame);

        // Clic en un panel: pasa a tener el foco (si el clic no fue en un menú o ventana de encima).
        let press = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()));
        if let Some(pos) = press.flatten()
            && ctx.layer_id_at(pos) == Some(ui.layer_id())
            && let Some(&(id, _)) = rects.iter().find(|(_, r)| r.contains(pos))
            && let Some(i) = index(&self.tabs, id)
        {
            (self.active, self.shown) = (i, id);
        }

        let several = rects.len() > 1;
        let focus = self.tabs.get(self.active).map(|t| t.id);
        let (mut open_menu, mut split, mut toast) = (false, None, None);
        let (mut close, mut finish) = (None, None);
        let mut cards = Vec::new();
        for &(id, rect) in &rects {
            let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
                continue;
            };
            let pane = tab.focus;
            let worktree = tab.worktree.is_some();
            let restoring = tab.restore.is_some();
            let drag_title = several.then(|| tab.drag_title());
            let Some(session) = tab.focused_mut() else {
                continue;
            };
            // Arriba, la banda del agente; la terminal se queda con el resto del panel.
            let band = bands.iter().find(|(pane, _)| *pane == id).map(|(_, b)| b);
            let head = band.map_or(0.0, |band| band.height(rect.height()));
            let terminal = rect.with_min_y(rect.min.y + head);
            if restoring {
                cards.push((id, terminal));
            }
            // Cada panel dibuja en su pedazo; id_salt separa los ids de egui de un panel y otro.
            let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(terminal).id_salt(id));
            let active = Some(id) == focus;
            // Mientras la barra lateral se desliza, la terminal conserva sus columnas (se recorta)
            // y se acomoda una sola vez al final: rehacer el historial y avisarle a la shell en
            // cada frame era lo que trababa la animación.
            session.hold_grid = self.sidebar_shown > 0.0 && self.sidebar_shown < 1.0;
            open_menu |= session.draw(&mut pane_ui, &self.settings.font, menu_open, active);
            // Con varios paneles, cada uno tiene arriba a la derecha su asa (para llevarlo a
            // otro lugar) y su × (lo saca de la vista; la terminal sigue en la barra lateral).
            // En la banda van siempre a la vista; sin banda, sobre la terminal, solo con el
            // mouse encima, para no tapar texto.
            let close_at = several.then(|| {
                let y = if head > 0.0 {
                    agentbar::first_line_y(rect)
                } else {
                    rect.min.y + 16.0
                };
                egui::Rect::from_center_size(
                    egui::pos2(rect.max.x - 18.0, y),
                    egui::vec2(22.0, 22.0),
                )
            });
            if let Some(band) = band.filter(|_| head > 0.0) {
                let strip = rect.with_max_y(rect.min.y + head);
                let reserve = if several { 50.0 } else { 0.0 };
                if agentbar::draw(ui, strip, band, PANE_RADIUS, id, reserve) {
                    finish = Some(pane);
                }
            }
            let dragging = egui::DragAndDrop::has_payload_of_type::<TabDrag>(&ctx);
            if let Some(at) = close_at
                && let Some(title) = drag_title
                && !dragging
                && (head > 0.0 || ui.rect_contains_pointer(rect))
            {
                let grip = at.translate(egui::vec2(-24.0, 0.0));
                let grip = ui.interact(
                    grip,
                    ui.scope_id().with(("mover-panel", id)),
                    egui::Sense::drag(),
                );
                draw_grip(ui, grip.rect, grip.hovered() || grip.dragged());
                if grip.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if grip.drag_started() {
                    egui::DragAndDrop::set_payload(&ctx, TabDrag { id, title });
                }
                grip.on_hover_text(t("Arrástrala a otro lugar de la vista"));
            }
            if let Some(at) = close_at
                && !dragging
                && (head > 0.0 || ui.rect_contains_pointer(rect))
            {
                let button_id = ui.scope_id().with(("quitar-panel", id));
                let button = chrome::icon_button(ui, at, button_id, chrome::Icon::Close);
                let tip = format!(
                    "{}{}{}",
                    t("Quitar de la vista"),
                    keys!("   ", "+Shift+W", ""),
                    t("\nSigue abierta en la barra lateral"),
                );
                if button.on_hover_text(tip).clicked() {
                    close = Some(id);
                }
            }
            if several && !active {
                // Los paneles sin foco, un poco más oscuros: se ve dónde vas a escribir.
                let dim = egui::Color32::from_black_alpha(if theme().is_light() { 16 } else { 60 });
                ui.painter().rect_filled(rect, PANE_RADIUS, dim);
            }
            // La terminal que recién aparece (otra pestaña, un panel nuevo) entra con un fundido.
            let key = egui::Id::unique(("panel", id));
            motion::veil(ui, key, rect, PANE_RADIUS, theme().bg);
            // A thin border. It takes the accent on the pane that asks for attention and,
            // with several panes, a softer accent on the one that has the focus.
            // Un panel de worktree lo lleva teñido del acento, como su banda: no se confunde
            // con la terminal del repo.
            let stroke = if session.attention.is_some() {
                egui::Stroke::new(2.0, theme().accent())
            } else if several && active {
                egui::Stroke::new(1.0, theme().accent().gamma_multiply(0.6))
            } else if worktree {
                egui::Stroke::new(1.0, theme().accent().gamma_multiply(0.4))
            } else {
                egui::Stroke::new(1.0, theme().line())
            };
            ui.painter()
                .rect_stroke(rect, PANE_RADIUS, stroke, egui::StrokeKind::Inside);
            if let Some(right) = session.split_request.take() {
                split = Some((id, right));
            }
            toast = session.toast.take().or(toast);
        }
        if let Some((id, right)) = split
            && let Some(i) = index(&self.tabs, id)
        {
            (self.active, self.shown) = (i, id);
            self.split(&ctx, right);
        }
        if let Some(id) = close {
            self.hide(id);
        }
        if let Some(pane) = finish
            && let Some((k, i)) = self.orchestrate.working_subtask(pane)
        {
            self.finish_subtask(&ctx, k, i);
            if let Some(dir) = self.orchestrate.dir(k).map(Path::to_path_buf) {
                self.open_orchestrate_tab(dir);
            }
        }
        if let Some(text) = toast {
            self.show_toast(text);
        }
        // Las pestañas de agente que volvieron al abrir: retomar o empezar de cero.
        // Se dibujan todas (cada panel a la vista tiene la suya); se aplica la que se eligió.
        let mut picked = None;
        for (id, rect) in cards {
            if let Some(choice) = self.restore_card(ui, id, rect) {
                picked = Some((id, choice));
            }
        }
        if let Some((id, choice)) = picked {
            self.apply_restore(id, choice);
        }
        self.drop_tab(ui, &rects);
        open_menu
    }

    /// Una pestaña Grafo, Mapa de archivos u Orquestador, que ocupa toda la vista: un solo
    /// "panel", con el mismo marco y fondo que una terminal.
    fn draw_alone(
        &mut self,
        ui: &mut egui::Ui,
        area: egui::Rect,
        inner: egui::Rect,
        i: usize,
        keys: bool,
    ) {
        let frame = surface(theme().sidebar());
        let hole = [inner.shrink(1.0)];
        chrome::paint_around(ui.painter(), area, hole, PANE_RADIUS - 1.0, frame);
        let (salt, orchestrate) = match &self.tabs[i].content {
            Content::Graph(_) => ("grafo", None),
            Content::Orchestrate(dir) => ("orquestador", Some(dir.clone())),
            _ => ("mapa-archivos", None),
        };
        let builder = egui::UiBuilder::new().max_rect(inner).id_salt(salt);
        let mut pane_ui = ui.new_child(builder);
        egui::Frame::central_panel(pane_ui.style())
            .fill(surface(theme().bg))
            .corner_radius(PANE_RADIUS)
            .show(&mut pane_ui, |ui| {
                // El orquestador necesita todo `Orion` (abre y cierra pestañas): no se toma la
                // pestaña prestada.
                if let Some(dir) = &orchestrate {
                    self.orchestrate_tab(ui, dir, keys);
                    return;
                }
                match &mut self.tabs[i].content {
                    Content::Graph(graph) => {
                        graph.keys = keys;
                        graph.ui(ui);
                    }
                    Content::FileGraph(fg) => {
                        fg.keys = keys;
                        fg.ui(ui);
                    }
                    Content::Terminal(_) | Content::Orchestrate(_) => {}
                }
            });
        let key = egui::Id::unique(("panel", self.tabs.get(i).map(|tab| tab.id)));
        motion::veil(ui, key, inner, PANE_RADIUS, theme().bg);
        let stroke = egui::Stroke::new(1.0, theme().line());
        ui.painter()
            .rect_stroke(inner, PANE_RADIUS, stroke, egui::StrokeKind::Inside);
    }

    /// Arrastrando una terminal (desde la barra lateral o del asa de un panel): sobre la vista se
    /// muestra cómo quedaría entera, con todas sus terminales, y dónde cae la que llevas. Lo que
    /// se elige es el lugar más cercano al puntero (ver `drop_options`); los recuadros se deslizan
    /// de una forma a la otra. Al soltarla, la vista queda así.
    fn drop_tab(&mut self, ui: &egui::Ui, rects: &[(u64, egui::Rect)]) {
        let ctx = ui.ctx().clone();
        let Some(dragged) = egui::DragAndDrop::payload::<TabDrag>(&ctx) else {
            (self.dragging, self.drop_last) = (false, None);
            return;
        };
        if !self.dragging {
            (self.dragging, self.drop_last) = (true, None);
            self.drag_count += 1;
        }
        let (id, title, count) = (dragged.id, dragged.title.clone(), self.drag_count);
        let Some(pos) = ctx.pointer_latest_pos() else {
            return;
        };
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::unique("soltar-pestaña"),
        ));
        let inner = (rects.iter()).fold(egui::Rect::NOTHING, |all, (_, r)| all.union(*r));
        let over = self.view.is_some() && inner.contains(pos);
        let options = match &self.view {
            Some(view) if over => {
                let room = view.get(id).is_some() || !self.view_full();
                let tabs = &self.tabs;
                let terminal = |t: u64| tabs.iter().any(|tab| tab.id == t && tab.is_terminal());
                drop_options(view, id, inner, room, terminal)
            }
            _ => Vec::new(),
        };
        // Sobre su propio lugar se queda donde está; en un hueco entre lugares sigue lo último
        // que se mostró (si no, la vista previa parpadearía al pasar).
        let own = rects.iter().any(|(t, r)| *t == id && r.contains(pos));
        let last = self.drop_last;
        let choice = pick_drop(&options, pos).or_else(|| {
            let (target, side) = last.filter(|_| !own)?;
            options
                .iter()
                .find(|o| o.target == target && o.side == side)
        });
        self.drop_last = choice.map(|c| (c.target, c.side));
        let layout = choice.map_or_else(|| rects.to_vec(), |c| c.layout.clone());
        let stays = choice.is_none();

        // El velo y la vista previa entran y salen con un fundido corto.
        let shown =
            ctx.animate_bool_with_time(egui::Id::unique(("soltar-velo", count)), over, 0.12);
        if shown > 0.0 {
            let accent = theme().accent();
            let veil = theme().sidebar().gamma_multiply(0.94 * shown);
            painter.rect_filled(inner.expand(1.0), PANE_RADIUS, veil);
            for &(tab, rect) in &layout {
                // Cada recuadro se desliza a su lugar nuevo.
                let rect = egui::Rect::from_min_max(
                    egui::pos2(
                        glide(&ctx, (count, tab, 0), rect.min.x),
                        glide(&ctx, (count, tab, 1), rect.min.y),
                    ),
                    egui::pos2(
                        glide(&ctx, (count, tab, 2), rect.max.x),
                        glide(&ctx, (count, tab, 3), rect.max.y),
                    ),
                )
                .shrink(3.0);
                let landing = tab == id;
                let (fill, stroke, color) = if landing {
                    let stroke = egui::Stroke::new(1.5, accent.gamma_multiply(shown));
                    (accent.gamma_multiply(0.16 * shown), stroke, theme().fg)
                } else {
                    let stroke = egui::Stroke::new(1.0, theme().line().gamma_multiply(shown));
                    (
                        theme().bg.gamma_multiply(0.9 * shown),
                        stroke,
                        theme().muted(),
                    )
                };
                painter.rect(rect, PANE_RADIUS, fill, stroke, egui::StrokeKind::Inside);
                let name = (self.tabs.iter().find(|t| t.id == tab))
                    .map_or_else(String::new, Tab::drag_title);
                let size = if landing { 14.0 } else { 13.0 };
                let galley = painter.layout(
                    name,
                    egui::FontId::proportional(size),
                    color.gamma_multiply(shown),
                    (rect.width() - 24.0).max(0.0),
                );
                let note = (landing && stays).then(|| {
                    painter.layout_no_wrap(
                        t("Se queda aquí").into(),
                        egui::FontId::proportional(12.0),
                        theme().muted().gamma_multiply(shown),
                    )
                });
                let height = galley.size().y + note.as_ref().map_or(0.0, |n| n.size().y + 2.0);
                let top = rect.center().y - height / 2.0;
                let at = egui::pos2(rect.center().x - galley.size().x / 2.0, top);
                let below = top + galley.size().y + 2.0;
                painter.galley(at, galley, color);
                if let Some(note) = note {
                    let at = egui::pos2(rect.center().x - note.size().x / 2.0, below);
                    painter.galley(at, note, theme().muted());
                }
            }
        }
        // Fuera de la vista, su nombre acompaña al puntero.
        if shown < 1.0 {
            let fade = 1.0 - shown;
            let font = egui::FontId::proportional(12.5);
            let galley = painter.layout_no_wrap(title, font, theme().fg.gamma_multiply(fade));
            let pill = egui::Rect::from_min_size(pos + egui::vec2(14.0, 10.0), galley.size())
                .expand2(egui::vec2(9.0, 5.0));
            let line = egui::Stroke::new(1.0, theme().line().gamma_multiply(fade));
            let fill = theme().bg.gamma_multiply(fade);
            painter.rect(pill, 6.0, fill, line, egui::StrokeKind::Inside);
            painter.galley(pill.min + egui::vec2(9.0, 5.0), galley, theme().fg);
        }
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        if !ui.input(|i| i.pointer.any_released()) {
            return;
        }
        egui::DragAndDrop::clear_payload(&ctx);
        (self.dragging, self.drop_last) = (false, None);
        if let Some(choice) = choice {
            let (target, side) = (choice.target, choice.side);
            self.move_tab(target, id, side);
        }
    }
}

/// Un borde de la vista previa al arrastrar, que se desliza hasta `to` en vez de saltar.
fn glide(ctx: &egui::Context, key: (u64, u64, u8), to: f32) -> f32 {
    ctx.animate_value_with_time(egui::Id::unique(("soltar-borde", key)), to, 0.14)
}

/// Una forma de soltar una terminal en la vista: junto al panel `target` (del lado `side`) o en
/// su lugar (sin lado), cómo quedaría la vista entera y el lugar de la que llevas.
struct DropOption {
    target: u64,
    side: Option<Side>,
    layout: Vec<(u64, egui::Rect)>,
    landing: egui::Rect,
}

/// La vista después de poner `id` del lado `side` de `target` o, sin lado, en su lugar: si `id`
/// ya se veía, cambian de lugar; si no, `target` sale de la vista (sigue en la barra lateral).
/// None si no se puede (son la misma o `target` no se ve).
fn moved(view: &Split<u64>, target: u64, id: u64, side: Option<Side>) -> Option<Split<u64>> {
    if id == target || view.get(target).is_none() {
        return None;
    }
    let mut next = view.clone();
    let seen = next.get(id).is_some();
    match side {
        Some(side) => {
            if seen {
                next.remove(id);
            }
            next.split_at(target, side, id).ok()?;
        }
        None if seen => {
            next.replace(id, u64::MAX).ok()?;
            next.replace(target, id).ok()?;
            next.replace(u64::MAX, target).ok()?;
        }
        None => next.replace(target, id).ok()?,
    }
    Some(next)
}

/// Todas las formas distintas de soltar `id` en la vista que ocupa `inner`, sin las que la
/// dejan igual. Con `room` (cabe una más, o ya se ve) puede ir al lado de cualquiera; si no,
/// solo en lugar de otra. Al lado de un Grafo (`terminal` dice que no) no se puede.
fn drop_options(
    view: &Split<u64>,
    id: u64,
    inner: egui::Rect,
    room: bool,
    terminal: impl Fn(u64) -> bool,
) -> Vec<DropOption> {
    let layout = |split: &Split<u64>| {
        let mut out = Vec::new();
        split.layout(inner, PANE_GAP, &mut out);
        out
    };
    let now = layout(view);
    let sides = [Side::Left, Side::Right, Side::Top, Side::Bottom];
    let mut options: Vec<DropOption> = Vec::new();
    for &target in view.leaves() {
        let mut ways = vec![None];
        if room && terminal(target) {
            ways.extend(sides.map(Some));
        }
        for side in ways {
            let Some(next) = moved(view, target, id, side) else {
                continue;
            };
            let after = layout(&next);
            let repeated = after == now || options.iter().any(|o| o.layout == after);
            let landing = after.iter().find(|(t, _)| *t == id).map(|(_, r)| *r);
            if let (false, Some(landing)) = (repeated, landing) {
                options.push(DropOption {
                    target,
                    side,
                    layout: after,
                    landing,
                });
            }
        }
    }
    options
}

/// El lugar en que cae la terminal con el puntero en `pos`: de los que lo tienen adentro, el de
/// centro más cercano (así se elige entre un lugar chico, como un tercio, y uno grande, como la
/// mitad, según dónde estés). None si no hay ninguno.
fn pick_drop(options: &[DropOption], pos: egui::Pos2) -> Option<&DropOption> {
    let distance = |o: &&DropOption| (o.landing.center() - pos).length_sq();
    let inside = options.iter().filter(|o| o.landing.contains(pos));
    inside.min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

/// Pone `focus` en la vista (ver `Orion::sync_view`): si ya está, nada; si no, en el lugar de
/// `shown` (la que tenía el foco). Un Grafo (`terminal` dice que no) va solo y guarda en `stash`
/// la vista de terminales que tapa, que vuelve al elegir una de ellas.
fn arrange_view(
    view: &mut Option<Split<u64>>,
    stash: &mut Option<Split<u64>>,
    shown: u64,
    focus: u64,
    terminal: impl Fn(u64) -> bool,
) {
    let seen = |tree: &Option<Split<u64>>| tree.as_ref().is_some_and(|v| v.get(focus).is_some());
    if seen(view) {
        return;
    }
    if !terminal(focus) {
        let terminals = (view.as_ref()).is_some_and(|v| v.leaves().iter().any(|&&id| terminal(id)));
        if terminals {
            *stash = view.take();
        }
        *view = Some(Split::new(focus));
    } else if seen(stash) {
        *view = stash.take();
    } else {
        let replaced = (view.as_mut())
            .filter(|_| terminal(shown))
            .is_some_and(|v| v.replace(shown, focus).is_ok());
        if !replaced {
            *view = Some(Split::new(focus));
        }
        // Ya hay otra vista de terminales: la que tapó el Grafo no vuelve.
        *stash = None;
    }
}

/// El aviso al querer una pestaña más en una vista llena.
const FULL_VIEW: &str =
    "Caben hasta 4 paneles: quita uno con su × o suelta la terminal en el centro de otro";

/// Lo que se arrastra desde la barra lateral: una terminal (su `Tab::id`) y su nombre, que va
/// junto al puntero.
pub(super) struct TabDrag {
    pub(super) id: u64,
    pub(super) title: String,
}

/// El asa de un panel: dos columnas de tres puntos, como las que se arrastran en todos lados.
fn draw_grip(ui: &egui::Ui, rect: egui::Rect, hot: bool) {
    if hot {
        ui.painter().rect_filled(rect, 5.0, theme().hover());
    }
    let color = if hot { theme().fg } else { theme().muted() };
    for col in [-2.5, 2.5] {
        for row in [-4.5, 0.0, 4.5] {
            let at = rect.center() + egui::vec2(col, row);
            ui.painter().circle_filled(at, 1.3, color);
        }
    }
}

/// La shell de config.toml, o la primera instalada si esa no está.
fn default_shell(settings: &Settings) -> usize {
    usable_shell(find_shell(&settings.shell).unwrap_or(0))
}

/// Lo que queda de una shell al cerrar su panel. El resto de la `Session` no es `Send` y soltarlo
/// no bloquea; soltar el `master` sí puede (ClosePseudoConsole), así que viaja con el proceso.
type Dying = (Box<dyn MasterPty + Send>, Box<dyn Child + Send + Sync>);

/// Mata las shells y espera a que salgan.
fn kill_shells(shells: Vec<Dying>) {
    for (_master, mut child) in shells {
        let _ = child.kill();
        // Mientras viva, en Windows bloquea su carpeta. Con tope, para no esperar para siempre.
        let start = Instant::now();
        while matches!(child.try_wait(), Ok(None)) && start.elapsed() < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Un worktree sin trabajo (nada sin commitear ni commits propios) se borra sin preguntar.
/// Devuelve el aviso a mostrar, si hay alguno.
fn drop_empty_worktree(repo: &std::path::Path, path: &std::path::Path) -> Option<String> {
    let state = crate::agents::current_branch(path)
        .and_then(|b| crate::agents::branch_summary(repo, path, &b).map(|s| (b, s)));
    match state {
        Ok((branch, s)) if !s.dirty && s.commits.is_empty() => {
            crate::agents::remove_worktree(repo, path, &branch)
                .err()
                .map(|e| {
                    tf(
                        "No pude borrar el worktree vacío: {error}",
                        &[("error", &e)],
                    )
                })
        }
        _ => Some(
            t("El worktree tiene trabajo: clic derecho → Ver cambios / Fusionar antes de cerrar")
                .into(),
        ),
    }
}

/// Qué pestaña queda activa al cerrar la `closed`, si quedan `left`.
/// La activa sigue siendo la misma pestaña: si cerraste una de su izquierda, su índice baja uno.
/// Si cerraste la activa, queda la de su derecha (o la de su izquierda si era la última).
fn active_after_close(active: usize, closed: usize, left: usize) -> usize {
    let active = if closed < active { active - 1 } else { active };
    active.min(left.saturating_sub(1))
}

impl eframe::App for Orion {
    // Lo que no pintamos queda transparente: así se ve Mica o el acrílico.
    // Sin esos fondos, la barra lateral y los paneles cubren toda la ventana con colores opacos.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    // Un tamaño que cambió justo antes de cerrar todavía no se guardó (ver `WINDOW_SAVE_DELAY`).
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.window_unsaved.take().is_some() {
            save_window(self.window_state);
        }
        self.flush_session();
    }

    // logic corre antes de cada ui y también con la ventana oculta: así ningún canal se acumula.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Al cambiar de tamaño, Windows deja vieja la capa GDI de la ventana (ver `clear_gdi_layer`).
        let (rect, maximized, fullscreen) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.inner_rect,
                v.maximized == Some(true),
                v.fullscreen == Some(true),
            )
        });
        let size = rect.map(|r| r.size());
        // Se limpia al cambiar y otra vez un rato después: al abrir, eframe muestra la ventana
        // después del primer frame y Windows vuelve a llenar la capa.
        let changed = size != self.window_size;
        let recheck = self.gdi_recheck.is_some_and(|t| Instant::now() >= t);
        if changed || recheck {
            self.window_size = size;
            self.gdi_recheck = changed.then(|| Instant::now() + GDI_RECHECK);
            if let Some(window) = self.window
                && crate::renderer::active() == crate::renderer::Gpu::DirectX12
            {
                crate::backdrop::clear_gdi_layer(window);
            }
        }
        if self.gdi_recheck.is_some() {
            ctx.request_repaint_after(GDI_RECHECK);
        }
        // Sin medida (minimizada) o a pantalla completa no hay nada que recordar.
        // Mientras arrastras el borde cambia en cada frame: se guarda cuando deja de cambiar.
        if let Some(size) = size
            && !fullscreen
        {
            let logical = (size * ctx.zoom_factor()).round();
            let new = self.window_state.resized(logical.into(), maximized);
            if new != self.window_state {
                self.window_state = new;
                self.window_unsaved = Some(Instant::now());
            }
        }
        if let Some(since) = self.window_unsaved {
            if since.elapsed() >= WINDOW_SAVE_DELAY {
                save_window(self.window_state);
                self.window_unsaved = None;
            } else {
                ctx.request_repaint_after(WINDOW_SAVE_DELAY - since.elapsed());
            }
        }
        self.save_session();
        // Ctrl+= / Ctrl+- / Ctrl+0 son el zoom de egui: lo guardamos como ui_scale.
        let zoom = ctx.zoom_factor();
        if (zoom - self.settings.ui_scale).abs() > 0.001 {
            let mut new = self.settings.clone();
            new.ui_scale = ((zoom * 100.0).round() / 100.0).clamp(UI_SCALE.0, UI_SCALE.1);
            self.change_settings(ctx, new);
        }
        if self.tabs.is_empty() {
            self.watch_config(ctx);
            match self.updater.state() {
                UpdateState::UpToDate if self.update_asked => {
                    self.show_toast(tf(
                        "Orion está al día ({versión})",
                        &[("versión", update::CURRENT)],
                    ));
                    self.update_asked = false;
                }
                UpdateState::CheckFailed(e) if self.update_asked => {
                    self.show_toast(tf("Actualización: {error}", &[("error", &e.to_string())]));
                    self.update_asked = false;
                    self.updater.dismiss();
                }
                UpdateState::Failed(e) => {
                    self.show_toast(tf("Actualización: {error}", &[("error", &e.to_string())]));
                    self.updater.dismiss();
                }
                _ => {}
            }
            return;
        }
        // Todos los paneles de todas las pestañas: los de atrás siguen recibiendo su salida.
        // Un solo tope para todos; cada frame empieza por otro panel, así ninguno se queda atrás.
        // Cada panel procesa al menos un trozo aunque el tope ya se haya ido.
        let mut pending = false;
        let mut copied = None;
        let deadline = Instant::now() + session::OUTPUT_BUDGET;
        let mut sessions: Vec<&mut Session> = (self.tabs.iter_mut())
            .flat_map(|tab| tab.panes_mut().into_iter().flat_map(Split::leaves_mut))
            .collect();
        if !sessions.is_empty() {
            self.output_turn = (self.output_turn + 1) % sessions.len();
            sessions.rotate_left(self.output_turn);
        }
        for session in sessions {
            pending |= session.process_output_until(deadline);
            session.update_assist(&self.settings.assistant, ctx);
            copied = session.take_copied().or(copied);
        }
        // Un programa copió algo (OSC 52, ej. "copiar respuesta" en un agente): al portapapeles.
        if let Some(text) = copied {
            let lines = text.lines().count().max(1);
            ctx.copy_text(text);
            let what = if lines == 1 {
                t("1 línea").into()
            } else {
                tf("{n} líneas", &[("n", &lines.to_string())])
            };
            self.show_toast(tf(
                "Copiado al portapapeles ({cuanto})",
                &[("cuanto", &what)],
            ));
        }
        if pending {
            ctx.request_repaint(); // quedó salida: seguir en el próximo frame
        }
        // Terminales cuya shell terminó (escribiste `exit`): se cierran solas.
        while let Some(t) = (self.tabs.iter_mut()).position(|tab| {
            let mut sessions = tab.panes_mut().into_iter().flat_map(Split::leaves_mut);
            sessions.any(|s| s.exited())
        }) {
            self.close_tab(ctx, t);
            if self.tabs.is_empty() {
                return;
            }
        }
        self.sync_view();
        while let Ok(text) = self.closing.1.try_recv() {
            self.show_toast(text);
        }
        if let Some(rx) = &self.cleaning {
            match rx.try_recv() {
                Ok(text) => {
                    self.cleaning = None;
                    self.show_toast(text);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.cleaning = None,
            }
        }
        if let Some(rx) = &self.graph_cache_job {
            match rx.try_recv() {
                Ok(text) => {
                    self.graph_cache_job = None;
                    self.show_toast(text);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.graph_cache_job = None,
            }
        }
        // Una terminal suelta que hizo cd a un repo pasa a agruparse bajo él (y al revés).
        // git responde desde un hilo: arrancarlo en el de la ventana se nota en cada `cd`.
        // Una pestaña que espera su worktree ya es de un agente aunque todavía no lo diga: su
        // repo es fijo, como el de un worktree. Si no, mientras se crea el worktree la tomaría
        // la carpeta en que está la shell, que puede ser otro repo (un `cd` del usuario, o la
        // carpeta personal si es un repo de dotfiles).
        let waiting: Vec<u64> = self.worktree_jobs.iter().map(|j| j.pane).collect();
        for tab in &mut self.tabs {
            let place_fixed = tab.worktree.is_some() || waiting.contains(&tab.focus);
            tab.activity = tab.agent_activity();
            tab.remember_title();
            if let Some(rx) = &tab.repo_check {
                match rx.try_recv() {
                    Ok(repo) => {
                        // Entretanto la pestaña pudo pasar a ser de un agente: su repo es fijo,
                        // salvo que no tenga ninguno (entonces este es el primero que se sabe).
                        let fixed = place_fixed || (tab.agent.is_some() && tab.repo.is_some());
                        if !fixed {
                            tab.repo = repo;
                        }
                        tab.repo_check = None;
                    }
                    Err(TryRecvError::Empty) => continue,
                    Err(TryRecvError::Disconnected) => tab.repo_check = None,
                }
            }
            let cwd = tab.focused().and_then(|s| s.cwd.as_deref());
            let worktree = place_fixed;
            let agent = tab.agent.is_some();
            let known = tab.repo.is_some();
            if let Some(cwd) = repo_to_check(worktree, agent, known, cwd, tab.repo_cwd.as_deref()) {
                let cwd = cwd.to_path_buf();
                tab.repo_cwd = Some(cwd.clone());
                let (tx, rx) = mpsc::channel();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(crate::agents::repo_root(&cwd).ok());
                    ctx.request_repaint();
                });
                tab.repo_check = Some(rx);
            }
        }
        // Pestañas Grafo y Mapa de archivos: recoger lo que terminó, recargar la que vuelve a estar activa y vigilar el repo.
        let mut terminals = Vec::new();
        let mut open_plan = None;
        let mut go_to = None;
        let mut fg_toasts = Vec::new();
        let mut fg_orchestrate: Option<(Option<PathBuf>, PathBuf, String)> = None;
        let plans = self.plan_branches();
        let in_use = self.worktrees_in_use();
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            match &mut tab.content {
                Content::Graph(graph) => {
                    graph.poll(ctx, i == self.active);
                    terminals.extend(graph.take_terminal());
                    open_plan = graph.take_open_plan().or(open_plan);
                    go_to = graph.take_go_to().or(go_to);
                    let key = same_path_key(graph.repo());
                    let mine = plans.iter().find(|(repo, _)| *repo == key);
                    graph.set_plan_branches(mine.map(|(_, b)| b.clone()).unwrap_or_default());
                    graph.set_in_use(in_use.clone());
                }
                Content::FileGraph(fg) => {
                    fg.poll(ctx, i == self.active);
                    if let Some(msg) = fg.take_toast() {
                        fg_toasts.push(msg);
                    }
                    if let Some(context) = fg.take_orchestrate() {
                        fg_orchestrate = Some((tab.repo.clone(), fg.root().to_path_buf(), context));
                    }
                }
                Content::Terminal(_) | Content::Orchestrate(_) => {}
            }
        }
        // "Abrir una terminal aquí" en un worktree: igual que "Terminal en la carpeta del repo".
        for dir in terminals {
            self.launch_agent(ctx, Some(dir), "terminal", false, |_| String::new());
        }
        if let Some(branch) = open_plan {
            self.open_plan_of(&branch);
        }
        // La pestaña que trabaja en ese worktree.
        if let Some(dir) = go_to {
            let key = same_path_key(&dir);
            let there = |t: &Tab| {
                t.worktree
                    .as_deref()
                    .is_some_and(|p| same_path_key(p) == key)
            };
            if let Some(i) = self.tabs.iter().position(there) {
                self.active = i;
            }
        }
        for msg in fg_toasts {
            self.show_toast(msg);
        }
        if let Some((repo, root, context)) = fg_orchestrate {
            self.open_orchestrate_with_context(ctx, repo, root, context);
        }
        self.watch_config(ctx);
        self.collect_alerts(ctx);
        // Resultado de buscar actualizaciones a mano.
        match self.updater.state() {
            UpdateState::UpToDate if self.update_asked => {
                self.show_toast(tf(
                    "Orion está al día ({versión})",
                    &[("versión", update::CURRENT)],
                ));
                self.update_asked = false;
            }
            UpdateState::CheckFailed(e) if self.update_asked => {
                self.show_toast(tf("Actualización: {error}", &[("error", &e.to_string())]));
                self.update_asked = false;
                self.updater.dismiss();
            }
            // Instalar siempre lo pediste con un clic: el error se muestra siempre.
            UpdateState::Failed(e) => {
                self.show_toast(tf("Actualización: {error}", &[("error", &e.to_string())]));
                self.updater.dismiss();
            }
            _ => {}
        }
        // El título de la ventana sigue al del panel con foco.
        let title = format!("{} — Orion", self.tabs[self.active].title());
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.frame_stats.record(frame);
        let ctx = ui.ctx().clone();
        // Si la app lo pidió (ESC[?1004h, ej. vim), avisarle cuando la ventana gana o pierde el foco.
        let focused = ui.input(|i| i.focused);
        if focused != self.focused
            && let Some(session) = self.session()
            && session.term.mode().contains(TermMode::FOCUS_IN_OUT)
        {
            session.write(if focused { b"\x1b[I" } else { b"\x1b[O" });
        }
        if focused && !self.focused {
            motion::follow_system(&ctx);
        }
        self.focused = focused;
        // El mismo reloj y la misma curva que el panel de egui (`Panel::show_collapsible`), y antes
        // que él: los dos terminan de deslizarse en el mismo frame.
        self.sidebar_shown =
            ctx.animate_bool_responsive(egui::Id::unique("barra-lateral"), !self.sidebar_hidden);

        // Archivos arrastrados: las fuentes se instalan; el resto se escribe como rutas, como un pegado.
        let dropped: Vec<PathBuf> = ui.input(|i| {
            let files = i.raw.dropped_files.iter();
            files.map(|f| f.path().to_path_buf()).collect()
        });
        let (fonts, others): (Vec<_>, Vec<_>) = dropped
            .into_iter()
            .partition(|p| is_font_file(&p.to_string_lossy()));
        for path in fonts {
            self.font_dropped(&ctx, &path);
        }
        if !others.is_empty()
            && let Some(session) = self.session()
        {
            let shell = &crate::pty::SHELLS[session.kind];
            let paths: Vec<String> = others
                .iter()
                .map(|p| shell.quote_path(&p.to_string_lossy()))
                .collect();
            let bracketed = session.term.mode().contains(TermMode::BRACKETED_PASTE);
            session.write(&crate::input::paste_bytes(
                &format!("{} ", paths.join(" ")),
                bracketed,
            ));
        }

        self.usage.poll(&ctx, self.orchestrate.worktrees());
        let usage_alert = self
            .usage
            .update_limits(&self.settings.daily_limits, &self.settings.prices);

        // Pestañas y paneles: barra lateral y atajos.
        let shortcut = if self.menu.open {
            None
        } else {
            self.shortcuts(ui)
        };
        titlebar::resize_borders(&ctx);
        let bar = self.title_bar(ui);
        let (menu_bar, menu_toggle) = self.menu_bar(&ctx);
        if let Some(action) = menu_bar.or(self.tab_sidebar(ui)).or(bar).or(shortcut) {
            self.apply_action(&ctx, action);
        }
        let empty = self.tabs.is_empty();

        // Ctrl+, (Cmd+, en Mac) abre o cierra la configuración; Escape la cierra.
        let (toggle, escape) = ui.input(|i| {
            let toggle = i.modifiers.command && i.key_pressed(egui::Key::Comma);
            (toggle, i.key_pressed(egui::Key::Escape))
        });
        let toggle = toggle || menu_toggle;
        if toggle && !self.menu.open {
            self.open_menu();
        } else if self.menu.open && (toggle || escape) {
            self.menu.open = false;
        } else if !self.menu.open
            && !self.palette.open
            && !self.project.open
            && self.close_ask.is_none()
            && !sidebar::renaming(&ctx)
            && !toggle
            && let Some(session) = self.session()
        {
            // En una pestaña Grafo u Orquestador no hay shell (`session` es None, y no comparten
            // la vista con una terminal): el teclado queda para la vista y su campo de texto.
            session.send_input(ui);
        }
        // Con el menú o la paleta abiertos, el teclado es para ellos, no para la shell.

        let area = ui.available_rect_before_wrap();
        if empty {
            if let Some(action) = self.draw_home(ui, area) {
                self.apply_action(&ctx, action);
            }
        } else if self.draw_panes(ui, area) {
            self.open_menu();
        }
        if let Some(alert) = usage_alert {
            self.show_toast(alert);
        }
        // El aviso se dibuja en una capa alta; su X lo borra.
        let closed =
            (self.toast.as_ref()).is_some_and(|toast| render::draw_toast(&ctx, area, toast));
        if closed {
            self.toast = None;
        }
        if let Some(perf) = &mut self.perf {
            // cpu_usage es del frame anterior (este todavía no terminó).
            perf.frame(frame.info().cpu_usage.unwrap_or(0.0));
            let text = tf(
                "{ms} ms/frame · {fps} frames/s",
                &[
                    ("ms", &format!("{:.1}", perf.avg_ms)),
                    ("fps", &perf.fps.to_string()),
                ],
            );
            let font = egui::FontId::monospace(12.0);
            let pos = area.right_top() + egui::vec2(-10.0, 6.0);
            let color = theme().ansi[3];
            ui.painter()
                .text(pos, egui::Align2::RIGHT_TOP, text, font, color);
            // Para que el contador se actualice aunque no pase nada.
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        self.settings_window(&ctx);
        if let Some(action) = self.review_window(&ctx) {
            self.apply_action(&ctx, action);
        }
        self.advance_plan(&ctx);
        self.finish_worktrees();
        if let Some((dir, choices, worktree)) = self.project_window(&ctx) {
            for choice in choices {
                self.launch_project(&ctx, dir.clone(), choice, worktree);
            }
        }
        // Al final: una acción de la paleta (ej. cerrar la última pestaña) puede cerrar la ventana.
        if let Some(action) = self.palette_window(&ctx) {
            self.apply_action(&ctx, action);
        }
        // La X, Alt+F4 o Cmd+Q con un agente trabajando: no se cierra hasta que lo confirmes.
        let close = ctx.input(|i| i.viewport().close_requested());
        if close && !self.quit_confirmed && self.tabs.iter().any(working) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close_ask = Some(CloseAsk::App);
        }
        self.close_window(&ctx);
    }
}

/// Lo que espera confirmación en `close_window`.
#[derive(Clone, Copy)]
enum CloseAsk {
    App,
    /// El `id` de la pestaña (su índice cambia si se cierran otras).
    Tab(u64),
}

/// Si el agente de la pestaña sigue abierto: cerrarla lo corta a mitad de lo que hace.
fn working(tab: &Tab) -> bool {
    matches!(
        tab.agent_status(),
        Some(AgentStatus::Starting | AgentStatus::Running)
    )
}

impl Orion {
    /// «Hay agentes trabajando»: cancelar o cerrar igual. Hay que llamarla en cada frame (anima
    /// la entrada y la salida).
    fn close_window(&mut self, ctx: &egui::Context) {
        let ask = self.close_ask;
        if !overlay::visible(ctx, "cerrar-con-agentes", ask.is_some()) {
            return;
        }
        let text = match ask {
            Some(CloseAsk::Tab(_)) => t(
                "El agente de esta pestaña sigue trabajando. Si la cierras, se corta a mitad de lo que hace y no commitea lo que lleva.",
            )
            .to_string(),
            _ => tf(
                "{n} agente(s) siguen trabajando. Si cierras Orion, se cortan a mitad de lo que hacen y no commitean lo que llevan.",
                &[("n", &self.tabs.iter().filter(|t| working(t)).count().to_string())],
            ),
        };
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let (mut cancel, mut confirm) = (escape, false);
        let shown = overlay::show(
            ctx,
            "cerrar-con-agentes",
            ask.is_some(),
            460.0,
            overlay::SHEET_TOP,
            |ui| {
                let top = overlay::header(ui, t("Hay agentes trabajando"), "", t("Cancelar (Esc)"));
                cancel |= top.close;
                overlay::divider(ui);
                egui::Frame::new()
                    .inner_margin(overlay::PAD)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        overlay::paragraph(ui, &text, overlay::dim_text());
                    });
                overlay::divider(ui);
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(overlay::PAD, 12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.set_height(34.0);
                            let button = overlay::Button::new(t("Cancelar"), overlay::Kind::Ghost);
                            cancel |= button.show(ui).clicked();
                            let right = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(right, |ui| {
                                let button =
                                    overlay::Button::new(t("Cerrar igual"), overlay::Kind::Primary);
                                confirm = button.show(ui).clicked();
                            });
                        });
                    });
            },
        );
        if cancel || shown.is_some_and(|s| s.clicked_outside) {
            self.close_ask = None;
        }
        if !confirm {
            return;
        }
        self.close_ask = None;
        match ask {
            Some(CloseAsk::App) => {
                self.quit_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(CloseAsk::Tab(id)) => {
                if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                    self.close_tab(ctx, i);
                }
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(view: &Option<Split<u64>>) -> Vec<u64> {
        view.as_ref()
            .map(|v| v.leaves().into_iter().copied().collect())
            .unwrap_or_default()
    }

    #[test]
    fn a_custom_name_replaces_the_automatic_title() {
        assert_eq!(row_title(Some("Mi API"), "claude · api".into()), "Mi API");
        assert_eq!(row_title(None, "claude · api".into()), "claude · api");
    }

    #[test]
    fn an_empty_name_goes_back_to_the_automatic_title() {
        assert_eq!(custom_name("  Mi API  "), Some("Mi API".into()));
        assert_eq!(custom_name(""), None);
        assert_eq!(custom_name("   "), None);
    }

    #[test]
    fn closing_removes_only_a_worktree_without_work() {
        let repo = std::env::temp_dir().join(format!("orion-close-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| crate::agents::git(&repo, args).unwrap();
        git(&["init", "-q"]);
        git(&["config", "user.name", "orion"]);
        git(&["config", "user.email", "orion@example.com"]);
        git(&["commit", "-q", "--allow-empty", "-m", "base"]);
        let (empty, busy) = (repo.join("vacio"), repo.join("ocupado"));
        for (path, branch) in [(&empty, "orion/vacio"), (&busy, "orion/ocupado")] {
            git(&[
                "worktree",
                "add",
                "-q",
                "-b",
                branch,
                &path.to_string_lossy(),
            ]);
        }
        std::fs::write(busy.join("nuevo.txt"), "trabajo").unwrap();

        assert_eq!(drop_empty_worktree(&repo, &empty), None);
        assert!(!empty.exists());
        assert!(drop_empty_worktree(&repo, &busy).is_some());
        assert!(busy.join("nuevo.txt").exists());
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn a_tab_from_the_sidebar_takes_the_place_of_the_focused_pane() {
        let mut view = Some(Split::new(1));
        view.as_mut().unwrap().split(1, true, 2).unwrap(); // 1 | 2
        let mut stash = None;
        let terminal = |_| true;
        // Ya se ve: no cambia nada.
        arrange_view(&mut view, &mut stash, 2, 1, terminal);
        assert_eq!(ids(&view), [1, 2]);
        // La 3 entra donde estaba la 2, que tenía el foco.
        arrange_view(&mut view, &mut stash, 2, 3, terminal);
        assert_eq!(ids(&view), [1, 3]);
    }

    #[test]
    fn a_graph_goes_alone_and_the_split_comes_back() {
        let mut view = Some(Split::new(1));
        view.as_mut().unwrap().split(1, true, 2).unwrap(); // 1 | 2
        let mut stash = None;
        let terminal = |id| id != 9; // la 9 es un Grafo
        arrange_view(&mut view, &mut stash, 2, 9, terminal);
        assert_eq!(ids(&view), [9]);
        assert_eq!(ids(&stash), [1, 2]);
        // Volver a una de las terminales trae la vista entera.
        arrange_view(&mut view, &mut stash, 9, 1, terminal);
        assert_eq!(ids(&view), [1, 2]);
        assert!(stash.is_none());
        // Desde el Grafo a otra terminal: va sola y la vista guardada se olvida.
        arrange_view(&mut view, &mut stash, 1, 9, terminal);
        arrange_view(&mut view, &mut stash, 9, 3, terminal);
        assert_eq!(ids(&view), [3]);
        assert!(stash.is_none());
    }

    #[test]
    fn dropping_shows_where_each_terminal_ends_up() {
        let inner = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 200.0));
        let mut view = Split::new(1);
        view.split(1, true, 2).unwrap(); // 1 | 2
        let terminal = |_| true;
        // Una tercera: al lado o en lugar de cualquiera, sin layouts repetidos.
        let options = drop_options(&view, 3, inner, true, terminal);
        assert!(
            options
                .iter()
                .all(|o| o.layout.len() == 3 || o.side.is_none())
        );
        let layouts: Vec<_> = options.iter().map(|o| &o.layout).collect();
        for (i, a) in layouts.iter().enumerate() {
            assert!(layouts[i + 1..].iter().all(|b| b != a));
        }
        // Junto al borde izquierdo cae en el tercio de la izquierda; en el medio de la mitad
        // izquierda, en lugar de la 1.
        let left = pick_drop(&options, egui::pos2(10.0, 100.0)).unwrap();
        assert_eq!((left.target, left.side), (1, Some(Side::Left)));
        let middle = pick_drop(&options, egui::pos2(100.0, 100.0)).unwrap();
        assert_eq!((middle.target, middle.side), (1, None));
        // Sin lugar (ya hay 4): solo en lugar de otra.
        let full = drop_options(&view, 3, inner, false, terminal);
        assert!(full.iter().all(|o| o.side.is_none()));
        // Mover la 2 a su propio lugar no es una opción: la vista quedaría igual.
        let own = drop_options(&view, 2, inner, true, terminal);
        assert!(own.iter().all(|o| o.layout != {
            let mut now = Vec::new();
            view.layout(inner, PANE_GAP, &mut now);
            now
        }));
    }

    #[test]
    fn closing_tabs_keeps_the_right_one_active() {
        // 4 pestañas, la activa es la 2.
        assert_eq!(active_after_close(2, 0, 3), 1); // cerré una de la izquierda: se corre
        assert_eq!(active_after_close(2, 3, 3), 2); // cerré una de la derecha: no cambia
        assert_eq!(active_after_close(2, 2, 3), 2); // cerré la activa: queda la de su derecha
        assert_eq!(active_after_close(3, 3, 3), 2); // cerré la activa y era la última: la de la izquierda
    }

    #[test]
    fn tabs_are_grouped_by_repo_with_loose_terminals_last() {
        let (a, b) = (PathBuf::from("/a"), PathBuf::from("/b"));
        // abiertas: terminal, a, b, a, terminal
        let repos = [None, Some(&a), Some(&b), Some(&a), None];
        let plain = [Slot::Terminal; 5];
        assert_eq!(grouped_order(&repos, &plain, &[]), vec![1, 3, 2, 0, 4]);
        assert_eq!(
            grouped_order(&[None, None], &[Slot::Terminal; 2], &[]),
            vec![0, 1]
        );
    }

    #[test]
    fn a_child_tab_goes_right_after_its_parent() {
        let a = PathBuf::from("/a");
        // abiertas: agente 1, agente 2, la terminal del repo y la de prueba del agente 1.
        let repos = [Some(&a); 4];
        let slots = [Slot::Agent, Slot::Agent, Slot::Terminal, Slot::Agent];
        let parents = [None, None, None, Some(0)];
        assert_eq!(grouped_order(&repos, &slots, &parents), vec![0, 3, 1, 2]);
        // Sin padre (se cerró) vuelve a ser una pestaña más, al final de las ramas.
        assert_eq!(grouped_order(&repos, &slots, &[None; 4]), vec![0, 1, 3, 2]);
    }

    #[test]
    fn several_children_stay_under_their_parent_in_opening_order() {
        let a = PathBuf::from("/a");
        // abiertas: agente 1, agente 2, la terminal del repo, y luego tres terminales: una del
        // agente 1, una del agente 2 (entre medio) y otra del agente 1. Todas van bajo su padre.
        let repos = [Some(&a); 6];
        let slots = [
            Slot::Agent,
            Slot::Agent,
            Slot::Terminal,
            Slot::Agent,
            Slot::Agent,
            Slot::Agent,
        ];
        let parents = [None, None, None, Some(0), Some(1), Some(0)];
        assert_eq!(
            grouped_order(&repos, &slots, &parents),
            vec![0, 3, 5, 1, 4, 2]
        );
    }

    #[test]
    fn inside_a_repo_the_agents_go_before_its_terminals() {
        let a = PathBuf::from("/a");
        // abiertas: una rama de agente, la terminal del repo, otra rama.
        let repos = [Some(&a), Some(&a), Some(&a)];
        let slots = [Slot::Agent, Slot::Terminal, Slot::Agent];
        assert_eq!(
            grouped_order(&repos, &slots, &[]),
            vec![0, 2, 1],
            "primero las ramas, en el orden en que se abrieron, y después la terminal del repo"
        );
    }

    #[test]
    fn the_reserved_tabs_go_first_in_their_order_even_when_opened_later() {
        let (a, b) = (PathBuf::from("/a"), PathBuf::from("/b"));
        // abiertas: terminal de a, agente de a, orquestador de a, terminal de b, grafo de a,
        // mapa de a.
        let repos = [Some(&a), Some(&a), Some(&a), Some(&b), Some(&a), Some(&a)];
        let slots = [
            Slot::Terminal,
            Slot::Agent,
            Slot::Orchestrate,
            Slot::Terminal,
            Slot::Graph,
            Slot::FileGraph,
        ];
        assert_eq!(
            grouped_order(&repos, &slots, &[]),
            vec![5, 4, 2, 1, 0, 3],
            "mapa, grafo y orquestador; después los agentes y al final las terminales"
        );
    }

    #[test]
    fn only_the_repo_map_and_the_project_views_take_a_reserved_slot() {
        let repo = PathBuf::from("/a");
        let mut orchestrate = Tab::orchestrate(repo.clone());
        assert_eq!(orchestrate.slot(), Slot::Orchestrate);
        let whole = Tab::file_graph(repo.clone(), Some(repo.clone()));
        assert_eq!(whole.slot(), Slot::FileGraph);
        // El mapa de un worktree es una pestaña más del repo.
        let branch = Tab::file_graph(repo.join(".orion/worktrees/x-1"), Some(repo.clone()));
        assert_eq!(branch.slot(), Slot::Terminal);
        // Sin repo no hay espacios reservados.
        orchestrate.repo = None;
        assert_eq!(orchestrate.slot(), Slot::Terminal);
    }

    #[test]
    fn only_loose_terminals_follow_their_cwd_to_a_repo() {
        let (a, b) = (PathBuf::from("/a"), PathBuf::from("/b"));
        let check = |worktree, agent, known, cwd: Option<&PathBuf>, checked: Option<&PathBuf>| {
            repo_to_check(
                worktree,
                agent,
                known,
                cwd.map(|p| p.as_path()),
                checked.map(|p| p.as_path()),
            )
            .map(PathBuf::from)
        };
        let loose = |cwd, checked| check(false, false, false, cwd, checked);
        assert_eq!(loose(Some(&a), None), Some(a.clone())); // primer cwd
        assert_eq!(loose(Some(&b), Some(&a)), Some(b.clone())); // hizo cd
        assert_eq!(loose(Some(&a), Some(&a)), None); // mismo cwd: sin git
        assert_eq!(loose(None, Some(&a)), None); // la shell no avisa cwd
        assert_eq!(check(true, false, true, Some(&b), Some(&a)), None); // worktree: fijo
        // Y aunque no se sepa: también una pestaña que espera su worktree, que todavía está en
        // la carpeta en que arrancó la shell.
        assert_eq!(check(true, false, false, Some(&b), Some(&a)), None);
        assert_eq!(check(false, true, true, Some(&b), Some(&a)), None); // agente con repo: fijo
        // Un agente que nació sin repo (se abrió sin saber la carpeta) lo busca una vez.
        assert_eq!(check(false, true, false, Some(&b), None), Some(b.clone()));
    }

    #[test]
    fn a_title_that_says_what_the_agent_is_doing() {
        let home = PathBuf::from("/Users/ana/code");
        let cwd = Some(home.as_path());
        let says = |title| says_what_it_does(title, Some("Codex"), cwd);
        assert!(says("Responder al mensaje de Ana")); // lo que puso el agente
        assert!(!says("Codex")); // su nombre: ya está en la fila
        assert!(!says("codex")); // igual, aunque cambie la caja
        assert!(!says("◐ Codex")); // y aunque le pongan el símbolo que gira
        assert!(!says("code")); // la carpeta: tampoco es noticia
        assert!(!says("~/code/orion")); // ni una ruta
        assert!(!says("  ")); // ni nada
        assert!(!says("zsh")); // ni el nombre de la shell
        assert!(!says("pwsh.exe"));
    }

    #[test]
    fn the_agent_title_drops_the_folder_it_carries_behind() {
        let dir = PathBuf::from("/Users/ana/code");
        let cwd = Some(dir.as_path());
        let title = "Saluda al usuario | code";
        assert_eq!(without_folder(title, cwd), "Saluda al usuario");
        // Solo si lo de atrás es la carpeta: una barra en medio de la tarea no se toca.
        assert_eq!(without_folder("Arregla a | b", cwd), "Arregla a | b");
        assert_eq!(without_folder("Saluda | code", None), "Saluda | code");
    }

    #[test]
    fn a_tab_names_its_agent_unless_the_title_already_does() {
        assert_eq!(tab_label(None, "benja"), "benja");
        assert_eq!(tab_label(Some("Codex"), "orion-1"), "Codex · orion-1");
        assert_eq!(tab_label(Some("OpenCode"), "OpenCode"), "OpenCode");
    }

    #[test]
    fn a_tab_gets_the_logo_of_its_agent() {
        let logo = agent_logo;
        // Pestaña que abrió Orion: por el comando, aunque corra con argumentos.
        let launched = Some("codex 'arregla el test'");
        assert_eq!(logo(None, launched, "orion"), Some(Logo::Codex));
        assert_eq!(logo(None, Some("mi-agente"), "orion"), Some(Logo::Generic));
        // Abierto a mano; y lo que corre ahora manda sobre lo que se lanzó.
        assert_eq!(logo(Some("aider"), None, "orion"), Some(Logo::Aider));
        assert_eq!(logo(Some("gemini"), launched, "x"), Some(Logo::Gemini));
        assert_eq!(logo(Some("git log"), launched, "x"), Some(Logo::Codex));
        // Sin bloques, queda el título.
        assert_eq!(logo(None, None, "✳ Claude Code"), Some(Logo::Claude));
        // Una terminal cualquiera no lleva logo, ni una carpeta que se llame parecido.
        assert_eq!(logo(Some("cargo build"), None, "orion"), None);
        assert_eq!(logo(None, None, "codex"), None);
        assert_eq!(plain_title("⠋ OpenCode"), "OpenCode");
        assert_eq!(plain_title("~/code"), "~/code");
        assert_eq!(plain_title("✳"), "✳");
    }

    #[test]
    fn profile_choice_reads_the_agents_settings() {
        let mut settings = Settings::default();
        settings.agents.push(crate::config::Agent {
            name: "Mi agente".into(),
            id: None,
            use_for: None,
            executor: None,
            command: "mi-agente".into(),
            worktree: true,
        });
        let choice = AgentChoice::Profile(0);
        assert_eq!(choice.name(&settings), "Mi agente");
        assert_eq!(choice.command(&settings), "mi-agente");
        assert!(choice.worktree(&settings, false)); // el perfil lo pide
        assert!(!AgentChoice::Provider(0).worktree(&settings, false)); // primero en la carpeta
        assert!(AgentChoice::Provider(0).worktree(&settings, true)); // el repo ya está ocupado
    }

    #[test]
    fn file_graph_tab_properties_and_title() {
        let root = PathBuf::from("/repo/src");
        let repo = Some(PathBuf::from("/repo"));
        let tab_in_repo = Tab::file_graph(root.clone(), repo);
        assert_eq!(tab_in_repo.title(), "Mapa de archivos");
        assert!(tab_in_repo.panes().is_none());

        let tab_loose = Tab::file_graph(root, None);
        assert_eq!(tab_loose.title(), "Mapa · src");
        assert!(tab_loose.panes().is_none());
    }
}
