//! El orquestador, en su pestaña: escribes la tarea, Claude Code la planifica en un hilo aparte,
//! revisas y editas las subtareas, sus modelos y sus dependencias, y con un clic se abre una pestaña
//! de agente por cada una.
//! Las que dependen de otras (`after`) esperan: arrancan, desde las ramas de aquellas, cuando sus
//! agentes terminan (los cierras con /exit) y dejaron commits. Si el repo tiene `.orion/check`, la
//! comprobación corre antes; luego la tarjeta pasa a «Por revisar» con sus commits y su
//! `diff --stat`, y puedes aprobar, pedir cambios o descartar. Al aprobarlas todas, «Integrar»
//! fusiona sus ramas en una `feat/…` nueva, por rondas. «Revisar cambios» abre el diff entero de
//! una subtarea (`review`), y una ronda con «Aprobar sola» se aprueba sin esperarte.
//! Hay un orquestador por proyecto (repo raíz), cada uno con su tarea, su planificación y su plan,
//! y una pestaña por proyecto (`Content::Orchestrate`, como el Grafo) que lo muestra. El estado
//! vive en `Orchestrators`, no en la pestaña: todos avanzan en cada frame aunque su pestaña no se
//! vea o esté cerrada, y reabrirla muestra el plan igual.
//! Cada repo recuerda entre sesiones su planificador y sus ejecutores apagados, con o sin plan.

mod cleanup;
mod graph;
mod review;
mod view;
pub(super) use view::{display_name, group_name, member_group};

use super::session::save_pasted_image;
use super::{AgentStatus, AgentWatch, Content, Orion, Tab, folder_name, same_path_key};
use crate::agents::BranchSummary;
use crate::file_graph::FileGraph;
use crate::i18n::{t, tf};
use crate::orchestrator::{
    Attachment, Dep, Gate, MAX_SUBTASKS, Planner, Prepared, Subtask, TASK_PROMPT, add_subtask,
    agent_command, dependency_notes, forbid_parallel, gate, has_commits, launch_blocker, map_files,
    prepare_worktree, project_check, project_instructions, project_run, remove_subtask, run_check,
    suggest_executors, task_text, toggle_dependency, waits, with_attachments, write_task,
};
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use view::Intent;

#[derive(Clone)]
enum Step {
    Writing,
    Planning,
    /// El plan, los ids de los ejecutores instalados que se le ofrecieron (para cambiar el de cada
    /// subtarea), una nota de cuáles no se ofrecieron y por qué, y el mapa de archivos (si las
    /// subtareas nombran alguno) para avisar de choques.
    Ready(Vec<Subtask>, Vec<String>, String, Option<Arc<FileGraph>>),
    Failed(String),
}

/// Cómo va una subtarea de un plan lanzado.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
enum Run {
    /// Espera a sus dependencias.
    Waiting,
    /// Su agente está abierto en el panel `pane` (un id estable); `base` es el commit del que partió.
    Working {
        pane: u64,
        branch: String,
        base: String,
    },
    /// Su agente terminó: con qué código y si dejó commits propios (mirado al terminar; con
    /// «Reintentar» se vuelve a mirar).
    Done {
        branch: String,
        base: String,
        code: Option<i32>,
        commits: bool,
    },
    /// Su agente terminó bien y dejó commits, pero nadie revisó su trabajo: las que dependen de
    /// ella esperan a «Aprobar». `pane` es su pestaña, para «Pedir cambios»; `None` si ya no la
    /// tiene (se cerró, o el plan se leyó del disco y los ids de pestaña empezaron de nuevo).
    Review {
        pane: Option<u64>,
        branch: String,
        base: String,
    },
    /// Se cerró su pestaña antes de que el agente terminara.
    Closed { branch: String, base: String },
    /// Terminó bien y su comprobación (`.orion/check`) corre en un hilo. `pane` es su pestaña, para
    /// la revisión que viene después.
    Checking {
        pane: Option<u64>,
        branch: String,
        base: String,
    },
    /// Su comprobación falló, con el final de su salida. Bloquea a las que dependen de ella; al
    /// reintentar, vuelve a comprobar y a revisión; con «Pedir cambios», su agente la corrige.
    CheckFailed {
        pane: Option<u64>,
        branch: String,
        base: String,
        output: String,
    },
    /// No arrancó, y por qué.
    Blocked(String),
}

impl Run {
    fn dep(&self) -> Dep {
        match self {
            Run::Waiting | Run::Working { .. } | Run::Review { .. } | Run::Checking { .. } => {
                Dep::Pending
            }
            Run::CheckFailed { .. } => Dep::CheckFailed,
            &Run::Done { code, commits, .. } => Dep::Done { code, commits },
            Run::Closed { .. } => Dep::Closed,
            Run::Blocked(_) => Dep::Blocked,
        }
    }

    /// Terminó su agente: a revisión si salió bien y dejó commits, si no `Done` (que bloquea).
    fn finished(pane: u64, branch: String, base: String, code: Option<i32>, commits: bool) -> Run {
        if matches!(code, Some(0) | None) && commits {
            Run::Review {
                pane: Some(pane),
                branch,
                base,
            }
        } else {
            Run::Done {
                branch,
                base,
                code,
                commits,
            }
        }
    }

    /// «Aprobar» (a mano, o sola en una ronda automática): una por revisar pasa a terminada y
    /// libera a las que dependen de ella. Devuelve si estaba por revisar.
    fn approve(&mut self) -> bool {
        let Run::Review { branch, base, .. } = self else {
            return false;
        };
        let (branch, base) = (std::mem::take(branch), std::mem::take(base));
        *self = Run::Done {
            branch,
            base,
            code: None,
            commits: true,
        };
        true
    }

    /// Terminó bien y dejó commits: no queda nada por hacer con ella.
    fn succeeded(&self) -> bool {
        matches!(self, Run::Done { .. }) && !self.can_retry()
    }

    /// Si se puede reintentar: quedó bloqueada, o terminó (o se cerró) de una forma que bloquea
    /// a las que dependen de ella.
    fn can_retry(&self) -> bool {
        match self {
            Run::Blocked(_) | Run::Closed { .. } | Run::CheckFailed { .. } => true,
            Run::Done { .. } => matches!(gate(&[("", self.dep())]), Gate::Blocked(_)),
            Run::Waiting | Run::Working { .. } | Run::Review { .. } | Run::Checking { .. } => false,
        }
    }

    /// «Reintentar». Una bloqueada vuelve a esperar a sus dependencias. Una que terminó, se
    /// cerró o no pasó la comprobación se da por terminada (su código ya no cuenta) y se vuelve
    /// a mirar si su rama tiene commits: pueden haber llegado después, por ejemplo si el agente
    /// se cortó y el commit se hizo a mano. Con commits va a revisión (y `start_check` la
    /// comprueba antes): nunca se aprueba sola. `commits(base, rama)` es `has_commits`.
    fn retry(&mut self, commits: impl FnOnce(&str, &str) -> bool) {
        let pane = match self {
            Run::Blocked(_) => {
                *self = Run::Waiting;
                return;
            }
            Run::Done { .. } | Run::Closed { .. } => None,
            Run::CheckFailed { pane, .. } => *pane,
            Run::Waiting | Run::Working { .. } | Run::Review { .. } | Run::Checking { .. } => {
                return;
            }
        };
        if let Run::Done { branch, base, .. }
        | Run::Closed { branch, base }
        | Run::CheckFailed { branch, base, .. } = self
        {
            let commits = commits(base, branch);
            let (branch, base) = (std::mem::take(branch), std::mem::take(base));
            *self = if commits {
                Run::Review { pane, branch, base }
            } else {
                Run::Done {
                    branch,
                    base,
                    code: None,
                    commits,
                }
            };
        }
    }

    /// La rama de su worktree, si llegó a arrancar.
    fn branch(&self) -> Option<&str> {
        match self {
            Run::Working { branch, .. }
            | Run::Review { branch, .. }
            | Run::Done { branch, .. }
            | Run::Closed { branch, .. }
            | Run::Checking { branch, .. }
            | Run::CheckFailed { branch, .. } => Some(branch),
            Run::Waiting | Run::Blocked(_) => None,
        }
    }

    /// La pestaña del agente de esta subtarea, si sigue asociada.
    fn pane(&self) -> Option<u64> {
        match self {
            Run::Working { pane, .. } => Some(*pane),
            Run::Review { pane, .. }
            | Run::Checking { pane, .. }
            | Run::CheckFailed { pane, .. } => *pane,
            Run::Done { .. } | Run::Closed { .. } | Run::Waiting | Run::Blocked(_) => None,
        }
    }

    /// Lo que muestra la pestaña, y si es un problema.
    fn label(&self, title: &str) -> (String, bool) {
        match self {
            Run::Waiting => (t("esperando").into(), false),
            Run::Working { .. } => (t("trabajando").into(), false),
            Run::Review { .. } => (t("por revisar").into(), false),
            Run::Blocked(why) => (tf("bloqueada: {why}", &[("why", why.as_str())]), true),
            Run::Checking { .. } => (t("comprobando").into(), false),
            Run::CheckFailed { output, .. } => (
                tf(
                    "no pasó la comprobación:\n{output}",
                    &[("output", output.as_str())],
                ),
                true,
            ),
            // Terminó o se cerró: el mismo motivo que verían las que dependen de ella.
            finished => match gate(&[(title, finished.dep())]) {
                Gate::Blocked(why) => (why, true),
                _ => (t("lista").into(), false),
            },
        }
    }
}

/// El lado mayor de la miniatura de una imagen pegada, en píxeles.
const THUMB: usize = 240;

/// La miniatura de una imagen pegada. Se arma al pegar, desde la imagen que ya está en memoria
/// (no se vuelve a leer el PNG), y la textura recién se sube la primera vez que se mira: pegar y
/// no pasar el mouse no gasta memoria de video.
pub(super) enum Thumb {
    Pixels(egui::ColorImage),
    Texture(egui::TextureHandle),
}

impl Thumb {
    /// Su textura, que se crea la primera vez.
    pub(super) fn texture(&mut self, ctx: &egui::Context) -> &egui::TextureHandle {
        if let Self::Pixels(pixels) = self {
            let pixels = std::mem::take(pixels);
            *self = Self::Texture(ctx.load_texture("miniatura", pixels, Default::default()));
        }
        match self {
            Self::Texture(texture) => texture,
            Self::Pixels(_) => unreachable!("se acaba de subir"),
        }
    }
}

/// Una copia de `image` con su lado mayor en `max` píxeles como mucho, promediando un puñado de
/// muestras por píxel: alcanza para una miniatura y no recorre los millones de píxeles de una
/// captura (cuesta lo mismo pegue lo que se pegue).
fn thumbnail(image: &egui::ColorImage, max: usize) -> egui::ColorImage {
    const SAMPLES: usize = 3;
    let [w, h] = image.size;
    if w == 0 || h == 0 {
        return egui::ColorImage::default();
    }
    let scale = (max as f32 / w.max(h) as f32).min(1.0);
    let (tw, th) = (
        ((w as f32 * scale).round() as usize).max(1),
        ((h as f32 * scale).round() as usize).max(1),
    );
    let mut pixels = Vec::with_capacity(tw * th);
    for y in 0..th {
        for x in 0..tw {
            let mut sum = [0u32; 4];
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let px = ((x * SAMPLES + sx) * w / (tw * SAMPLES)).min(w - 1);
                    let py = ((y * SAMPLES + sy) * h / (th * SAMPLES)).min(h - 1);
                    let c = image.pixels[py * w + px];
                    for (acc, v) in sum.iter_mut().zip(c.to_array()) {
                        *acc += u32::from(v);
                    }
                }
            }
            let n = (SAMPLES * SAMPLES) as u32;
            let [r, g, b, a] = sum.map(|v| (v / n) as u8);
            // Promediar premultiplicados da otro premultiplicado.
            pixels.push(egui::Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    egui::ColorImage::new([tw, th], pixels)
}

/// El orquestador de un proyecto.
pub(super) struct Orchestrate {
    task: String,
    /// Lo adjuntado a la tarea (imágenes pegadas o elegidas, archivos, carpetas, documentos y
    /// enlaces), en el orden en que llegó.
    attachments: Vec<Attachment>,
    /// Las que se están guardando en un hilo: cada una llega por su canal con la ruta de su PNG,
    /// y trae ya su miniatura.
    pasting: Vec<(Receiver<PathBuf>, egui::ColorImage)>,
    /// La miniatura de cada imagen adjunta, para verla al pasar el mouse por su nombre.
    thumbs: HashMap<PathBuf, Thumb>,
    /// El repo raíz donde se planifica y se crean los worktrees: identifica al orquestador.
    dir: PathBuf,
    /// Lo escribe el hilo que planifica. Cancelar pone uno nuevo: el hilo viejo escribe en el suyo y nadie lo mira.
    step: Arc<Mutex<Step>>,
    /// El `claude -p` que planifica: Cancelar lo corta para que no siga gastando uso.
    planner: Planner,
    /// El plan lanzado y cómo va cada subtarea; vacío = ninguno en curso.
    plan: Vec<(Subtask, Run)>,
    /// Índice en `orchestrator::all_planners()`: quién arma el plan.
    planner_model: usize,
    /// Copia de los favoritos de Configuración, al día en cada frame, para la pestaña.
    favorites: Vec<String>,
    /// El id del planificador que elegiste (None = ninguno todavía). Es lo que se guarda: si su
    /// CLI falta por un tiempo, `planner_model` pasa a otro sin olvidar tu elección.
    chosen: Option<String>,
    /// Los ejecutores que apagaste del equipo.
    excluded: HashSet<String>,
    /// La subtarea elegida: la que muestra el panel de la derecha (en el plan, para editarla).
    expanded: Option<usize>,
    /// Cuántos editores se abrieron: así cada uno estrena su historial de deshacer.
    editor: u32,
    /// El primer círculo elegido del grafo, a la espera del segundo.
    linking: Option<usize>,
    /// Cuándo empezó la planificación en curso.
    started: Option<Instant>,
    /// Un plan recuperado de la vez anterior no lanza nada hasta «Reanudar».
    paused: bool,
    /// Lo último guardado en orchestrate.json.
    saved: Vec<(Subtask, Run)>,
    /// Las ramas de agentes que siguen trabajando y ya tienen commits.
    committed: HashSet<String>,
    /// La búsqueda de esos commits en camino, y cuándo se pidió la última.
    checking: Option<Receiver<Vec<String>>>,
    checked: Instant,
    /// La subtarea cuyo worktree se está armando en un hilo, y por dónde llega.
    starting: Option<(usize, Receiver<Result<Prepared, String>>)>,
    /// Desde cuándo trabaja el agente de cada panel. No se guarda: un plan recuperado no la tiene.
    since: HashMap<u64, Instant>,
    /// «Limpiar» pedido: lo que se va a hacer, a la espera de que confirmes.
    cleanup: Option<cleanup::Cleanup>,
    /// «Limpiar» confirmado y corriendo en un hilo: su resultado llega por acá.
    cleaning: Option<Receiver<cleanup::Outcome>>,
    /// Los commits y el `diff --stat` de cada rama por revisar, por nombre de rama.
    /// Se calculan una vez por rama, en un hilo (ver `summarizing`).
    reviews: HashMap<String, BranchSummary>,
    /// Los resúmenes que se están armando en un hilo, por rama.
    summarizing: HashMap<String, Receiver<BranchSummary>>,
    /// «Integrar» en curso: su aviso llega por acá.
    integrating: Option<Receiver<(String, Option<String>)>>,
    /// Las comprobaciones en curso, por rama: cada hilo manda su resultado por su canal.
    checks: HashMap<String, Receiver<Result<(), String>>>,
    /// La revisión grande abierta: la pestaña la muestra en vez del plan.
    inspecting: Option<review::Inspect>,
    /// El nombre del plan lanzado: la primera línea de su tarea. Va a su fila de «Planes de este
    /// proyecto» cuando se termina de seguir.
    title: String,
    /// La rama `feat/…` donde se integró el plan, si se integró.
    integrated: Option<String>,
    /// Los planes que se dejaron de seguir, el último primero (se guardan con las preferencias).
    history: Vec<Past>,
    /// La rama actual y su último commit, para «Las ramas salen de…»: se leen en un hilo cada
    /// tanto (`refresh_head`), no en cada frame.
    head: Option<Head>,
    reading_head: Option<Receiver<Option<Head>>>,
    /// Cuándo se pidió la última lectura de `head`.
    head_at: Option<Instant>,
}

/// La rama actual del repo y su último commit.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Head {
    pub(super) branch: String,
    pub(super) hash: String,
    pub(super) subject: String,
}

/// Un plan que se dejó de seguir, para la lista de la pestaña.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Past {
    pub(super) title: String,
    pub(super) total: usize,
    pub(super) done: usize,
    /// La rama donde se integró, si se integró.
    #[serde(default)]
    pub(super) branch: Option<String>,
}

/// Cuántos planes pasados se recuerdan por proyecto.
const HISTORY: usize = 5;
/// Cada cuánto se vuelve a leer la rama actual y su último commit.
const HEAD_EVERY: Duration = Duration::from_secs(10);

impl Default for Orchestrate {
    fn default() -> Self {
        Self {
            task: String::new(),
            attachments: Vec::new(),
            pasting: Vec::new(),
            thumbs: HashMap::new(),
            dir: PathBuf::new(),
            step: Arc::new(Mutex::new(Step::Writing)),
            planner: Planner::default(),
            plan: Vec::new(),
            planner_model: 0,
            favorites: Vec::new(),
            chosen: None,
            excluded: HashSet::new(),
            expanded: None,
            editor: 0,
            linking: None,
            started: None,
            paused: false,
            saved: Vec::new(),
            committed: HashSet::new(),
            checking: None,
            checked: Instant::now(),
            starting: None,
            since: HashMap::new(),
            cleanup: None,
            cleaning: None,
            reviews: HashMap::new(),
            summarizing: HashMap::new(),
            integrating: None,
            checks: HashMap::new(),
            inspecting: None,
            title: String::new(),
            integrated: None,
            history: Vec::new(),
            head: None,
            reading_head: None,
            head_at: None,
        }
    }
}

/// Cada cuánto se mira si un agente que sigue trabajando ya hizo commit. En una ronda automática
/// es lo que tarda en pasar a la siguiente.
const CHECK_EVERY: Duration = Duration::from_secs(5);

/// Lo que elegiste en un proyecto.
#[derive(Clone, Default, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
struct Prefs {
    /// El id en `all_planners()` (no el índice: el orden puede cambiar).
    #[serde(default)]
    planner: Option<String>,
    /// Los ids de los ejecutores apagados.
    #[serde(default)]
    excluded: HashSet<String>,
    /// Los últimos planes que se dejaron de seguir, el último primero.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    history: Vec<Past>,
}

impl Prefs {
    /// Pasa los modelos de Claude guardados con versión a los de ahora, por familia. El plan no se
    /// toca: sus subtareas siguen con el modelo con que se planearon (ver `agent_command`).
    fn update_ids(&mut self, settings: &crate::config::Settings) {
        if let Some(new) = self
            .planner
            .as_deref()
            .and_then(crate::config::unversioned_claude)
        {
            self.planner = Some(new.into());
        }
        self.excluded = (self.excluded.drain())
            .map(|mut id| {
                settings.update_executor_id(&mut id);
                id
            })
            .collect();
    }
}

/// Lo que se guarda de cada proyecto en orchestrate.json (una lista), al lado de config.toml.
#[derive(serde::Serialize, serde::Deserialize)]
struct Stored {
    dir: PathBuf,
    /// Vacío = sin plan en curso: el proyecto está solo por sus preferencias.
    #[serde(default)]
    plan: Vec<(Subtask, Run)>,
    /// El nombre del plan en curso (`Orchestrate::title`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    title: String,
    #[serde(flatten)]
    prefs: Prefs,
}

/// El índice en `all_planners()` del planificador guardado; si no hay, ya no existe o no está
/// entre los `available` (instalados), el primero de ellos.
fn planner_index(id: Option<&str>, available: &[usize]) -> usize {
    let all = crate::orchestrator::all_planners();
    (available.iter().copied())
        .find(|&i| Some(all[i].id.as_str()) == id)
        .or_else(|| available.first().copied())
        .unwrap_or(0)
}

/// Lee orchestrate.json: una lista de proyectos o, del Orion de antes de los orquestadores por
/// proyecto, uno solo (así quien actualiza no pierde su plan).
#[cfg(test)]
fn parse_stored(text: &str) -> Vec<Stored> {
    split_stored(text).map_or_else(Vec::new, |(stored, _)| stored)
}

/// Lee orchestrate.json proyecto por proyecto: los que se entienden y, tal cual, los que no (de
/// otra versión de Orion, que conoce estados que esta no). Así uno raro no tira a todos, y los
/// que no se entienden se vuelven a escribir sin tocarlos. `None` si ni siquiera es JSON.
fn split_stored(text: &str) -> Option<(Vec<Stored>, Vec<serde_json::Value>)> {
    let values = match serde_json::from_str(text).ok()? {
        serde_json::Value::Array(values) => values,
        // El formato de antes: un solo proyecto.
        one @ serde_json::Value::Object(_) => vec![one],
        _ => return None,
    };
    let (mut stored, mut unread) = (Vec::new(), Vec::new());
    for value in values {
        match serde_json::from_value::<Stored>(value.clone()) {
            Ok(one) => stored.push(one),
            Err(_) => unread.push(value),
        }
    }
    Some((stored, unread))
}

fn stored_path() -> Option<PathBuf> {
    // Los tests no leen ni pisan el plan del usuario.
    if cfg!(test) {
        return None;
    }
    crate::config::config_path().map(|p| p.with_file_name("orchestrate.json"))
}

/// «Integrar»: fusiona las ramas del plan en `feat/<primera subtarea>`, por rondas y, dentro de
/// cada una, en el orden del plan. Devuelve lo que hay que avisar.
/// ponytail: el plan no guarda un nombre; se usa el título de su primera subtarea.
/// Corre en un hilo: son varias fusiones y con ramas grandes tardan.
fn integrate_plan(o: &Orchestrate, ctx: &egui::Context) -> Receiver<(String, Option<String>)> {
    let subtasks: Vec<&Subtask> = o.plan.iter().map(|(s, _)| s).collect();
    let rounds = view::rounds(&subtasks);
    let mut order: Vec<usize> = (0..o.plan.len()).collect();
    order.sort_by_key(|&i| rounds[i]);
    let branches: Vec<String> = (order.iter())
        .filter_map(|&i| o.plan[i].1.branch().map(String::from))
        .collect();
    let name = subtasks
        .first()
        .map_or("plan", |s| s.title.as_str())
        .to_string();
    let (tx, rx) = mpsc::channel();
    let (dir, ctx) = (o.dir.clone(), ctx.clone());
    std::thread::spawn(move || {
        let sent = match crate::agents::integrate(&dir, &name, &branches) {
            Ok(branch) => (
                tf(
                    "{n} integradas en {branch}, que quedó activa. Falta correr la comprobación, hacer push y abrir el PR; después, «Limpiar».",
                    &[("n", &branches.len().to_string()), ("branch", &branch)],
                ),
                Some(branch),
            ),
            Err(e) => (tf("No pude integrar: {e}", &[("e", &e)]), None),
        };
        let _ = tx.send(sent);
        ctx.request_repaint();
    });
    rx
}

/// Un plan leído del disco: los agentes que estaban trabajando ya no tienen pestaña.
fn interrupted(mut plan: Vec<(Subtask, Run)>) -> Vec<(Subtask, Run)> {
    for (_, run) in &mut plan {
        if let Run::Working { branch, base, .. } | Run::Checking { branch, base, .. } = run {
            *run = Run::Closed {
                branch: std::mem::take(branch),
                base: std::mem::take(base),
            };
        }
        // Los ids de pestaña vuelven a empezar al abrir Orion: el viejo podría ser el de otro agente.
        if let Run::Review { pane, .. } | Run::CheckFailed { pane, .. } = run {
            *pane = None;
        }
    }
    plan
}

/// Cómo va el plan lanzado de un proyecto, para su fila en la barra lateral.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Progress {
    /// Las subtareas que terminaron bien (`Run::succeeded`).
    pub(super) done: usize,
    pub(super) total: usize,
    /// Las que tienen a su agente trabajando o su comprobación corriendo.
    pub(super) working: usize,
    /// Es un plan recuperado que espera «Reanudar».
    pub(super) paused: bool,
}

/// Los orquestadores, uno por repo raíz en el orden en que se abrieron. Cada uno se ve en su
/// pestaña (`Content::Orchestrate`, que lo busca por `dir`); el estado vive acá, no en la
/// pestaña: cerrarla no pierde el plan.
#[derive(Default)]
pub(super) struct Orchestrators {
    list: Vec<Orchestrate>,
    /// Las preferencias por repo: sobreviven a que su orquestador se olvide o se cierre.
    prefs: Vec<(PathBuf, Prefs)>,
    /// Cambiaron y falta guardarlas.
    dirty: bool,
    /// Los proyectos de orchestrate.json que esta versión no entiende: se guardan tal cual.
    unread: Vec<serde_json::Value>,
    /// Qué avisar al abrir si algo de orchestrate.json no se pudo leer.
    unread_note: Option<String>,
}

impl Orchestrators {
    /// Si algún plan está armando el worktree de una subtarea (todavía sin pestaña).
    pub(super) fn starting(&self) -> bool {
        self.list.iter().any(|o| o.starting.is_some())
    }

    /// Si `pane` es el panel de una subtarea en marcha (`Run::Working`), devuelve `(k, i)`
    /// en `list[k].plan[i]` para poder marcarla terminada desde su propia pestaña.
    pub(super) fn working_subtask(&self, pane: u64) -> Option<(usize, usize)> {
        self.list.iter().enumerate().find_map(|(k, o)| {
            o.plan
                .iter()
                .position(|(_, run)| matches!(run, Run::Working { pane: p, .. } if *p == pane))
                .map(|i| (k, i))
        })
    }

    /// El repo del proyecto `k`.
    pub(super) fn dir(&self, k: usize) -> Option<&Path> {
        self.list.get(k).map(|o| o.dir.as_path())
    }

    /// Cómo va el plan lanzado en `dir`; None si no hay orquestador ahí o no lanzó nada.
    pub(super) fn progress(&self, dir: &Path) -> Option<Progress> {
        let o = &self.list[self.index_of(dir)?];
        if o.plan.is_empty() {
            return None;
        }
        let count = |f: fn(&Run) -> bool| o.plan.iter().filter(|(_, run)| f(run)).count();
        Some(Progress {
            done: count(Run::succeeded),
            total: o.plan.len(),
            working: count(|run| matches!(run, Run::Working { .. } | Run::Checking { .. })),
            paused: o.paused,
        })
    }

    /// Cómo va el orquestador de `dir` antes de lanzar un plan («planificando», «por revisar»…).
    pub(super) fn status(&self, dir: &Path) -> Option<&'static str> {
        self.list[self.index_of(dir)?].status()
    }

    /// Las preferencias de cada repo y los planes que quedaron sin terminar la última vez, cada
    /// uno en pausa.
    pub(super) fn restore(settings: &crate::config::Settings) -> Self {
        let Some(path) = stored_path() else {
            return Self::default();
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        match split_stored(&text) {
            Some((mut stored, unread)) => {
                (stored.iter_mut()).for_each(|s| s.prefs.update_ids(settings));
                let mut all = Self::from_stored(stored);
                if !unread.is_empty() {
                    all.unread_note = Some(tf(
                        "{n} proyecto(s) de orchestrate.json son de otra versión de Orion: se conservan sin abrirlos",
                        &[("n", &unread.len().to_string())],
                    ));
                }
                all.unread = unread;
                all
            }
            // Ni siquiera es JSON (se cortó al escribirse): una copia antes de pisarlo.
            None => {
                let copy = crate::config::back_up(&path);
                let note = match copy {
                    Some(copy) => tf(
                        "No pude leer orchestrate.json: quedó una copia en {copia}",
                        &[("copia", &copy.display().to_string())],
                    ),
                    None => {
                        t("No pude leer orchestrate.json: los planes guardados se perdieron").into()
                    }
                };
                Self {
                    unread_note: Some(note),
                    ..Self::default()
                }
            }
        }
    }

    /// El aviso de lo que no se pudo leer de orchestrate.json, una sola vez.
    pub(super) fn take_unread_note(&mut self) -> Option<String> {
        self.unread_note.take()
    }

    fn from_stored(stored: Vec<Stored>) -> Self {
        let mut all = Self::default();
        for stored in stored {
            if stored.prefs != Prefs::default() {
                all.prefs.push((stored.dir.clone(), stored.prefs));
            }
            if stored.plan.iter().any(|(_, run)| !run.succeeded()) {
                let plan = interrupted(stored.plan);
                let o = Orchestrate {
                    saved: plan.clone(),
                    plan,
                    title: stored.title,
                    paused: true,
                    ..all.new_for(stored.dir)
                };
                all.list.push(o);
            }
        }
        all
    }

    fn prefs_of(&self, dir: &Path) -> Option<&Prefs> {
        let key = same_path_key(dir);
        (self.prefs.iter())
            .find(|(d, _)| same_path_key(d) == key)
            .map(|(_, prefs)| prefs)
    }

    /// Un orquestador nuevo de `dir`, con lo que elegiste ahí la última vez.
    fn new_for(&self, dir: PathBuf) -> Orchestrate {
        let prefs = self.prefs_of(&dir).cloned().unwrap_or_default();
        // El guardado cuenta aunque sea un modelo de OpenCode: la pestaña lo cambia si ya no es favorito.
        let saved: Vec<String> = prefs.planner.clone().into_iter().collect();
        let available = crate::orchestrator::planners(&saved);
        Orchestrate {
            dir,
            planner_model: planner_index(prefs.planner.as_deref(), &available),
            chosen: prefs.planner,
            excluded: prefs.excluded,
            history: prefs.history,
            ..Orchestrate::default()
        }
    }

    /// Anota lo elegido en el proyecto `k`, para guardarlo.
    fn remember(&mut self, k: usize) {
        let Some(o) = self.list.get(k) else { return };
        let new = Prefs {
            planner: o.chosen.clone(),
            excluded: o.excluded.clone(),
            history: o.history.clone(),
        };
        if self.prefs_of(&o.dir).cloned().unwrap_or_default() == new {
            return;
        }
        let key = same_path_key(&o.dir);
        self.prefs.retain(|(d, _)| same_path_key(d) != key);
        if new != Prefs::default() {
            self.prefs.push((o.dir.clone(), new));
        }
        self.dirty = true;
    }

    /// Si algún proyecto tiene un plan recuperado que espera «Reanudar».
    pub(super) fn paused(&self) -> bool {
        self.list.iter().any(|o| o.paused)
    }

    /// Los worktrees de las subtareas que llegaron a arrancar, de todos los proyectos: de ellos
    /// se lee el consumo.
    pub(super) fn worktrees(&self) -> Vec<PathBuf> {
        self.list.iter().flat_map(Orchestrate::worktrees).collect()
    }

    fn index_of(&self, dir: &Path) -> Option<usize> {
        let key = same_path_key(dir);
        self.list.iter().position(|o| same_path_key(&o.dir) == key)
    }

    /// El orquestador de `dir`, creándolo si no había.
    fn ensure(&mut self, dir: &Path) -> usize {
        self.index_of(dir).unwrap_or_else(|| {
            let new = self.new_for(dir.to_path_buf());
            self.list.push(new);
            self.list.len() - 1
        })
    }

    /// Se abre (o se enfoca) la pestaña de `dir`: crea su orquestador si no había. Un error de la
    /// vez anterior no se queda: se vuelve a escribir la tarea.
    fn open(&mut self, dir: &Path) {
        let k = self.ensure(dir);
        let o = &mut self.list[k];
        if matches!(o.step(), Step::Failed(_)) {
            o.set(Step::Writing);
        }
    }

    /// Abre el orquestador de `dir` y pre-carga `context` en la tarea si está listo para escribir.
    /// Devuelve `false` si ya había un plan activo (para no sobrescribir nada).
    fn show_with_context(&mut self, dir: &Path, context: &str) -> bool {
        self.open(dir);
        let k = self.ensure(dir);
        let o = &mut self.list[k];
        if !matches!(o.step(), Step::Writing) || !o.plan.is_empty() {
            return false;
        }
        let ctx = context.trim();
        if ctx.is_empty() {
            return true;
        }
        if o.task.trim().is_empty() {
            o.task = format!("{ctx}\n\n");
        } else {
            let existing = o.task.trim_end();
            o.task = format!("{existing}\n\n{ctx}\n");
        }
        true
    }

    /// Se cerró la pestaña de `dir`. Lo que se estaba mirando (una confirmación, la revisión
    /// grande) no se queda; el plan, la tarea escrita y una planificación en curso sí: reabrirla
    /// los muestra igual. Uno sin nada que perder se olvida.
    pub(super) fn closed(&mut self, dir: &Path) {
        let Some(k) = self.index_of(dir) else { return };
        let o = &mut self.list[k];
        (o.cleanup, o.inspecting, o.linking) = (None, None, None);
        if o.idle() {
            self.list.remove(k);
        }
    }
    /// Guarda planes y preferencias si algo cambió. Si no se puede escribir, solo se pierden al
    /// cerrar Orion.
    fn persist(&mut self) {
        if !self.dirty && self.list.iter().all(|o| o.plan == o.saved) {
            return;
        }
        let Some(path) = stored_path() else {
            self.mark_saved();
            return;
        };
        let stored = self.stored();
        let done = if stored.is_empty() && self.unread.is_empty() {
            std::fs::remove_file(&path).is_ok() || !path.exists()
        } else {
            let mut all: Vec<serde_json::Value> = (stored.iter())
                .filter_map(|s| serde_json::to_value(s).ok())
                .collect();
            all.extend(self.unread.iter().cloned());
            serde_json::to_string_pretty(&all)
                .is_ok_and(|text| crate::config::write_atomic(&path, text).is_ok())
        };
        // Si no se pudo escribir, se vuelve a intentar en el próximo frame que cambie algo.
        if done {
            self.mark_saved();
        }
    }

    fn mark_saved(&mut self) {
        self.dirty = false;
        for o in &mut self.list {
            o.saved = o.plan.clone();
        }
    }

    /// Lo que se guarda: los proyectos con un plan lanzado y los que tienen preferencias.
    fn stored(&self) -> Vec<Stored> {
        let mut stored: Vec<Stored> = (self.list.iter())
            .filter(|o| !o.plan.is_empty())
            .map(|o| Stored {
                dir: o.dir.clone(),
                plan: o.plan.clone(),
                title: o.title.clone(),
                prefs: self.prefs_of(&o.dir).cloned().unwrap_or_default(),
            })
            .collect();
        for (dir, prefs) in &self.prefs {
            let key = same_path_key(dir);
            if !stored.iter().any(|s| same_path_key(&s.dir) == key) {
                stored.push(Stored {
                    dir: dir.clone(),
                    plan: Vec::new(),
                    title: String::new(),
                    prefs: prefs.clone(),
                });
            }
        }
        stored
    }
}

impl Orchestrate {
    /// Los worktrees de las subtareas que llegaron a arrancar.
    fn worktrees(&self) -> Vec<PathBuf> {
        (self.plan.iter())
            .filter_map(|(_, run)| run.branch())
            .map(|branch| crate::agents::worktree_path(&self.dir, branch))
            .collect()
    }

    /// Sin tarea escrita, sin planificación y sin plan: nada que perder si se olvida.
    fn idle(&self) -> bool {
        self.plan.is_empty()
            && self.task.trim().is_empty()
            && self.attachments.is_empty()
            && matches!(self.step(), Step::Writing)
    }

    /// Cómo va antes de lanzar un plan, para su fila en la barra lateral (con un plan lanzado,
    /// lo dice `Orchestrators::progress`).
    fn status(&self) -> Option<&'static str> {
        if !self.plan.is_empty() {
            return None;
        }
        match self.step() {
            Step::Planning => Some(t("planificando")),
            Step::Ready(..) => Some(t("por revisar")),
            Step::Failed(_) => Some(t("falló")),
            Step::Writing => None,
        }
    }

    fn step(&self) -> Step {
        self.step.lock().unwrap().clone()
    }

    /// Deja de seguir el plan y vuelve a la tarea, en el mismo repo. No toca la pestaña: sigue
    /// abierta, lista para otra tarea. El archivo se pone al día al final del frame (`advance_plan`).
    fn forget(&mut self) {
        if !self.plan.is_empty() {
            let past = Past {
                title: self.plan_title(),
                total: self.plan.len(),
                done: self.plan.iter().filter(|(_, run)| run.succeeded()).count(),
                branch: self.integrated.take(),
            };
            self.history.insert(0, past);
            self.history.truncate(HISTORY);
        }
        (self.plan, self.paused) = (Vec::new(), false);
        self.title.clear();
        self.forget_attachments();
        self.starting = None;
        self.cleanup = None;
        (self.expanded, self.linking) = (None, None);
        self.set(Step::Writing);
    }

    fn set(&mut self, step: Step) {
        self.step = Arc::new(Mutex::new(step));
    }

    /// Suma a la tarea las imágenes que ya se guardaron, en el orden en que llegaron.
    fn poll_pastes(&mut self) {
        let mut saved = Vec::new();
        self.pasting.retain_mut(|(rx, thumb)| match rx.try_recv() {
            Ok(path) => {
                saved.push((path, std::mem::take(thumb)));
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => false,
        });
        for (path, thumb) in saved {
            self.thumbs.insert(path.clone(), Thumb::Pixels(thumb));
            self.attachments.push(Attachment::Image(path));
        }
    }

    /// Suelta lo adjuntado a la tarea, con las miniaturas (y sus texturas).
    fn forget_attachments(&mut self) {
        (self.attachments, self.pasting) = (Vec::new(), Vec::new());
        self.thumbs.clear();
    }

    /// «+» → elegir qué adjuntar en el selector del sistema (bloquea la ventana mientras está
    /// abierto, como el de «Nuevo proyecto»). Las imágenes PNG traen su miniatura.
    fn browse(&mut self, kind: view::Browse) {
        let dialog = rfd::FileDialog::new().set_directory(&self.dir);
        let picked: Vec<Attachment> = match kind {
            view::Browse::Image => (dialog
                .add_filter(t("Imágenes"), &["png", "jpg", "jpeg", "webp", "gif"]))
            .pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(Attachment::Image)
            .collect(),
            view::Browse::File => (dialog.pick_files().unwrap_or_default().into_iter())
                .map(|path| Attachment::in_project(&self.dir, path, false))
                .collect(),
            view::Browse::Folder => (dialog.pick_folder().into_iter())
                .map(|path| Attachment::in_project(&self.dir, path, true))
                .collect(),
            view::Browse::Document => {
                let kinds = ["md", "txt", "pdf", "rst", "adoc", "html"];
                (dialog.add_filter(t("Documentos"), &kinds).pick_files())
                    .unwrap_or_default()
                    .into_iter()
                    .map(Attachment::Document)
                    .collect()
            }
        };
        for attachment in picked {
            if let Attachment::Image(path) = &attachment
                && let Ok(image) = image::open(path)
            {
                let rgba = image.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let full = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
                self.thumbs
                    .insert(path.clone(), Thumb::Pixels(thumbnail(&full, THUMB)));
            }
            if !self.attachments.contains(&attachment) {
                self.attachments.push(attachment);
            }
        }
    }

    /// El nombre del plan: el de su tarea o, si es de antes de que se guardara, el título de su
    /// primera subtarea.
    fn plan_title(&self) -> String {
        match self.title.is_empty() {
            false => self.title.clone(),
            true => self
                .plan
                .first()
                .map_or_else(String::new, |(s, _)| s.title.clone()),
        }
    }

    /// Vuelve a leer, en un hilo, la rama actual y su último commit si pasó `HEAD_EVERY`; recoge
    /// lo leído si ya llegó.
    pub(super) fn refresh_head(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.reading_head {
            match rx.try_recv() {
                Ok(head) => self.head = head,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {}
            }
            self.reading_head = None;
        }
        if self.head_at.is_some_and(|at| at.elapsed() < HEAD_EVERY) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (dir, ctx) = (self.dir.clone(), ctx.clone());
        std::thread::spawn(move || {
            let branch = crate::agents::current_branch(&dir).ok();
            let last = crate::git::git(&dir, &["log", "-1", "--format=%h%x09%s"]).ok();
            let head = branch.zip(last).map(|(branch, last)| {
                let (hash, subject) = last.split_once('\t').unwrap_or((&last, ""));
                Head {
                    branch,
                    hash: hash.into(),
                    subject: subject.into(),
                }
            });
            if tx.send(head).is_ok() {
                ctx.request_repaint();
            }
        });
        (self.reading_head, self.head_at) = (Some(rx), Some(Instant::now()));
    }

    /// Si la subtarea `i` quedó por revisar y el proyecto tiene `.orion/check`, pasa a
    /// «comprobando» y corre el comando en su worktree, en un hilo aparte (puede tardar minutos).
    /// Al pasar, vuelve a «por revisar»: la comprobación no reemplaza la mirada humana.
    fn start_check(&mut self, ctx: &egui::Context, i: usize) {
        let Some((_, Run::Review { pane, branch, base })) = self.plan.get(i) else {
            return;
        };
        let Some(command) = project_check(&self.dir) else {
            return;
        };
        let (pane, branch, base) = (*pane, branch.clone(), base.clone());
        let worktree = crate::agents::worktree_path(&self.dir, &branch);
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(run_check(&worktree, &command));
            ctx.request_repaint();
        });
        self.checks.insert(branch.clone(), rx);
        self.plan[i].1 = Run::Checking { pane, branch, base };
    }

    /// Recoge las comprobaciones que terminaron y devuelve un aviso por cada una que falló.
    fn poll_checks(&mut self) -> Vec<String> {
        let mut news = Vec::new();
        for (s, run) in &mut self.plan {
            let Run::Checking { pane, branch, base } = run else {
                continue;
            };
            let result = match self.checks.get(branch).map(Receiver::try_recv) {
                Some(Err(TryRecvError::Empty)) => continue,
                Some(Ok(result)) => result,
                _ => Err(t("se perdió la comprobación; reintenta").into()),
            };
            self.checks.remove(branch.as_str());
            let (pane, branch, base) = (*pane, std::mem::take(branch), std::mem::take(base));
            *run = match result {
                Ok(()) => Run::Review { pane, branch, base },
                Err(output) => {
                    news.push(tf(
                        "«{title}» no pasó la comprobación",
                        &[("title", &s.title)],
                    ));
                    Run::CheckFailed {
                        pane,
                        branch,
                        base,
                        output,
                    }
                }
            };
        }
        news
    }

    fn open_editor(&mut self, i: Option<usize>) {
        self.expanded = i;
        self.editor += 1;
    }

    /// Aplica un cambio hecho a mano al plan que se está revisando.
    fn edit(&mut self, intent: Intent) {
        let step = self.step.clone();
        let mut step = step.lock().unwrap();
        let Step::Ready(plan, ..) = &mut *step else {
            return;
        };
        match intent {
            Intent::Pick(i, id) => {
                if let Some(s) = plan.get_mut(i) {
                    s.executor = id;
                }
            }
            Intent::Edit(i, title, prompt) => {
                if let Some(s) = plan.get_mut(i) {
                    (s.title, s.prompt) = (title, prompt);
                }
            }
            Intent::Add if plan.len() < MAX_SUBTASKS => {
                add_subtask(plan);
                self.linking = None;
                self.open_editor(Some(plan.len() - 1));
            }
            // La última no se quita: un plan vacío no se puede lanzar.
            Intent::Remove(i) if plan.len() > 1 && i < plan.len() => {
                remove_subtask(plan, i);
                (self.expanded, self.linking) = (None, None);
            }
            Intent::Link(a, b) => {
                // El plan se reordena: el editor abierto sigue a su subtarea.
                if let Some(moved) = toggle_dependency(plan, a, b) {
                    self.expanded = self.expanded.map(|i| moved[i]);
                }
                self.linking = None;
            }
            Intent::Chain(order) => {
                // Cada enlace reordena el plan: se sigue a cada una por su posición nueva.
                let mut at: Vec<usize> = (0..plan.len()).collect();
                for pair in order.windows(2) {
                    let (Some(&a), Some(&b)) = (at.get(pair[0]), at.get(pair[1])) else {
                        continue;
                    };
                    let waits = waits(plan);
                    if waits[b].contains(&a) || waits[a].contains(&b) {
                        continue;
                    }
                    if let Some(moved) = toggle_dependency(plan, a, b) {
                        at.iter_mut().for_each(|p| *p = moved[*p]);
                        self.expanded = self.expanded.map(|i| moved[i]);
                    }
                }
                self.linking = None;
            }
            Intent::Auto(round, on) => set_auto(plan.iter_mut(), round, on),
            _ => {}
        }
    }
}

/// Pone o saca «Aprobar sola» en las subtareas de la ronda `round` (desde 1). Va en cada
/// subtarea, que es lo que se guarda: si después cambian las dependencias, cada una conserva lo
/// suyo, y la ronda se ve automática solo si todas sus subtareas lo son.
fn set_auto<'a>(plan: impl Iterator<Item = &'a mut Subtask>, round: usize, on: bool) {
    let mut plan: Vec<&mut Subtask> = plan.collect();
    let rounds = view::rounds(&plan.iter().map(|s| &**s).collect::<Vec<_>>());
    for (s, r) in plan.iter_mut().zip(rounds) {
        if r == round {
            s.auto = on;
        }
    }
}

/// La primera línea con texto de la tarea, para nombrar el plan: corta, que va en una fila.
fn first_line(task: &str) -> String {
    let line = task
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    match line.char_indices().nth(80) {
        Some((at, _)) => format!("{}…", line[..at].trim_end()),
        None => line.to_string(),
    }
}

impl Orion {
    /// Las ramas de los planes en curso, por repo (`same_path_key`), con el logo del ejecutor de
    /// su subtarea: el Grafo las muestra en «Agentes» con un botón a su tarjeta.
    pub(super) fn plan_branches(&self) -> Vec<(String, HashMap<String, crate::logo::Logo>)> {
        let catalog = crate::orchestrator::catalog(&self.settings);
        let logo = |executor: &str| {
            let command = catalog.iter().find(|e| e.id == executor);
            // Fuera del catálogo, el ejecutor es un modelo de Claude (ver `agent_command`).
            command.map_or(crate::logo::Logo::Claude, |e| {
                crate::agents::logo_for(&e.command)
            })
        };
        (self.orchestrate.list.iter())
            .filter(|o| !o.plan.is_empty())
            .map(|o| {
                let branches = (o.plan.iter())
                    .filter_map(|(s, run)| Some((run.branch()?.to_string(), logo(&s.executor))))
                    .collect();
                (same_path_key(&o.dir), branches)
            })
            .collect()
    }

    /// Abre el orquestador del plan en curso que tiene la rama `branch`.
    pub(super) fn open_plan_of(&mut self, branch: &str) {
        let has = |o: &Orchestrate| o.plan.iter().any(|(_, run)| run.branch() == Some(branch));
        if let Some(dir) = (self.orchestrate.list.iter())
            .find(|o| has(o))
            .map(|o| o.dir.clone())
        {
            self.open_orchestrate_tab(dir);
        }
    }

    /// Enfoca la pestaña del orquestador de `dir`, o abre una (una por repo, como el Grafo).
    pub(super) fn open_orchestrate_tab(&mut self, dir: PathBuf) {
        self.orchestrate.open(&dir);
        let key = same_path_key(&dir);
        let mine =
            |t: &Tab| matches!(&t.content, Content::Orchestrate(d) if same_path_key(d) == key);
        self.active = match self.tabs.iter().position(mine) {
            Some(open) => open,
            None => {
                self.tabs.push(Tab::orchestrate(dir));
                self.tabs.len() - 1
            }
        };
    }

    /// Abre la pestaña del orquestador del repo de la pestaña actual (lo crea si no hay). Si la
    /// pestaña no está en un repo pero ya hay orquestadores, vuelve al último que se abrió.
    pub(super) fn open_orchestrate(&mut self) {
        // El repo raíz que Orion ya le conoce (también el de un worktree o un Grafo); si no, el
        // de la carpeta de su shell.
        let known = self.tabs.get(self.active).and_then(|t| t.repo.clone());
        let root = match known {
            Some(repo) => Ok(repo),
            None => match self.session().and_then(|s| s.cwd.clone()) {
                None => Err(t(
                    "abre el orquestador desde una pestaña de PowerShell o zsh dentro del repo",
                )
                .into()),
                Some(cwd) => crate::agents::repo_root(&cwd),
            },
        };
        let last = self.orchestrate.list.last().map(|o| o.dir.clone());
        match (root, last) {
            (Ok(dir), _) | (Err(_), Some(dir)) => self.open_orchestrate_tab(dir),
            (Err(e), None) => self.show_toast(tf("Orquestar: {e}", &[("e", &e)])),
        }
    }

    /// Abre el orquestador del repo asociado a `repo`/`root` con el contexto de un nodo del mapa.
    pub(super) fn open_orchestrate_with_context(
        &mut self,
        ctx: &egui::Context,
        repo: Option<PathBuf>,
        root: PathBuf,
        context: String,
    ) {
        let dir = match repo {
            Some(r) => Ok(r),
            None => crate::agents::repo_root(&root),
        };
        match dir {
            Ok(dir) => {
                let loaded = self.orchestrate.show_with_context(&dir, &context);
                self.open_orchestrate_tab(dir);
                if !loaded {
                    ctx.copy_text(context);
                    self.show_toast(t(
                        "El orquestador ya tiene un plan activo; se copió el contexto al portapapeles",
                    ));
                }
            }
            Err(e) => self.show_toast(tf("Orquestar: {e}", &[("e", &e)])),
        }
    }

    /// Dibuja en `ui` (el panel de la pestaña) el orquestador de `dir` y aplica lo que se pidió.
    /// La pestaña va sola en la vista; `keys` dice si el teclado es suyo (no hay una ventana de
    /// Orion encima).
    pub(super) fn orchestrate_tab(&mut self, ui: &mut egui::Ui, dir: &Path, keys: bool) {
        let ctx = ui.ctx().clone();
        let k = self.orchestrate.ensure(dir);
        let catalog = crate::orchestrator::catalog(&self.settings);
        // Solo lo que se puede usar: un agente sin instalar no tiene nada que hacer en el equipo
        // (se instala desde Configuración → Agentes, que sí los lista).
        let team: Vec<view::Member> = (catalog.iter())
            .map(|e| (e.clone(), crate::orchestrator::problem(e)))
            .filter(|(_, problem)| problem.is_none())
            .collect();
        let spend = view::Spend {
            report: &self.usage.report,
            prices: &self.settings.prices,
        };
        // Con un menú abierto o una ventana de Orion encima, Escape es para ellos.
        let escape = keys
            && !egui::Popup::is_any_open(&ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let o = &mut self.orchestrate.list[k];
        o.favorites.clone_from(&self.settings.favorite_models);
        o.refresh_head(&ctx);
        let step = o.step();
        let mut intents = Vec::new();
        view::tab(ui, o, &step, &team, &spend, &mut intents);
        // El planificador y el equipo se eligen al dibujar.
        self.orchestrate.remember(k);
        // Escape ya no cierra la pestaña: solo cancela la confirmación de limpiar, sale de la
        // revisión grande o suelta el primer círculo elegido del grafo.
        let o = &mut self.orchestrate.list[k];
        if escape && o.cleanup.is_some() {
            intents.push(Intent::CancelClean);
        } else if escape && o.inspecting.is_some() {
            intents.push(Intent::CloseInspect);
        } else if escape {
            o.linking = None;
        }
        if let Some((k, subtasks)) = self.apply_intents(&ctx, k, intents) {
            self.launch_plan(&ctx, k, subtasks);
        }
    }

    /// Aplica lo que pidió la vista del orquestador `k`. Devuelve, cuando aprietas "Lanzar", cuál
    /// es (su índice) y su plan.
    fn apply_intents(
        &mut self,
        ctx: &egui::Context,
        k: usize,
        intents: Vec<Intent>,
    ) -> Option<(usize, Vec<Subtask>)> {
        // Lo pedido se aplica después de dibujar: otro frame para que se vea ya.
        if !intents.is_empty() {
            ctx.request_repaint();
        }
        let mut launch = None;
        let dir = self.orchestrate.dir(k)?.to_path_buf();
        for intent in intents {
            // Cerrar la pestaña en este frame deja el resto de lo pedido sin efecto.
            if self.orchestrate.dir(k).is_none_or(|d| d != dir) {
                break;
            }
            let o = &mut self.orchestrate.list[k];
            match intent {
                Intent::Plan => self.start_planning(ctx, k),
                Intent::Back => {
                    // Volver durante la planificación es cancelarla: se corta el proceso, no solo la vista.
                    crate::orchestrator::cancel(&o.planner);
                    o.set(Step::Writing);
                    (o.expanded, o.linking) = (None, None);
                }
                // Con una limpieza en curso, olvidar el plan la dejaría sin su aviso.
                Intent::Forget if o.cleaning.is_some() => {}
                Intent::Forget => o.forget(),
                Intent::Resume => o.paused = false,
                Intent::Integrate if o.integrating.is_none() => {
                    o.integrating = Some(integrate_plan(o, ctx));
                    self.show_toast(t("Integrando las ramas del plan…"));
                }
                Intent::Integrate => {} // ya hay una integración en curso
                Intent::Clean if o.cleaning.is_some() => {} // ya hay una limpieza en curso
                Intent::Clean => self.ask_clean_plan(k),
                Intent::CancelClean => o.cleanup = None,
                Intent::ConfirmClean => self.clean_plan(ctx, k),
                Intent::Launch => {
                    // Se lee de nuevo: lo elegido en este mismo frame también cuenta.
                    if let Step::Ready(subtasks, ..) = o.step()
                        && launch_blocker(&subtasks).is_none()
                    {
                        o.title = first_line(&o.task);
                        o.task = String::new();
                        o.forget_attachments();
                        (o.expanded, o.linking) = (None, None);
                        o.set(Step::Writing);
                        launch = Some((k, subtasks));
                    }
                }
                edit @ (Intent::Pick(..)
                | Intent::Edit(..)
                | Intent::Add
                | Intent::Remove(_)
                | Intent::Link(..)
                | Intent::Chain(_)) => o.edit(edit),
                Intent::Finish(i) => self.finish_subtask(ctx, k, i),
                Intent::Retry(i) => {
                    // Reintentar una bloqueada también vuelve a mirar las que terminaron y la bloquearon:
                    // si no, volvería a bloquearse en el próximo frame. Primero ellas, después la pedida.
                    let after = o.plan.get(i).map(|(s, _)| s.after.clone());
                    for j in after.unwrap_or_default().into_iter().chain([i]) {
                        let dir = &o.dir;
                        if let Some((_, run)) = o.plan.get_mut(j)
                            && (j == i
                                || matches!(
                                    run,
                                    Run::Done { .. } | Run::Closed { .. } | Run::CheckFailed { .. }
                                ))
                            && run.can_retry()
                        {
                            run.retry(|base, branch| has_commits(dir, base, branch));
                            o.start_check(ctx, j);
                        }
                    }
                }
                Intent::Approve(i) => {
                    if let Some((_, run)) = o.plan.get_mut(i) {
                        run.approve();
                    }
                }
                Intent::Inspect(i) => {
                    if let Some((
                        _,
                        Run::Review { branch, base, .. } | Run::CheckFailed { branch, base, .. },
                    )) = o.plan.get(i)
                    {
                        let (base, branch) = (base.clone(), branch.clone());
                        o.inspecting =
                            Some(review::Inspect::open(ctx, o.dir.clone(), i, base, branch));
                    }
                }
                Intent::CloseInspect => o.inspecting = None,
                Intent::Paste(image) => {
                    let thumb = thumbnail(&image, THUMB);
                    o.pasting.push((save_pasted_image(ctx, image), thumb));
                }
                Intent::Unattach(i) if i < o.attachments.len() => {
                    if let Attachment::Image(path) = o.attachments.remove(i) {
                        o.thumbs.remove(&path);
                    }
                }
                Intent::Unattach(_) => {}
                Intent::Browse(kind) => o.browse(kind),
                Intent::Attach(attachment) if !o.attachments.contains(&attachment) => {
                    o.attachments.push(attachment);
                }
                Intent::Attach(_) => {}
                Intent::OpenGraph => self.open_repo_graph(dir.clone()),
                // Antes de lanzar va al plan que se revisa; en marcha, al plan lanzado.
                Intent::Auto(round, on) if o.plan.is_empty() => o.edit(Intent::Auto(round, on)),
                Intent::Auto(round, on) => set_auto(o.plan.iter_mut().map(|(s, _)| s), round, on),
                Intent::Discard(i) => self.discard(ctx, k, i),
                Intent::Changes(i, message) => self.request_changes(ctx, k, i, &message),
                Intent::Reveal(pane) => {
                    let found = self.tabs.iter().position(|t| t.agent_run == Some(pane));
                    if let Some(tab) = found {
                        self.active = tab;
                    }
                }
                Intent::Try(i) => {
                    let info = o.plan.get(i).and_then(|(_, run)| {
                        let branch = run.branch()?.to_owned();
                        Some((o.dir.clone(), branch, run.pane()))
                    });
                    if let Some((repo, branch, pane)) = info {
                        let worktree = crate::agents::worktree_path(&repo, &branch);
                        let command = project_run(&worktree).or_else(|| project_run(&repo));
                        // Una pestaña propia, colgada del agente en la barra lateral: un split al
                        // lado achicaría su PTY y su interfaz se redibujaría mal.
                        let candidates: Vec<TabCandidate<'_>> = self
                            .tabs
                            .iter()
                            .map(|t| TabCandidate {
                                id: t.id,
                                agent_run: t.agent_run,
                                has_agent: t.agent.is_some(),
                                parent: t.parent,
                                repo: t.repo.as_deref(),
                                worktree: t.worktree.as_deref(),
                                branch: t.branch.as_deref(),
                            })
                            .collect();
                        let parent = try_parent(&candidates, pane, &repo, &worktree, &branch);
                        let child =
                            parent.and_then(|p| self.tabs.iter().position(|t| t.parent == Some(p)));
                        let new_idx = if let Some(tab) = child {
                            self.active = tab;
                            Some(tab)
                        } else {
                            let idx = self.new_tab_in(ctx, None, Some(&worktree));
                            if let Some(tab) = idx.and_then(|j| self.tabs.get_mut(j)) {
                                tab.repo = Some(repo);
                                tab.worktree = Some(worktree);
                                tab.branch = Some(branch);
                                tab.parent = parent;
                            }
                            idx
                        };
                        if let Some(command) = command
                            && let Some(session) = new_idx.and_then(|j| self.tabs.get(j)?.focused())
                        {
                            let shell = &crate::pty::SHELLS[session.kind];
                            let input = crate::agents::launch_input(shell, None, &command);
                            session.write(input.as_bytes());
                        }
                    }
                }
                Intent::EditConfig => self.open_agents_settings(ctx),
            }
        }
        launch
    }

    /// Marca como terminada una subtarea en marcha (`Run::Working`): comprueba si dejó commits y
    /// lanza `.orion/check` si el repo lo tiene (plan B desde el orquestador o desde la banda).
    pub(super) fn finish_subtask(&mut self, ctx: &egui::Context, k: usize, i: usize) {
        let Some(o) = self.orchestrate.list.get_mut(k) else {
            return;
        };
        if let Some((_, run)) = o.plan.get_mut(i)
            && let Run::Working { pane, branch, base } = run
        {
            let commits = has_commits(&o.dir, base, branch);
            let (branch, base) = (std::mem::take(branch), std::mem::take(base));
            *run = Run::finished(*pane, branch, base, None, commits);
            // Si hay `.orion/check`, la comprobación va antes de la revisión.
            o.start_check(ctx, i);
        }
    }

    /// Pide el plan del proyecto `k` en un hilo aparte, con el planificador y el equipo
    /// elegidos. Cada proyecto tiene su `step` y su `planner`: varios pueden planificar a la vez.
    fn start_planning(&mut self, ctx: &egui::Context, k: usize) {
        let Some(o) = self.orchestrate.list.get_mut(k) else {
            return;
        };
        o.set(Step::Planning);
        (o.started, o.expanded, o.linking) = (Some(Instant::now()), None, None);
        // ponytail: si se cancela en el instante antes de que arranque el proceso, igual corre;
        // su resultado se descarta (el `step` ya es otro).
        o.planner = Planner::default();
        let mut catalog = crate::orchestrator::catalog(&self.settings);
        catalog.retain(|e| !o.excluded.contains(&e.id));
        let extra = self.settings.executors.len();
        let model = &crate::orchestrator::all_planners()[o.planner_model];
        let (simple, complex) = (
            self.settings.simple_executor.clone(),
            self.settings.complex_executor.clone(),
        );
        let (task, dir, step, planner, ctx) = (
            with_attachments(&o.task, &o.attachments),
            o.dir.clone(),
            o.step.clone(),
            o.planner.clone(),
            ctx.clone(),
        );
        std::thread::spawn(move || {
            // Una sola carga (con caché incremental) por plan, fuera del hilo de la ventana:
            // alimenta el digest del planificador, `map_files` y la detección de choques.
            let graph = crate::file_graph::load_cached(&dir)
                .ok()
                .map(|loaded| Arc::new(loaded.graph));
            let result = match crate::orchestrator::plan(
                &task,
                &dir,
                model,
                &planner,
                &catalog,
                graph.as_deref(),
            ) {
                Ok((mut subtasks, offered)) => {
                    suggest_executors(&mut subtasks, &offered, &simple, &complex);
                    map_files(&mut subtasks, &dir, graph.as_deref());
                    // Por qué el menú ofrece lo que ofrece: cuántos vienen de config.toml y cuáles faltan.
                    let missing = crate::orchestrator::unavailable(&catalog);
                    let mut note = match extra {
                        0 => String::new(),
                        n => tf("Agentes de tu config.toml: {n}.", &[("n", &n.to_string())]),
                    };
                    if !missing.is_empty() {
                        note += &tf(
                            " No disponibles: {lista}.",
                            &[("lista", &missing.join("; "))],
                        );
                    }
                    Step::Ready(subtasks, offered, note, graph)
                }
                Err(e) => Step::Failed(e),
            };
            *step.lock().unwrap() = result;
            ctx.request_repaint();
        });
    }

    /// Lanza el plan del proyecto `k`: las subtareas sin dependencias arrancan ya; las demás
    /// esperan su ronda.
    pub(super) fn launch_plan(
        &mut self,
        ctx: &egui::Context,
        k: usize,
        mut subtasks: Vec<Subtask>,
    ) {
        let Some(o) = self.orchestrate.list.get_mut(k) else {
            return;
        };
        forbid_parallel(&mut subtasks);
        o.plan = subtasks.into_iter().map(|s| (s, Run::Waiting)).collect();
        o.paused = false;
        o.committed.clear();
        o.starting = None;
        self.advance_plan(ctx);
    }

    /// Una vez por frame, en todos los proyectos (no solo el que se ve): anota qué agentes
    /// terminaron y lanza las subtareas cuyas dependencias ya están listas (o las bloquea, con un
    /// aviso). Los que no tienen plan en curso, o lo tienen en pausa, no hacen nada.
    pub(super) fn advance_plan(&mut self, ctx: &egui::Context) {
        let many = self.orchestrate.list.len() > 1;
        let mut news = Vec::new();
        for k in 0..self.orchestrate.list.len() {
            let mut mine = self.advance_one(ctx, k);
            let o = &mut self.orchestrate.list[k];
            o.poll_pastes();
            if let Some(rx) = &o.integrating {
                match rx.try_recv() {
                    Ok((text, branch)) => {
                        o.integrating = None;
                        o.integrated = branch.or(o.integrated.take());
                        mine.push(text);
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => o.integrating = None,
                }
            }
            mine.extend(o.poll_cleanup());
            // Un plan que se dejó de seguir pasa a su historial, que se guarda con lo elegido.
            self.orchestrate.remember(k);
            if many && !mine.is_empty() {
                // Con varios proyectos, el aviso dice de cuál es.
                let name = folder_name(&self.orchestrate.list[k].dir);
                news.push(format!("{name}: {}", mine.join(" · ")));
            } else {
                news.extend(mine);
            }
        }
        if !news.is_empty() {
            self.show_toast(news.join(" · "));
        }
        // También un «Reintentar» en pausa se guarda.
        self.orchestrate.persist();
    }

    /// Avanza el plan del proyecto `k` y devuelve sus avisos.
    fn advance_one(&mut self, ctx: &egui::Context, k: usize) -> Vec<String> {
        if self.orchestrate.list[k].paused || self.orchestrate.list[k].plan.is_empty() {
            return Vec::new();
        }
        let (mut launched, mut waiting, mut news) = (Vec::new(), 0, Vec::new());
        news.extend(self.orchestrate.list[k].poll_checks());
        // Una ronda en «Aprobar sola» no espera la revisión. Llega acá recién después de pasar la
        // comprobación; la que falla queda en `CheckFailed` y bloquea solo a sus dependientes.
        for (s, run) in &mut self.orchestrate.list[k].plan {
            if s.auto && run.approve() {
                news.push(tf(
                    "«{title}» se aprobó sola (ronda automática)",
                    &[("title", &s.title)],
                ));
            }
        }
        news.extend(self.check_commits(ctx, k));
        for i in 0..self.orchestrate.list[k].plan.len() {
            let o = &self.orchestrate.list[k];
            let next = match &o.plan[i].1 {
                // En una ronda automática no espera a que cierres el agente: basta que haya hecho
                // commit y se haya quedado esperando (terminó de contestar). Si sigue escribiendo,
                // un commit a mitad de camino no la da por terminada; si te pide algo, tampoco.
                // Pasa por la comprobación y, si la pasa, se aprueba sola.
                Run::Working { pane, branch, base }
                    if o.plan[i].0.auto && o.committed.contains(branch) && self.answered(*pane) =>
                {
                    Some(Run::finished(
                        *pane,
                        branch.clone(),
                        base.clone(),
                        None,
                        true,
                    ))
                }
                Run::Working { pane, branch, base } => {
                    self.check_agent(&o.dir, *pane, branch, base)
                }
                Run::Waiting => {
                    // Las dependencias tienen índices menores: ya se actualizaron en esta pasada.
                    let plan = &o.plan;
                    let s = &plan[i].0;
                    let deps: Vec<(&str, Dep)> = (s.after.iter())
                        .map(|&j| (plan[j].0.title.as_str(), plan[j].1.dep()))
                        .collect();
                    let branches: Vec<String> = (s.after.iter())
                        .filter_map(|&j| match &plan[j].1 {
                            Run::Done { branch, .. } => Some(branch.clone()),
                            _ => None,
                        })
                        .collect();
                    let (title, gate) = (s.title.clone(), gate(&deps));
                    match gate {
                        Gate::Wait => {
                            waiting += 1;
                            None
                        }
                        Gate::Blocked(why) => {
                            news.push(tf(
                                "«{title}» quedó bloqueada: {why}",
                                &[("title", &title), ("why", &why)],
                            ));
                            Some(Run::Blocked(why))
                        }
                        // Su worktree (crearlo, fusionar dependencias, copiar archivos) se arma en un
                        // hilo: con varias a la vez eran segundos con la ventana congelada. De a una
                        // por proyecto, para que dos `git worktree add` no se pisen.
                        Gate::Ready => {
                            let o = &mut self.orchestrate.list[k];
                            let done = match &o.starting {
                                Some((j, rx)) if *j == i => match rx.try_recv() {
                                    Ok(prepared) => Some(prepared),
                                    Err(TryRecvError::Empty) => None,
                                    Err(TryRecvError::Disconnected) => Some(Err(t(
                                        "se cortó la preparación de su worktree",
                                    )
                                    .into())),
                                },
                                Some(_) => None,
                                None => {
                                    let (tx, rx) = mpsc::channel();
                                    let (repo, ctx) = (o.dir.clone(), ctx.clone());
                                    let name = title.clone();
                                    std::thread::spawn(move || {
                                        let _ = tx.send(prepare_worktree(&repo, &name, &branches));
                                        ctx.request_repaint();
                                    });
                                    o.starting = Some((i, rx));
                                    None
                                }
                            };
                            done.map(|prepared| {
                                self.orchestrate.list[k].starting = None;
                                let (run, notice) = self.start_subtask(ctx, k, i, prepared);
                                news.extend(notice);
                                match &run {
                                    Run::Blocked(why) => news.push(tf(
                                        "«{title}» no arrancó: {why}",
                                        &[("title", &title), ("why", why.as_str())],
                                    )),
                                    _ => launched.push(title),
                                }
                                run
                            })
                        }
                    }
                }
                _ => None,
            };
            if let Some(run) = next {
                let o = &mut self.orchestrate.list[k];
                o.plan[i].1 = run;
                o.start_check(ctx, i);
            }
        }
        if !launched.is_empty() {
            let mut text = match launched.as_slice() {
                [one] => tf("«{one}» arrancó en su rama", &[("one", one.as_str())]),
                many => tf(
                    "{n} agentes arrancaron, cada uno en su rama",
                    &[("n", &many.len().to_string())],
                ),
            };
            if waiting > 0 {
                text += &tf(
                    "; {n} esperan a otras subtareas (las ves en Orquestar)",
                    &[("n", &waiting.to_string())],
                );
            }
            news.insert(0, text);
        }
        let o = &mut self.orchestrate.list[k];
        // El resumen de cada rama por revisar (commits y `diff --stat`) se arma en un hilo. Si
        // falla queda vacío: no se reintenta en cada frame.
        for (_, run) in &o.plan {
            let (Run::Review { branch, .. } | Run::CheckFailed { branch, .. }) = run else {
                continue;
            };
            if o.reviews.contains_key(branch) {
                continue;
            }
            match o.summarizing.get(branch).map(Receiver::try_recv) {
                Some(Err(TryRecvError::Empty)) => {}
                Some(result) => {
                    o.summarizing.remove(branch);
                    let summary = result.unwrap_or_else(|_| BranchSummary {
                        commits: Vec::new(),
                        stat: String::new(),
                        dirty: false,
                    });
                    o.reviews.insert(branch.clone(), summary);
                }
                None => {
                    let (tx, rx) = mpsc::channel();
                    let (repo, branch, ctx) = (o.dir.clone(), branch.clone(), ctx.clone());
                    let tree = crate::agents::worktree_path(&repo, &branch);
                    o.summarizing.insert(branch.clone(), rx);
                    std::thread::spawn(move || {
                        let summary = crate::agents::branch_summary(&repo, &tree, &branch);
                        if let Ok(summary) = summary {
                            let _ = tx.send(summary);
                        }
                        ctx.request_repaint();
                    });
                }
            }
        }
        o.since.retain(|id, _| {
            (o.plan.iter()).any(|(_, run)| matches!(run, Run::Working { pane, .. } if pane == id))
        });
        news
    }

    /// Cada `CHECK_EVERY` mira, en un hilo, qué agentes del proyecto `k` que siguen trabajando ya
    /// hicieron commit. Devuelve un aviso por cada uno que aparece.
    fn check_commits(&mut self, ctx: &egui::Context, k: usize) -> Vec<String> {
        let o = &mut self.orchestrate.list[k];
        let mut news = Vec::new();
        if let Some(rx) = &o.checking {
            match rx.try_recv() {
                Ok(branches) => {
                    for (s, run) in &o.plan {
                        if let Run::Working { branch, .. } = run
                            && branches.contains(branch)
                            && o.committed.insert(branch.clone())
                        {
                            news.push(tf(
                                "«{title}» ya hizo commit en su rama",
                                &[("title", &s.title)],
                            ));
                        }
                    }
                    o.checking = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => o.checking = None,
            }
        }
        let pending: Vec<(String, String)> = (o.plan.iter())
            .filter_map(|(_, run)| match run {
                Run::Working { branch, base, .. } if !o.committed.contains(branch) => {
                    Some((base.clone(), branch.clone()))
                }
                _ => None,
            })
            .collect();
        if pending.is_empty() || o.checking.is_some() {
            return news;
        }
        if o.checked.elapsed() >= CHECK_EVERY {
            let (tx, rx) = mpsc::channel();
            let (dir, ctx) = (o.dir.clone(), ctx.clone());
            std::thread::spawn(move || {
                let found = pending.into_iter();
                let found = found.filter(|(base, branch)| has_commits(&dir, base, branch));
                let _ = tx.send(found.map(|(_, branch)| branch).collect());
                ctx.request_repaint();
            });
            o.checking = Some(rx);
            o.checked = Instant::now();
        }
        ctx.request_repaint_after(CHECK_EVERY);
        news
    }

    /// Si el agente del panel `pane` (de un plan en el repo `dir`) terminó o se cerró su pestaña,
    /// su nuevo estado.
    fn check_agent(&self, dir: &Path, pane: u64, branch: &str, base: &str) -> Option<Run> {
        let mine = |t: &&Tab| t.agent_run == Some(pane);
        match self.tabs.iter().find(mine).and_then(Tab::agent_status) {
            None => Some(Run::Closed {
                branch: branch.to_string(),
                base: base.to_string(),
            }),
            Some(AgentStatus::Done(code)) => Some(Run::finished(
                pane,
                branch.to_string(),
                base.to_string(),
                code,
                has_commits(dir, base, branch),
            )),
            Some(_) => None,
        }
    }

    /// Si el agente del panel `pane` sigue abierto, terminó de contestar y no te pide nada.
    fn answered(&self, pane: u64) -> bool {
        (self.tabs.iter())
            .find(|t| t.agent_run == Some(pane))
            .and_then(|tab| tab.activity)
            == Some(super::agentbar::Activity::Answered)
    }

    /// «Descartar»: borra el worktree y la rama de la subtarea `i` (aunque no esté fusionada: la
    /// revisión o la comprobación dijeron que no sirve) y la marca bloqueada, con lo que bloquea
    /// a las que dependen.
    fn discard(&mut self, ctx: &egui::Context, k: usize, i: usize) {
        let o = &self.orchestrate.list[k];
        let Some(Run::Review { branch, .. } | Run::CheckFailed { branch, .. }) =
            o.plan.get(i).map(|(_, run)| run)
        else {
            return;
        };
        let (repo, branch) = (o.dir.clone(), branch.clone());
        let tree = crate::agents::worktree_path(&repo, &branch);
        // Una pestaña con la shell dentro del worktree lo dejaría bloqueado (sobre todo en Windows).
        let key = same_path_key(&tree);
        let inside = |t: &Tab| {
            t.worktree
                .as_deref()
                .is_some_and(|w| same_path_key(w) == key)
        };
        let tabs: Vec<usize> = (0..self.tabs.len())
            .rev()
            .filter(|&n| inside(&self.tabs[n]))
            .collect();
        for n in tabs {
            self.remove_tab(ctx, n);
        }
        // El mismo que «Descartar rama…» de la pestaña: fuerza aunque haya cambios sin commitear,
        // y lo que ya no está (la carpeta o la rama) cuenta como descartado.
        match crate::agents::discard_worktree(&repo, &tree, &branch) {
            Ok(_) => {
                let o = &mut self.orchestrate.list[k];
                o.reviews.remove(&branch);
                o.plan[i].1 = Run::Blocked(t("la descartaste en la revisión").into());
            }
            Err(e) => self.show_toast(tf(
                "No pude descartar «{branch}»: {e}",
                &[("branch", &branch), ("e", &e)],
            )),
        }
    }

    /// «Pedir cambios»: vuelve a lanzar el agente de la subtarea `i` con lo que pediste y, si no
    /// pasó la comprobación, con el final de su salida. Va en su misma pestaña o, si ya no está,
    /// en una nueva en su worktree. Es un proceso nuevo (el anterior salió con /exit): no recuerda
    /// la conversación, así que el prompt le cuenta qué rama revisar.
    /// ponytail: solo PowerShell y zsh avisan cuándo termina; en cmd y WSL hay que «Marcar terminada».
    fn request_changes(&mut self, ctx: &egui::Context, k: usize, i: usize, message: &str) {
        let o = &self.orchestrate.list[k];
        let (s, pane, branch, base, failed) = match o.plan.get(i) {
            Some((s, Run::Review { pane, branch, base })) => (s, *pane, branch, base, None),
            Some((
                s,
                Run::CheckFailed {
                    pane,
                    branch,
                    base,
                    output,
                },
            )) => (s, *pane, branch, base, Some(output.clone())),
            _ => return,
        };
        let (branch, base, repo) = (branch.clone(), base.clone(), o.dir.clone());
        let mut s = s.clone();
        s.start_here = String::new();
        let check = project_check(&repo);
        let mut asked = String::new();
        if let Some(output) = failed {
            let command = check.as_deref().unwrap_or_default();
            asked += &format!(
                "La comprobación del proyecto ({command}) falló en tu rama con esta salida:\n\n\
                 ```\n{output}\n```\n\nCorrígelo y vuelve a correrla antes del commit.\n\n"
            );
        }
        if !message.is_empty() {
            asked += &format!("Revisaron tu trabajo en esta rama y piden cambios: {message}\n\n");
        }
        s.prompt = format!(
            "{asked}Ajusta lo que haga falta y vuelve a hacer commit. La tarea original era:\n\n{}",
            s.prompt
        );
        let path = crate::agents::worktree_path(&repo, &branch);
        let task = task_text(
            &s,
            crate::project_map::find(&repo),
            None,
            "",
            check.as_deref(),
            project_instructions(&repo).as_deref(),
        );
        if let Err(e) = write_task(&path, &task) {
            self.show_toast(&e);
            return;
        }
        let catalog = crate::orchestrator::catalog(&self.settings);
        let found = pane.and_then(|pane| {
            let tab = self.tabs.iter_mut().find(|t| t.agent_run == Some(pane))?;
            tab.panes_mut()?.get_mut(pane)?;
            Some(tab)
        });
        let pane = match (found, pane) {
            (Some(tab), Some(pane)) => {
                let session = tab.panes_mut().and_then(|p| p.get_mut(pane)).unwrap();
                let shell = &crate::pty::SHELLS[session.kind];
                let command = agent_command(shell, &s.executor, &catalog, TASK_PROMPT);
                let input = crate::agents::launch_input(shell, None, &command);
                session.write(input.as_bytes());
                session.agent = Some(AgentWatch::new(0));
                tab.agent_command = Some(command);
                tab.started = Some(Instant::now());
                pane
            }
            // Sin su pestaña (se cerró, u Orion se volvió a abrir): una nueva en su worktree.
            _ => {
                let command = |shell: &crate::pty::ShellKind| {
                    agent_command(shell, &s.executor, &catalog, TASK_PROMPT)
                };
                if !self.launch_agent(ctx, Some(path.clone()), &s.title, false, command) {
                    self.show_toast(t("No pude abrir una pestaña para su agente"));
                    return;
                }
                let tab = &mut self.tabs[self.active];
                (tab.repo, tab.worktree) = (Some(repo), Some(path));
                tab.branch = Some(branch.clone());
                tab.task = Some(s.title.clone());
                tab.model = Some(view::display_name(&s.executor));
                tab.agent_run.unwrap_or(tab.focus)
            }
        };
        let o = &mut self.orchestrate.list[k];
        o.reviews.remove(&branch);
        o.committed.remove(&branch);
        o.since.insert(pane, Instant::now());
        o.plan[i].1 = Run::Working { pane, branch, base };
        ctx.request_repaint();
    }

    /// Abre la subtarea `i` del proyecto `k` en un worktree que parte de las ramas de sus
    /// dependencias. Además del estado, un aviso si arrancó con una fusión a medias que tiene
    /// que resolver.
    fn start_subtask(
        &mut self,
        ctx: &egui::Context,
        k: usize,
        i: usize,
        prepared: Result<Prepared, String>,
    ) -> (Run, Option<String>) {
        let s = self.orchestrate.list[k].plan[i].0.clone();
        let repo = self.orchestrate.list[k].dir.clone();
        let prepared = match prepared {
            Ok(ready) => ready,
            Err(e) => return (Run::Blocked(e), None),
        };
        let Prepared {
            path, branch, base, ..
        } = prepared;
        // Con una fusión a medias, lo primero que lee el agente es qué chocó y cómo cerrarla.
        let notice = prepared.conflict.as_ref().map(|conflict| {
            let files = conflict.files.join(", ");
            tf(
                "«{title}» arrancó con un conflicto para resolver en {files}",
                &[("title", &s.title), ("files", &files)],
            )
        });
        let plan = &self.orchestrate.list[k].plan;
        let deps: Vec<(String, String, String)> = (s.after.iter())
            .filter_map(|&j| match &plan.get(j)? {
                (dep, Run::Done { branch, base, .. }) => {
                    Some((dep.title.clone(), branch.clone(), base.clone()))
                }
                _ => None,
            })
            .collect();
        let task = task_text(
            &s,
            crate::project_map::find(&repo),
            prepared.conflict.as_ref(),
            &dependency_notes(&repo, &deps),
            project_check(&repo).as_deref(),
            project_instructions(&repo).as_deref(),
        );
        if let Err(e) = write_task(&path, &task) {
            return (Run::Blocked(e), None);
        }
        let catalog = crate::orchestrator::catalog(&self.settings);
        let command = |shell: &crate::pty::ShellKind| {
            agent_command(shell, &s.executor, &catalog, TASK_PROMPT)
        };
        if !self.launch_agent(ctx, Some(path.clone()), &s.title, false, command) {
            return (Run::Blocked(t("no pude abrir su pestaña").into()), None);
        }
        // `launch_agent` la tomó por una terminal en esa carpeta: es un worktree de `repo`.
        let tab = &mut self.tabs[self.active];
        (tab.repo, tab.worktree) = (Some(repo), Some(path));
        // Lo que su banda cuenta: su rama, qué se le pidió y con qué modelo corre.
        tab.branch = Some(branch.clone());
        tab.task = Some(s.title.clone());
        tab.model = Some(view::display_name(&s.executor));
        let pane = tab.agent_run.unwrap_or(tab.focus);
        self.orchestrate.list[k].since.insert(pane, Instant::now());
        (Run::Working { pane, branch, base }, notice)
    }
}

struct TabCandidate<'a> {
    id: u64,
    agent_run: Option<u64>,
    has_agent: bool,
    parent: Option<u64>,
    repo: Option<&'a Path>,
    worktree: Option<&'a Path>,
    branch: Option<&'a str>,
}

/// Busca el `id` de la pestaña del agente de una subtarea para colgarle su terminal de «Probar».
/// Primero intenta por `agent_run`; si `pane` es `None` (p. ej. tras aprobar o reabrir Orion) o el
/// id ya no coincide, busca la pestaña raíz del agente en ese worktree o rama del mismo repo.
fn try_parent(
    tabs: &[TabCandidate<'_>],
    pane: Option<u64>,
    repo: &Path,
    worktree: &Path,
    branch: &str,
) -> Option<u64> {
    if let Some(id) = pane
        && let Some(agent) = tabs
            .iter()
            .find(|t| t.agent_run == Some(id) && t.parent.is_none())
    {
        return Some(agent.id);
    }
    let repo_key = same_path_key(repo);
    let worktree_key = same_path_key(worktree);
    tabs.iter()
        .find(|t| {
            t.parent.is_none()
                && t.has_agent
                && (t.worktree.is_some_and(|w| same_path_key(w) == worktree_key)
                    || (t.branch == Some(branch)
                        && t.repo.is_some_and(|r| same_path_key(r) == repo_key)))
        })
        .map(|t| t.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(code: Option<i32>, commits: bool) -> Run {
        Run::Done {
            branch: "orion/a-1".into(),
            base: "abc".into(),
            code,
            commits,
        }
    }

    #[test]
    fn a_saved_plan_comes_back_without_its_agents() {
        let subtask = |title: &str, after: Vec<usize>| Subtask {
            title: title.into(),
            prompt: "p".into(),
            executor: "e".into(),
            after,
            ..Subtask::default()
        };
        let working = Run::Working {
            pane: 7,
            branch: "orion/a-1".into(),
            base: "abc".into(),
        };
        let stored = Stored {
            dir: PathBuf::from("repo"),
            prefs: Prefs::default(),
            title: String::new(),
            plan: vec![
                (subtask("a", vec![]), working),
                (subtask("b", vec![]), done(Some(0), true)),
                (subtask("c", vec![0, 1]), Run::Waiting),
            ],
        };
        let text = serde_json::to_string(&stored).unwrap();
        let read: Stored = serde_json::from_str(&text).unwrap();
        assert_eq!(read.plan, stored.plan);

        let plan = interrupted(read.plan);
        // La que trabajaba queda cerrada (se puede reintentar); las demás, igual.
        assert!(matches!(&plan[0].1, Run::Closed { branch, .. } if branch == "orion/a-1"));
        assert!(plan[0].1.can_retry() && !plan[0].1.succeeded());
        assert!(plan[1].1.succeeded());
        assert_eq!(plan[2].1, Run::Waiting);
    }

    #[test]
    fn a_good_finish_waits_for_review_before_releasing_dependents() {
        let finish =
            |code, commits| Run::finished(7, "orion/a-1".into(), "abc".into(), code, commits);
        // Bien y con commits: a revisión, y quien depende de ella sigue esperando.
        for code in [None, Some(0)] {
            let run = finish(code, true);
            assert!(matches!(run, Run::Review { pane: Some(7), .. }));
            assert_eq!(gate(&[("a", run.dep())]), Gate::Wait);
            assert!(!run.succeeded() && !run.can_retry());
        }
        // Sin commits o con error no hay nada que revisar: bloquea como siempre.
        assert!(matches!(finish(Some(0), false), Run::Done { .. }));
        assert!(matches!(finish(Some(1), true), Run::Done { .. }));
        // Aprobada (`Done` con commits), libera.
        assert_eq!(gate(&[("a", done(None, true).dep())]), Gate::Ready);
    }

    #[test]
    fn retry_rechecks_commits_that_arrived_late() {
        // El agente se cortó antes del commit; el commit se hizo después, a mano.
        let mut run = done(Some(1), false);
        assert!(run.can_retry());
        let mut asked = None;
        run.retry(|base, branch| {
            asked = Some((base.to_string(), branch.to_string()));
            true
        });
        assert_eq!(asked, Some(("abc".into(), "orion/a-1".into())));
        // Ya no bloquea, pero tampoco se aprueba sola: pasa a revisión, sin pestaña conocida.
        assert!(matches!(run, Run::Review { pane: None, .. }));
        assert_eq!(gate(&[("a", run.dep())]), Gate::Wait);
        assert!(!run.can_retry() && !run.succeeded());
    }

    #[test]
    fn a_failed_check_blocks_dependents_until_retried() {
        let mut run = Run::CheckFailed {
            pane: Some(7),
            branch: "orion/a-1".into(),
            base: "abc".into(),
            output: "error: boom".into(),
        };
        assert!(run.can_retry() && !run.succeeded());
        let (why, bad) = run.label("a");
        assert!(bad && why.contains("boom"));
        assert!(
            matches!(gate(&[("a", run.dep())]), Gate::Blocked(w) if w.contains("comprobación"))
        );
        // Reintentar con commits vuelve a «por revisar»; `start_check` lo pasa a «comprobando»
        // y, si pasa, otra vez a «por revisar», sin perder la pestaña de «Pedir cambios».
        run.retry(|_, _| true);
        assert!(matches!(run, Run::Review { pane: Some(7), .. }));
        // Mientras comprueba, las que dependen de ella esperan.
        let checking = Run::Checking {
            pane: Some(7),
            branch: "b".into(),
            base: "c".into(),
        };
        assert_eq!(gate(&[("a", checking.dep())]), Gate::Wait);
    }

    #[test]
    fn a_reloaded_plan_forgets_tab_ids_it_cannot_trust() {
        let subtask = Subtask {
            title: "a".into(),
            ..Subtask::default()
        };
        let (branch, base) = (String::from("orion/a-1"), String::from("abc"));
        let plan = interrupted(vec![
            (
                subtask.clone(),
                Run::Review {
                    pane: Some(3),
                    branch: branch.clone(),
                    base: base.clone(),
                },
            ),
            (
                subtask.clone(),
                Run::CheckFailed {
                    pane: Some(4),
                    branch: branch.clone(),
                    base: base.clone(),
                    output: "boom".into(),
                },
            ),
            (
                subtask,
                Run::Checking {
                    pane: Some(5),
                    branch,
                    base,
                },
            ),
        ]);
        // Al abrir Orion de nuevo el id 3 puede ser la pestaña de otro agente.
        assert!(matches!(plan[0].1, Run::Review { pane: None, .. }));
        assert!(matches!(plan[1].1, Run::CheckFailed { pane: None, .. }));
        // Una comprobación cortada queda cerrada y, al reintentar, vuelve a revisión.
        assert!(matches!(plan[2].1, Run::Closed { .. }));
        // Un plan guardado antes de este cambio (con el id como número) se sigue leyendo.
        let old = r#"{"Review":{"pane":7,"branch":"b","base":"c"}}"#;
        let run: Run = serde_json::from_str(old).unwrap();
        assert!(matches!(run, Run::Review { pane: Some(7), .. }));
    }

    #[test]
    fn retry_without_commits_still_blocks() {
        let mut run = done(None, false);
        run.retry(|_, _| false);
        assert!(run.can_retry());
        assert!(matches!(gate(&[("a", run.dep())]), Gate::Blocked(_)));
    }

    #[test]
    fn retry_a_closed_tab_or_a_blocked_subtask() {
        let mut closed = Run::Closed {
            branch: "orion/a-1".into(),
            base: "abc".into(),
        };
        assert!(closed.can_retry());
        closed.retry(|_, _| true);
        assert!(matches!(closed, Run::Review { pane: None, .. }));

        let mut blocked = Run::Blocked("«a» terminó sin hacer commit en su rama".into());
        assert!(blocked.can_retry());
        blocked.retry(|_, _| unreachable!("una bloqueada no mira commits"));
        assert!(matches!(blocked, Run::Waiting));

        // Lo que está en curso o salió bien no se reintenta.
        assert!(!Run::Waiting.can_retry());
        assert!(!done(Some(0), true).can_retry());
    }

    #[test]
    fn auto_goes_by_round_and_only_approves_what_is_up_for_review() {
        let mut plan = [
            subtask("a"),
            subtask("b"),
            Subtask {
                after: vec![0],
                ..subtask("c")
            },
        ];
        set_auto(plan.iter_mut(), 2, true);
        assert_eq!(
            plan.iter().map(|s| s.auto).collect::<Vec<_>>(),
            [false, false, true]
        );
        set_auto(plan.iter_mut(), 2, false);
        assert!(plan.iter().all(|s| !s.auto));

        let mut review = Run::Review {
            pane: None,
            branch: "b".into(),
            base: "c".into(),
        };
        assert!(review.approve());
        assert_eq!(gate(&[("a", review.dep())]), Gate::Ready);
        // Lo que no pasó la comprobación no se aprueba solo: sigue bloqueando a sus dependientes.
        let mut failed = Run::CheckFailed {
            pane: None,
            branch: "b".into(),
            base: "c".into(),
            output: "x".into(),
        };
        assert!(!failed.approve());
        assert!(matches!(gate(&[("a", failed.dep())]), Gate::Blocked(_)));
    }

    fn subtask(title: &str) -> Subtask {
        Subtask {
            title: title.into(),
            prompt: "p".into(),
            executor: "e".into(),
            after: vec![],
            ..Subtask::default()
        }
    }

    /// Un orquestador de `dir` con un plan lanzado de una subtarea.
    fn with_plan(dir: &str) -> Orchestrate {
        Orchestrate {
            dir: PathBuf::from(dir),
            plan: vec![(subtask("a"), Run::Waiting)],
            ..Orchestrate::default()
        }
    }

    #[test]
    fn forget_keeps_the_orchestrator_to_write_another_task() {
        let mut os = Orchestrators {
            list: vec![Orchestrate {
                paused: true,
                ..with_plan("repo")
            }],
            ..Orchestrators::default()
        };
        os.list[0].forget();
        // Sigue en la lista (su pestaña lo muestra) y listo para otra tarea.
        let o = &os.list[0];
        assert!(
            matches!(o.step(), Step::Writing),
            "vuelve a escribir una tarea"
        );
        assert!(o.plan.is_empty());
        assert!(!o.paused);
    }

    #[test]
    fn a_plan_left_behind_goes_to_the_history_and_is_saved_with_the_prefs() {
        let mut os = Orchestrators {
            list: vec![Orchestrate {
                title: "Grilla en la GPU".into(),
                integrated: Some("feat/grilla".into()),
                ..with_plan("repo")
            }],
            ..Orchestrators::default()
        };
        os.list[0].forget();
        let past = Past {
            title: "Grilla en la GPU".into(),
            total: 1,
            done: 0,
            branch: Some("feat/grilla".into()),
        };
        assert_eq!(os.list[0].history, std::slice::from_ref(&past));
        // El siguiente plan no hereda la rama integrada del anterior.
        assert_eq!(os.list[0].integrated, None);
        // Se guarda con lo elegido y vuelve en un orquestador nuevo del mismo repo.
        os.remember(0);
        let back = Orchestrators::from_stored(os.stored());
        assert_eq!(back.new_for(PathBuf::from("repo")).history, [past]);
        // Sin título (un plan guardado por un Orion de antes), se nombra por su primera subtarea.
        let mut old = with_plan("repo");
        old.forget();
        assert_eq!(old.history[0].title, "a");
        // Solo se recuerdan los últimos.
        for _ in 0..HISTORY + 2 {
            old.plan = vec![(subtask("b"), Run::Waiting)];
            old.forget();
        }
        assert_eq!(old.history.len(), HISTORY);
    }

    #[test]
    fn a_plan_is_named_by_the_first_line_of_its_task() {
        assert_eq!(
            first_line("\n  Arregla el scroll  \nCon tests"),
            "Arregla el scroll"
        );
        let long = "x".repeat(100);
        assert_eq!(first_line(&long).chars().count(), 81);
        assert!(first_line(&long).ends_with('…'));
    }

    #[test]
    fn each_repo_gets_its_own_orchestrator() {
        let mut os = Orchestrators::default();
        os.open(Path::new("C:/repos/a"));
        os.list[0].plan = with_plan("C:/repos/a").plan;
        // Otro repo: uno nuevo; el de antes sigue con su plan.
        os.open(Path::new("C:/repos/b"));
        assert_eq!(os.list.len(), 2);
        assert_eq!(os.list[1].dir, PathBuf::from("C:/repos/b"));
        assert_eq!(os.list[0].plan.len(), 1);
        // El mismo repo escrito de otra forma (mayúsculas, barras) vuelve al suyo, no crea otro.
        os.open(Path::new(r"C:\Repos\A"));
        assert_eq!(os.list.len(), 2);
        assert_eq!(os.index_of(Path::new(r"C:\Repos\A")), Some(0));
    }

    #[test]
    fn show_with_context_prefills_appends_and_respects_active_plan() {
        let mut os = Orchestrators::default();
        let repo = PathBuf::from("C:/repos/orion");

        // En tarea vacía: pre-carga el contexto.
        assert!(os.show_with_context(&repo, "Foco: src/a.rs"));
        let k = os.index_of(&repo).unwrap();
        assert_eq!(os.list[k].task, "Foco: src/a.rs\n\n");

        // Con texto existente: agrega al final sin pisarlo.
        os.list[k].task = "Cambiar timeout".into();
        assert!(os.show_with_context(&repo, "Foco: src/b.rs"));
        assert_eq!(os.list[k].task, "Cambiar timeout\n\nFoco: src/b.rs\n");

        // Con plan activo: no sobrescribe y devuelve false.
        os.list[k].plan = with_plan("C:/repos/orion").plan;
        let before = os.list[k].task.clone();
        assert!(!os.show_with_context(&repo, "Foco: src/c.rs"));
        assert_eq!(os.list[k].task, before);
    }
    #[test]
    fn closing_the_tab_keeps_what_there_is_to_lose() {
        let mut os = Orchestrators {
            list: vec![with_plan("a"), Orchestrate::default(), with_plan("c")],
            ..Orchestrators::default()
        };
        os.list[1].dir = PathBuf::from("b");
        os.list[0].linking = Some(0);
        // Con un plan en curso sigue en la lista: reabrir la pestaña lo muestra igual. Lo que se
        // estaba haciendo en ella (aquí, unir dos círculos del grafo), no.
        os.closed(Path::new("a"));
        assert_eq!(os.list.len(), 3);
        assert_eq!(os.list[0].plan.len(), 1);
        assert!(os.list[0].linking.is_none());
        // Sin tarea ni plan no hay nada que perder: se olvida.
        os.closed(Path::new("b"));
        let dirs: Vec<&PathBuf> = os.list.iter().map(|o| &o.dir).collect();
        assert_eq!(dirs, [&PathBuf::from("a"), &PathBuf::from("c")]);
        // Con una tarea escrita, se queda.
        os.open(Path::new("d"));
        os.list[2].task = "algo".into();
        os.closed(Path::new("d"));
        assert_eq!(os.list.len(), 3);
    }

    #[test]
    fn a_pasted_image_shrinks_to_a_small_thumbnail_keeping_its_shape() {
        let red = egui::Color32::from_rgb(200, 0, 0);
        let capture = egui::ColorImage::new([1920, 1080], vec![red; 1920 * 1080]);
        let thumb = thumbnail(&capture, 240);
        assert_eq!(thumb.size, [240, 135]);
        assert!(thumb.pixels.iter().all(|&c| c == red));
        // Una chica queda como está, y una vacía no rompe nada.
        let small = egui::ColorImage::new([10, 4], vec![red; 40]);
        assert_eq!(thumbnail(&small, 240).size, [10, 4]);
        assert_eq!(thumbnail(&egui::ColorImage::default(), 240).size, [0, 0]);
    }

    #[test]
    fn progress_counts_the_finished_and_the_working() {
        let mut os = Orchestrators::default();
        assert_eq!(os.progress(Path::new("a")), None, "sin orquestador");
        os.open(Path::new("a"));
        assert_eq!(os.progress(Path::new("a")), None, "sin plan lanzado");
        let working = Run::Working {
            pane: 1,
            branch: "b1".into(),
            base: "x".into(),
        };
        let checking = Run::Checking {
            pane: None,
            branch: "b2".into(),
            base: "x".into(),
        };
        os.list[0].plan = vec![
            (subtask("1"), done(None, true)),
            (subtask("2"), working),
            (subtask("3"), checking),
            // Terminó sin commits: no cuenta como terminada (bloquea a las que dependen de ella).
            (subtask("4"), done(Some(0), false)),
            (subtask("5"), Run::Waiting),
        ];
        let progress = Progress {
            done: 1,
            total: 5,
            working: 2,
            paused: false,
        };
        assert_eq!(os.progress(Path::new("A")), Some(progress));
        for (_, run) in &mut os.list[0].plan {
            *run = done(Some(0), true);
        }
        os.list[0].paused = true;
        let progress = Progress {
            done: 5,
            total: 5,
            working: 0,
            paused: true,
        };
        assert_eq!(os.progress(Path::new("a")), Some(progress));
    }

    #[test]
    fn every_unfinished_plan_is_saved_and_comes_back_paused() {
        let os = Orchestrators {
            list: vec![with_plan("a"), Orchestrate::default(), with_plan("b")],
            ..Orchestrators::default()
        };
        let text = serde_json::to_string(&os.stored()).unwrap();
        // Sin plan lanzado no se guarda nada.
        let back = Orchestrators::from_stored(parse_stored(&text));
        let dirs: Vec<&PathBuf> = back.list.iter().map(|o| &o.dir).collect();
        assert_eq!(dirs, [&PathBuf::from("a"), &PathBuf::from("b")]);
        assert!(back.list.iter().all(|o| o.paused && o.plan == o.saved));
        // Un plan que ya salió entero bien no vuelve.
        let finished = vec![Stored {
            dir: PathBuf::from("a"),
            prefs: Prefs::default(),
            title: String::new(),
            plan: vec![(subtask("a"), done(Some(0), true))],
        }];
        assert!(Orchestrators::from_stored(finished).list.is_empty());
    }

    #[test]
    fn a_saved_plan_without_files_still_reads() {
        let old =
            r#"[{"dir":"repo","plan":[[{"title":"T","prompt":"p","executor":"x"},"Waiting"]]}]"#;
        let stored = parse_stored(old);
        let subtask = &stored[0].plan[0].0;
        assert!(subtask.files.is_empty() && subtask.start_here.is_empty());
    }

    #[test]
    fn the_old_single_plan_file_still_reads() {
        // Así guardaba Orion un solo plan, antes de un orquestador por proyecto.
        let plan = vec![(subtask("a"), Run::Waiting)];
        let json = serde_json::to_string(&plan).unwrap();
        let single = format!(r#"{{"dir":"repo","plan":{json}}}"#);
        // Y así la lista, antes de las preferencias.
        for text in [format!("[{single}]"), single] {
            let read = parse_stored(&text);
            assert_eq!(read.len(), 1);
            assert_eq!(read[0].dir, PathBuf::from("repo"));
            assert_eq!(read[0].plan, plan);
            assert_eq!(read[0].prefs, Prefs::default());
        }
        assert!(parse_stored("no es json").is_empty());
    }

    #[test]
    fn a_project_from_another_version_is_kept_without_losing_the_rest() {
        let os = Orchestrators {
            list: vec![with_plan("a")],
            ..Orchestrators::default()
        };
        let mut all: Vec<serde_json::Value> = (os.stored().iter())
            .map(|s| serde_json::to_value(s).unwrap())
            .collect();
        // Uno que guardó un Orion más nuevo, con un estado que este no conoce.
        let newer = serde_json::json!({
            "dir": "b",
            "plan": [[{"title": "x", "prompt": "p", "executor": "e"}, {"Futuro": {"algo": 1}}]],
        });
        all.push(newer.clone());
        let text = serde_json::to_string(&all).unwrap();
        let (stored, unread) = split_stored(&text).unwrap();
        // El que se entiende sigue ahí; el otro queda tal cual, para volver a escribirlo.
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].dir, PathBuf::from("a"));
        assert_eq!(unread, vec![newer]);
        // Lo que ni es JSON (se cortó al escribirse) no se confunde con una lista vacía.
        assert!(split_stored("[{\"dir\": \"a\", \"pla").is_none());
    }

    #[test]
    fn saved_claude_models_move_to_their_family() {
        let mut prefs = Prefs {
            planner: Some("claude-fable-5-2".into()),
            excluded: HashSet::from(["claude-haiku-5-5".into(), "codex".into()]),
            history: Vec::new(),
        };
        prefs.update_ids(&crate::config::Settings::default());
        assert_eq!(prefs.planner.as_deref(), Some("claude-fable"));
        let off = HashSet::from(["claude-haiku".to_string(), "codex".to_string()]);
        assert_eq!(prefs.excluded, off);
        // El planificador convertido existe: no cae al primero de la lista.
        let all = crate::orchestrator::all_planners();
        assert!(all.iter().any(|p| Some(&p.id) == prefs.planner.as_ref()));
    }

    #[test]
    fn each_repo_remembers_its_planner_and_team() {
        let mut os = Orchestrators::default();
        let chosen = [("a", "gemini", "x"), ("b", "ya-no-existe", "y")];
        for (k, (dir, planner, off)) in chosen.into_iter().enumerate() {
            os.list.push(Orchestrate {
                dir: PathBuf::from(dir),
                chosen: Some(planner.into()),
                excluded: HashSet::from([off.to_string()]),
                ..Orchestrate::default()
            });
            os.remember(k);
        }
        // Sin plan y con los orquestadores olvidados, las preferencias igual se guardan.
        os.list.clear();
        let text = serde_json::to_string(&os.stored()).unwrap();
        let back = Orchestrators::from_stored(parse_stored(&text));
        assert!(back.list.is_empty(), "sin plan no hay pestaña");

        // El mismo repo escrito en mayúsculas recupera lo suyo.
        let a = back.new_for(PathBuf::from("A"));
        let b = back.new_for(PathBuf::from("b"));
        assert_eq!(a.chosen.as_deref(), Some("gemini"));
        assert_eq!(a.excluded, HashSet::from(["x".to_string()]));
        // También se recuerda un id que ya no existe: la caída al primero va al elegir el índice.
        assert_eq!(b.chosen.as_deref(), Some("ya-no-existe"));
        assert_eq!(b.excluded, HashSet::from(["y".to_string()]));

        let all = crate::orchestrator::all_planners();
        let gemini = all.iter().position(|p| p.id == "gemini").unwrap();
        assert_eq!(planner_index(a.chosen.as_deref(), &[1, gemini]), gemini);
        // Desconocido o sin instalar: el primero disponible.
        assert_eq!(planner_index(b.chosen.as_deref(), &[1, gemini]), 1);
        assert_eq!(planner_index(a.chosen.as_deref(), &[2]), 2);
    }

    #[test]
    fn working_subtask_finds_only_running_panes() {
        let os = Orchestrators {
            list: vec![
                Orchestrate {
                    dir: PathBuf::from("a"),
                    plan: vec![
                        (subtask("espera"), Run::Waiting),
                        (
                            subtask("en-marcha"),
                            Run::Working {
                                pane: 42,
                                branch: "orion/a-2".into(),
                                base: "HEAD".into(),
                            },
                        ),
                    ],
                    ..Orchestrate::default()
                },
                Orchestrate {
                    dir: PathBuf::from("b"),
                    plan: vec![(
                        subtask("revision"),
                        Run::Review {
                            pane: Some(7),
                            branch: "orion/b-1".into(),
                            base: "HEAD".into(),
                        },
                    )],
                    ..Orchestrate::default()
                },
            ],
            ..Orchestrators::default()
        };
        assert_eq!(os.working_subtask(42), Some((0, 1)));
        assert_eq!(os.working_subtask(7), None);
        assert_eq!(os.working_subtask(99), None);
    }

    #[test]
    fn try_parent_falls_back_to_worktree_or_branch_when_pane_is_missing() {
        let repo = Path::new("/repo");
        let wt1 = Path::new("/repo/.orion/worktrees/a-1");
        let wt2 = Path::new("/repo/.orion/worktrees/a-2");
        let tabs = vec![
            TabCandidate {
                id: 10,
                agent_run: Some(100),
                has_agent: true,
                parent: None,
                repo: Some(repo),
                worktree: Some(wt1),
                branch: Some("orion/a-1"),
            },
            TabCandidate {
                id: 20,
                agent_run: None, // p. ej. pestaña restaurada sin retomar todavía
                has_agent: true,
                parent: None,
                repo: Some(repo),
                worktree: Some(wt2),
                branch: Some("orion/a-2"),
            },
            TabCandidate {
                id: 30,
                agent_run: None,
                has_agent: false, // terminal suelta de «Probar» sin agente
                parent: None,
                repo: Some(repo),
                worktree: Some(Path::new("/repo/.orion/worktrees/a-3")),
                branch: Some("orion/a-3"),
            },
        ];

        // Con `pane` conocido, lo encuentra por `agent_run`.
        assert_eq!(
            try_parent(&tabs, Some(100), repo, wt1, "orion/a-1"),
            Some(10)
        );
        // Con `pane` en `None` (p. ej. `Run::Done` o `Run::Review { pane: None, .. }`), cae al worktree.
        assert_eq!(try_parent(&tabs, None, repo, wt1, "orion/a-1"), Some(10));
        // Con `pane` desactualizado (tras restaurar), encuentra el segundo agente por worktree.
        assert_eq!(
            try_parent(&tabs, Some(999), repo, wt2, "orion/a-2"),
            Some(20)
        );
        // Sin worktree coincidente, encuentra por rama y mismo repo.
        assert_eq!(
            try_parent(
                &tabs,
                None,
                repo,
                Path::new("/otro/worktree/a-2"),
                "orion/a-2",
            ),
            Some(20)
        );
        // No cuelga de una terminal suelta sin agente.
        assert_eq!(
            try_parent(
                &tabs,
                None,
                repo,
                Path::new("/repo/.orion/worktrees/a-3"),
                "orion/a-3",
            ),
            None
        );
    }
}
