//! La vista "Grafo": las ramas y los commits del repo, uno por fila, en cuatro columnas
//! (refs, grafo, mensaje y fecha) que nunca se pisan.
//!
//! El dibujo sigue a GitKraken: cada rama corre recta por su carril y cambia de carril solo en
//! la fila de un commit, con un codo redondeado; cada fila lleva una banda tenue del color de
//! su carril que une el nodo con el mensaje, y las refs son chips del mismo color unidos al
//! nodo por una línea. Todos los colores salen del tema: al cambiarlo, el grafo cambia con él.
//!
//! Con el clic derecho, una rama ya fusionada se pliega en una sola fila; un clic la despliega.

use super::chrome::{
    Icon, icon_text_button, label, medium, paint_icon, row_background, search_field,
    selectable_row, toggle,
};
use super::graph_actions::{self, Actions, Target};
use super::graph_panels::Panels;
use super::{motion, popmenu};
use crate::colors::{mix, readable, theme};
use crate::git_graph::{self, Branch, Commit, Graph, Refs, Row};
use crate::i18n::{t, tf};
use eframe::egui::epaint::PathShape;
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rangef, Rect, Sense, Stroke, StrokeKind, pos2,
    vec2,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Alto fijo de cada fila (lo necesita `show_rows`).
pub(super) const ROW: f32 = 30.0;
/// Distancia entre carriles.
const LANE: f32 = 22.0;
/// Margen a cada lado de los carriles, dentro de la columna del grafo.
const PAD: f32 = 8.0;
/// Radio del nodo de un commit y del punto de un merge.
const NODE: f32 = 9.0;
const MERGE_NODE: f32 = 4.5;
/// Grosor de las líneas y radio de sus codos (menos de media fila: el codo cabe en su fila).
const LINE: f32 = 2.0;
const BEND: f32 = 9.0;
/// Alto de un chip de ref y ancho del contador "+N" de las que no caben.
const CHIP_H: f32 = 20.0;
const BADGE_W: f32 = 28.0;
/// Ancho inicial de la columna de refs y sus límites al arrastrar el borde.
const REFS_W: f32 = 170.0;
const REFS_MIN: f32 = 60.0;
const REFS_MAX: f32 = 420.0;
/// Ancho máximo de la columna del grafo (si hay más carriles, los últimos se desvanecen) y
/// sus límites al arrastrar el borde.
const GRAPH_W: f32 = 260.0;
const GRAPH_MIN: f32 = LANE + 2.0 * PAD;
const GRAPH_MAX: f32 = 900.0;
/// Alto de la fila de encabezado de columnas.
const HEADER: f32 = 24.0;
/// Columna de la fecha, el mínimo que se deja al mensaje y el aire entre grafo y mensaje.
const DATE_W: f32 = 88.0;
const MESSAGE_MIN: f32 = 140.0;
const GAP: f32 = 10.0;
/// Colores ANSI para los carriles: sin negros, grises ni blancos (0, 7, 8 y 15).
const LANE_COLORS: [usize; 12] = [4, 2, 5, 3, 6, 1, 12, 10, 13, 11, 14, 9];

/// Qué se compara tras un clic en el commit `clicked`: con Ctrl, desde el que ya se comparaba
/// (o, si no, desde el elegido) hasta él; sin Ctrl, o sobre el mismo commit, nada.
fn compare_on_click(
    command: bool,
    comparing: Option<(String, String)>,
    selected: Option<String>,
    clicked: &str,
) -> Option<(String, String)> {
    if !command {
        return None;
    }
    let from = comparing.map(|(from, _)| from).or(selected)?;
    (from != clicked).then(|| (from, clicked.to_string()))
}

/// Si el asunto termina en «(#N)», como deja un squash merge de GitHub: el asunto sin eso y N.
fn pr_suffix(subject: &str) -> Option<(&str, u32)> {
    let rest = subject.trim_end().strip_suffix(')')?;
    let (text, n) = rest.rsplit_once("(#")?;
    let n: u32 = n
        .parse()
        .ok()
        .filter(|_| n.bytes().all(|b| b.is_ascii_digit()))?;
    Some((text.trim_end(), n))
}

/// El estado de la vista.
pub(super) struct GraphView {
    /// El grafo que se ve: cada rama plegada ocupa una sola fila.
    pub(super) graph: Graph,
    /// Todos los commits leídos, sin plegar.
    all: Vec<Commit>,
    /// Las ramas fusionadas que hay en `all`.
    branches: Vec<Branch>,
    /// Puntas de las ramas plegadas (por hash, para que sobrevivan a las recargas).
    /// ponytail: dura lo que la pestaña; para recordarlo habría que guardarlo por repo.
    folded: HashSet<String>,
    /// Los commits que esconde cada fila plegada, por el hash de la fila.
    hidden: HashMap<String, Vec<Commit>>,
    /// Índice en `graph.commits`. Al recargar el grafo se vuelve a ubicar por id (ver `replace`).
    pub(super) selected: Option<usize>,
    /// Dos commits que se comparan (desde, hasta), por hash: Ctrl+clic en un segundo commit o
    /// «Comparar con la rama actual». Mientras haya, el detalle muestra su diff.
    pub(super) compare: Option<(String, String)>,
    /// La página del repo en GitHub: con ella, el «(#N)» de un squash merge es una insignia
    /// que abre su PR.
    pub(super) github: Option<String>,
    pub(super) filter: String,
    pub(super) show_remotes: bool,
    pub(super) show_tags: bool,
    /// Fila a la que la lista se desplaza en el próximo frame.
    pub(super) scroll_to: Option<usize>,
    /// Archivos con cambios sin commitear: si hay, la primera fila es el WIP.
    pub(super) wip: usize,
    /// El WIP está elegido (su panel está abierto).
    pub(super) wip_open: bool,
    /// Los commits que se vieron en el último frame.
    visible: std::ops::Range<usize>,
    /// Ancho de la columna de refs, que se ajusta arrastrando su borde.
    refs_w: f32,
    /// Ancho máximo de la columna del grafo, que se ajusta arrastrando su borde.
    graph_w: f32,
}

/// Qué clase de ref muestra un chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RefKind {
    /// La rama actual (`HEAD -> rama`).
    Head,
    /// HEAD suelto, sin rama.
    Detached,
    Local,
    /// Una rama remota que no tiene una local en el mismo commit.
    Remote,
    Tag,
    Stash,
}

/// Un chip de ref. Una rama local y su remota en el mismo commit van juntas, en un solo chip
/// con una nube (como GitKraken): es lo normal tras un push y así no se duplica cada rama.
#[derive(Clone, Debug, PartialEq)]
struct RefLabel {
    kind: RefKind,
    name: String,
    /// La remota que apunta al mismo commit que esta rama local.
    remote: Option<String>,
}

impl RefLabel {
    /// Sobre qué ref actúan su menú y su doble clic.
    fn target(&self) -> Option<Target> {
        match self.kind {
            RefKind::Head | RefKind::Local => Some(Target::Local(self.name.clone())),
            RefKind::Remote => Some(Target::Remote(self.name.clone())),
            RefKind::Tag => Some(Target::Tag(self.name.clone())),
            RefKind::Detached | RefKind::Stash => None,
        }
    }

    /// Los nombres completos, para el tooltip.
    fn hover(&self) -> String {
        match &self.remote {
            Some(remote) => format!("{}\n{remote}", self.name),
            None => self.name.clone(),
        }
    }
}

/// ¿Es una rama remota (como las escribe `git log --decorate`)?
/// ponytail: solo `origin/` y `upstream/`; con otros nombres de remoto el chip sale como local.
/// `git_graph::Refs::remote` ya sabe cuáles lo son: habría que pasárselo a `ref_labels`.
fn is_remote(name: &str) -> bool {
    name.starts_with("origin/") || name.starts_with("upstream/")
}

/// Los chips de un commit, en orden de importancia: HEAD, ramas locales (las de los agentes
/// al final), remotas sin local, tags y el stash.
fn ref_labels(refs: &[String], remotes: bool, tags: bool) -> Vec<RefLabel> {
    let (mut head, mut detached, mut stash) = (None, false, false);
    let (mut locals, mut remote_names, mut tag_names) = (Vec::new(), Vec::new(), Vec::new());
    for name in refs {
        if let Some(tag) = name.strip_prefix("tag: ") {
            tag_names.push(tag);
        } else if let Some(branch) = name.strip_prefix("HEAD -> ") {
            head = Some(branch);
        } else if name == "HEAD" {
            detached = true;
        } else if name == "refs/stash" {
            stash = true;
        } else if is_remote(name) {
            // `origin/HEAD` solo dice cuál es la rama por defecto del remoto: es ruido.
            if !name.ends_with("/HEAD") {
                remote_names.push(name.as_str());
            }
        } else {
            locals.push(name.as_str());
        }
    }
    // Las ramas de los agentes, después de las de la persona.
    locals.sort_by_key(|name| name.starts_with("orion/"));

    let mut used = vec![false; remote_names.len()];
    let mut labels = Vec::new();
    if detached {
        labels.push(RefLabel {
            kind: RefKind::Detached,
            name: "HEAD".into(),
            remote: None,
        });
    }
    let branches = head.map(|b| (RefKind::Head, b)).into_iter();
    for (kind, name) in branches.chain(locals.into_iter().map(|b| (RefKind::Local, b))) {
        let twin = remote_names
            .iter()
            .enumerate()
            .position(|(k, r)| !used[k] && r.split_once('/').map(|(_, b)| b) == Some(name));
        if let Some(k) = twin {
            used[k] = true;
        }
        labels.push(RefLabel {
            kind,
            name: name.into(),
            remote: twin.filter(|_| remotes).map(|k| remote_names[k].into()),
        });
    }
    if remotes {
        for (k, name) in remote_names.iter().enumerate() {
            if !used[k] {
                labels.push(RefLabel {
                    kind: RefKind::Remote,
                    name: (*name).into(),
                    remote: None,
                });
            }
        }
    }
    if tags {
        labels.extend(tag_names.into_iter().map(|name| RefLabel {
            kind: RefKind::Tag,
            name: name.into(),
            remote: None,
        }));
    }
    if stash {
        labels.push(RefLabel {
            kind: RefKind::Stash,
            name: "stash".into(),
            remote: None,
        });
    }
    labels
}

/// A dónde lleva el doble clic en la fila de un commit.
#[derive(Debug, PartialEq)]
enum RowCheckout {
    Branch(String),
    /// Hay varias ramas en el commit: se pregunta.
    Pick(Vec<String>),
    /// Ninguna rama: HEAD quedaría suelto, se confirma.
    Commit,
    /// Ya se está ahí, o es un stash.
    Nothing,
}

/// Las locales van antes que las remotas. Si la actual está en ese commit, las demás se ofrecen
/// pero nunca se elige una sola: ya estabas ahí.
fn row_checkout(refs: &[String]) -> RowCheckout {
    // Todas las ramas, aunque los chips de las remotas estén ocultos.
    let labels = ref_labels(refs, true, false);
    let has = |kind| labels.iter().any(|l| l.kind == kind);
    let names = |kind| -> Vec<String> {
        (labels.iter().filter(|l| l.kind == kind))
            .map(|l| l.name.clone())
            .collect()
    };
    let mut branches = names(RefKind::Local);
    let here = has(RefKind::Head);
    if branches.is_empty() && !here {
        branches = names(RefKind::Remote);
    }
    match branches.len() {
        0 if here || has(RefKind::Detached) || has(RefKind::Stash) => RowCheckout::Nothing,
        0 => RowCheckout::Commit,
        1 if !here => RowCheckout::Branch(branches.remove(0)),
        _ => RowCheckout::Pick(branches),
    }
}

/// ¿El commit coincide con la búsqueda? `needle` ya viene en minúsculas.
fn matches(commit: &Commit, needle: &str) -> bool {
    [&commit.subject, &commit.author, &commit.id]
        .into_iter()
        .chain(&commit.refs)
        .any(|text| text.to_lowercase().contains(needle))
}

/// La fila que coincide (`hit`) y sigue a `from` entre `n` (o la anterior, con `back`),
/// dando la vuelta.
fn next_match(
    n: usize,
    from: Option<usize>,
    back: bool,
    hit: impl Fn(usize) -> bool,
) -> Option<usize> {
    if n == 0 {
        return None;
    }
    // Sin selección se empieza justo antes de la primera (o de la última).
    let from = from.unwrap_or(if back { 0 } else { n - 1 });
    (1..=n)
        .map(|k| (from + if back { n - k } else { k }) % n)
        .find(|&i| hit(i))
}

/// Cómo dejaste la vista: se guarda en graph.json, al lado de config.toml.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Prefs {
    refs_w: f32,
    graph_w: f32,
    show_remotes: bool,
    show_tags: bool,
    /// Las secciones abiertas del panel izquierdo.
    pub(super) sections: [bool; 5],
    /// Si la sección «Agentes» está abierta.
    pub(super) agents_open: bool,
    /// Anchos de los paneles de refs y de detalle.
    pub(super) left_w: f32,
    pub(super) right_w: f32,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            refs_w: REFS_W,
            graph_w: GRAPH_W,
            show_remotes: true,
            show_tags: true,
            sections: [true, true, false, false, false],
            agents_open: true,
            left_w: 210.0,
            right_w: 380.0,
        }
    }
}

fn prefs_path() -> Option<PathBuf> {
    crate::config::data_file("graph.json")
}

fn load_prefs() -> Prefs {
    let text = prefs_path().and_then(|p| std::fs::read_to_string(p).ok());
    text.and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Si no se puede escribir, la próxima vez la vista arranca como estaba antes.
fn save_prefs(prefs: &Prefs) {
    if let (Some(path), Ok(text)) = (prefs_path(), serde_json::to_string_pretty(prefs)) {
        let _ = crate::config::write_atomic(&path, text);
    }
}

/// Fecha relativa a `now`; ambos en segundos desde 1970.
fn ago(now: i64, time: i64) -> String {
    const MIN: i64 = 60;
    const HOUR: i64 = 60 * MIN;
    const DAY: i64 = 24 * HOUR;
    match now.saturating_sub(time) {
        ..MIN => t("ahora").into(), // incluye relojes adelantados
        s @ ..HOUR => tf("hace {n} min", &[("n", &(s / MIN).to_string())]),
        s @ ..DAY => tf("hace {n} h", &[("n", &(s / HOUR).to_string())]),
        s if s < 30 * DAY => tf("hace {n} d", &[("n", &(s / DAY).to_string())]),
        s if s < 365 * DAY => match s / (30 * DAY) {
            1 => t("hace 1 mes").into(),
            n => tf("hace {n} meses", &[("n", &n.to_string())]),
        },
        s => tf("hace {n} a", &[("n", &(s / (365 * DAY)).to_string())]),
    }
}

/// Fecha absoluta en UTC (la biblioteca estándar no sabe la zona horaria).
pub(super) fn date_utc(time: i64) -> String {
    let (days, secs) = (time.div_euclid(86_400), time.rem_euclid(86_400));
    // Días → año, mes y día ("civil_from_days", de Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        secs / 3600,
        secs / 60 % 60
    )
}

fn lane_color(lane: usize) -> Color32 {
    theme().ansi[LANE_COLORS[lane % LANE_COLORS.len()]]
}

/// Hasta dos iniciales del autor (primera y última palabra), en mayúscula.
fn initials(author: &str) -> String {
    let mut words = author
        .split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()));
    let first = words.next();
    let letters: String = first
        .into_iter()
        .chain(words.next_back())
        .flat_map(|c| c.to_uppercase().next())
        .collect();
    if letters.is_empty() {
        "?".into()
    } else {
        letters
    }
}

/// ¿Hay más de un autor entre los commits cargados? Con uno solo, sus iniciales repetidas en
/// cada nodo no dicen nada.
fn several_authors(commits: &[Commit]) -> bool {
    commits
        .windows(2)
        .any(|pair| pair[0].author != pair[1].author)
}

/// Dónde empieza y termina cada columna de la lista. Nunca se pisan: si falta ancho cede
/// primero la columna de refs, después el grafo y, en lo más angosto, se va la fecha.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Columns {
    refs: Rangef,
    graph: Rangef,
    message: Rangef,
    date: Option<Rangef>,
    /// Hay más carriles de los que caben: los del borde se desvanecen.
    overflow: bool,
}

impl Columns {
    /// `need` es el ancho que pide el grafo para verse entero; `refs_w` y `graph_w`, los
    /// anchos que eligió la persona.
    fn new(x: Rangef, refs_w: f32, graph_w: f32, need: f32) -> Self {
        let width = x.span().max(0.0);
        let date_w = if width >= 2.0 * MESSAGE_MIN + DATE_W + REFS_MIN + GRAPH_MIN {
            DATE_W
        } else {
            0.0
        };
        let room = (width - date_w - MESSAGE_MIN - GAP).max(0.0);
        let (mut refs_w, mut graph_w) = (refs_w, need.min(graph_w).max(GRAPH_MIN));
        let over = |refs: f32, graph: f32| refs + graph > room;
        if over(refs_w, graph_w) {
            refs_w = (room - graph_w).max(REFS_MIN.min(refs_w));
        }
        if over(refs_w, graph_w) {
            graph_w = (room - refs_w).max(GRAPH_MIN);
        }
        if over(refs_w, graph_w) {
            refs_w = (room - graph_w).max(0.0);
        }
        if over(refs_w, graph_w) {
            graph_w = room;
        }
        let refs = Rangef::new(x.min, x.min + refs_w);
        let graph = Rangef::new(refs.max, refs.max + graph_w);
        let date = (date_w > 0.0).then(|| Rangef::new(x.max - date_w, x.max - 10.0));
        let end = x.max - date_w - 8.0;
        let start = (graph.max + GAP).min(end.max(graph.max));
        Self {
            refs,
            graph,
            message: Rangef::new(start, end.max(start)),
            date,
            overflow: need > graph_w + 0.5,
        }
    }

    /// Centro del carril `lane`.
    fn lane_x(&self, lane: usize) -> f32 {
        self.graph.min + PAD + (lane as f32 + 0.5) * LANE
    }

    /// Opacidad de lo que se dibuja en `x`: si el grafo no cabe, se desvanece hacia el borde
    /// en vez de cortarse de golpe.
    fn fade(&self, x: f32) -> f32 {
        if self.overflow {
            ((self.graph.max - PAD - x) / (1.5 * LANE)).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

/// Ancho que necesita un grafo de `lanes` carriles para verse entero.
fn graph_need(lanes: usize) -> f32 {
    lanes.max(1) as f32 * LANE + 2.0 * PAD
}

/// Un codo: sale de `(from_x, y)` en horizontal, dobla con un cuarto de círculo y sigue en
/// vertical por `to_x` hasta `end_y` (arriba o abajo).
fn bend(from_x: f32, to_x: f32, y: f32, end_y: f32) -> Vec<Pos2> {
    const STEPS: usize = 10;
    let (s, v) = ((to_x - from_x).signum(), (end_y - y).signum());
    let r = BEND.min((to_x - from_x).abs()).min((end_y - y).abs());
    let center = pos2(to_x - s * r, y + v * r);
    let mut points = Vec::with_capacity(STEPS + 3);
    points.push(pos2(from_x, y));
    for k in 0..=STEPS {
        let t = k as f32 / STEPS as f32 * std::f32::consts::FRAC_PI_2;
        points.push(center + vec2(s * r * t.sin(), -v * r * t.cos()));
    }
    points.push(pos2(to_x, end_y));
    points
}

/// Una línea vertical punteada. Los trazos siguen la `y` de la pantalla, no la del tramo: así
/// empalman entre filas, que se dibujan cada una por su lado.
fn dashed_vline(painter: &Painter, x: f32, y: Rangef, stroke: Stroke) {
    const DASH: f32 = 3.0;
    const PERIOD: f32 = 6.0;
    let mut top = y.min - y.min.rem_euclid(PERIOD);
    while top < y.max {
        let (a, b) = (top.max(y.min), (top + DASH).min(y.max));
        if b > a {
            painter.line_segment([pos2(x, a), pos2(x, b)], stroke);
        }
        top += PERIOD;
    }
}

/// Un círculo punteado (el nodo del WIP, que todavía no es un commit).
fn dashed_circle(painter: &Painter, center: Pos2, radius: f32, stroke: Stroke) {
    const DASHES: usize = 10;
    for k in 0..DASHES {
        let arc = |t: f32| {
            let angle = (k as f32 + t) / DASHES as f32 * std::f32::consts::TAU;
            center + radius * vec2(angle.cos(), angle.sin())
        };
        let points = (0..=4).map(|step| arc(step as f32 / 4.0 * 0.55)).collect();
        painter.add(PathShape::line(points, stroke));
    }
}

/// Las líneas de una fila, cada tramo dentro de su fila: los codos van primero, para que las
/// verticales que cruzan (ramas que siguen) queden encima de los tramos horizontales.
fn draw_lines(painter: &Painter, cols: &Columns, row: &Row, y: Rangef) {
    let center = y.center();
    let node_x = cols.lane_x(row.lane);
    // Medio punto de más en las puntas: los tramos de filas vecinas se tocan sin costura.
    let (top, bottom) = (y.min - 0.5, y.max + 0.5);
    let stroke = |lane: usize| {
        let x = cols.lane_x(lane);
        Stroke::new(LINE, lane_color(lane).gamma_multiply(cols.fade(x)))
    };
    for (lanes, end) in [(&row.bends_in, top), (&row.bends_out, bottom)] {
        for &lane in lanes {
            let points = bend(node_x, cols.lane_x(lane), center, end);
            painter.add(PathShape::line(points, stroke(lane)));
        }
    }
    for &lane in &row.through {
        let x = cols.lane_x(lane);
        painter.line_segment([pos2(x, top), pos2(x, bottom)], stroke(lane));
    }
    let own = stroke(row.lane);
    if row.up {
        painter.line_segment([pos2(node_x, top), pos2(node_x, center)], own);
    }
    if row.down {
        painter.line_segment([pos2(node_x, center), pos2(node_x, bottom)], own);
    }
}

/// El nodo de un commit: un círculo del color de su carril, con las iniciales del autor si se
/// pasan; o un punto si es un merge. El elegido lleva un halo.
fn node(
    painter: &Painter,
    center: Pos2,
    commit: &Commit,
    color: Color32,
    selected: bool,
    with_initials: bool,
) {
    let merge = commit.parents.len() > 1;
    let radius = if merge { MERGE_NODE } else { NODE };
    if selected {
        painter.circle_stroke(
            center,
            radius + 3.5,
            Stroke::new(2.0, color.gamma_multiply(0.45)),
        );
    }
    painter.circle_filled(center, radius, color);
    if with_initials && !merge {
        painter.text(
            center,
            Align2::CENTER_CENTER,
            initials(&commit.author),
            medium(8.5),
            readable(theme().bg, color),
        );
    }
}

/// Relleno, borde, texto e ícono de un chip, a partir del color de su carril.
fn chip_style(kind: RefKind, color: Color32) -> (Color32, Color32, Color32, Icon) {
    let t = theme();
    let tint = |amount: f32| mix(t.bg, color, amount);
    match kind {
        RefKind::Head => (color, color, readable(t.bg, color), Icon::Check),
        RefKind::Detached => (color, color, readable(t.bg, color), Icon::GitCommit),
        RefKind::Local => (
            tint(0.22),
            color.gamma_multiply(0.85),
            t.fg,
            Icon::GitBranch,
        ),
        RefKind::Remote => (
            tint(0.1),
            color.gamma_multiply(0.5),
            t.secondary(),
            Icon::Cloud,
        ),
        RefKind::Tag => (tint(0.16), color.gamma_multiply(0.7), t.fg, Icon::Tag),
        RefKind::Stash => (
            tint(0.1),
            color.gamma_multiply(0.5),
            t.secondary(),
            Icon::Archive,
        ),
    }
}

/// Lo que ocupa un chip además de su texto: márgenes, el ícono y la nube de la remota.
fn chip_extra(label: &RefLabel) -> f32 {
    6.0 + 16.0 + if label.remote.is_some() { 15.0 } else { 0.0 } + 7.0
}

fn chip_font() -> FontId {
    medium(11.5)
}

/// El ancho de un chip con el texto entero.
fn chip_width(painter: &Painter, label: &RefLabel) -> f32 {
    let galley = painter.layout_no_wrap(label.name.clone(), chip_font(), Color32::WHITE);
    galley.size().x + chip_extra(label)
}

/// Dibuja un chip con el borde izquierdo en `x`, centrado en `y` y de hasta `max_w` de ancho
/// (el texto se corta con "…"). Devuelve su rectángulo.
fn paint_chip(
    painter: &Painter,
    label: &RefLabel,
    x: f32,
    y: f32,
    max_w: f32,
    color: Color32,
) -> Rect {
    let (fill, border, text, icon) = chip_style(label.kind, color);
    let extra = chip_extra(label);
    let mut job = LayoutJob::simple_singleline(label.name.clone(), chip_font(), text);
    job.wrap = TextWrapping::truncate_at_width((max_w - extra).max(0.0));
    let galley = painter.layout_job(job);
    let rect = Rect::from_min_size(
        pos2(x, y - CHIP_H / 2.0),
        vec2(galley.size().x + extra, CHIP_H),
    );
    // Los tags, en píldora: se distinguen de las ramas sin leer el ícono.
    let radius = if label.kind == RefKind::Tag {
        CHIP_H / 2.0
    } else {
        5.0
    };
    painter.rect(
        rect,
        radius,
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    paint_icon(painter, icon, pos2(x + 12.0, y), text, 12.0);
    let text_x = x + 6.0 + 16.0;
    painter.galley(pos2(text_x, y - galley.size().y / 2.0), galley, text);
    if label.remote.is_some() {
        let cloud = pos2(rect.max.x - 7.0 - 6.0, y);
        paint_icon(painter, Icon::Cloud, cloud, text.gamma_multiply(0.7), 12.0);
    }
    rect
}

/// Lo que pasó en la lista durante el frame.
#[derive(Default)]
pub(super) struct ListClicks {
    /// Se pulsó «Cargar más».
    pub(super) more: bool,
    /// Se pulsó la fila del WIP.
    pub(super) wip: bool,
}

impl GraphView {
    pub(super) fn new(graph: Graph) -> Self {
        Self {
            all: graph.commits.clone(),
            branches: git_graph::merged_branches(&graph.commits),
            folded: HashSet::new(),
            hidden: HashMap::new(),
            graph,
            selected: None,
            compare: None,
            github: None,
            filter: String::new(),
            show_remotes: true,
            show_tags: true,
            scroll_to: None,
            wip: 0,
            wip_open: false,
            visible: 0..0,
            refs_w: REFS_W,
            graph_w: GRAPH_W,
        }
    }

    /// Cambia el grafo por uno recién leído. La selección sigue al mismo commit (por su id: los
    /// índices cambian si entraron commits nuevos) y se pierde si ese commit ya no está.
    pub(super) fn replace(&mut self, graph: Graph) {
        self.all = graph.commits.clone();
        self.branches = git_graph::merged_branches(&self.all);
        self.show(graph);
    }

    /// Pone a la vista `graph` (el de `all`) con lo que esté plegado. Si el commit elegido
    /// queda escondido, se elige la fila que lo esconde.
    fn show(&mut self, mut graph: Graph) {
        let id = self.selected.and_then(|i| self.graph.commits.get(i));
        let id = id.map(|c| c.id.clone());
        let folded: Vec<&Branch> = (self.branches.iter())
            .filter(|b| self.folded.contains(&self.all[b.commits[0]].id))
            .collect();
        self.hidden = (folded.iter())
            .map(|b| {
                let commits: Vec<Commit> = b.commits.iter().map(|&i| self.all[i].clone()).collect();
                (commits[0].id.clone(), commits)
            })
            .collect();
        if !folded.is_empty() {
            graph = git_graph::build(git_graph::fold(&self.all, &folded));
        }
        self.selected = id.and_then(|id| {
            let row = self.row_of(&id).unwrap_or(&id);
            graph.commits.iter().position(|c| c.id == row)
        });
        self.graph = graph;
    }

    /// El hash de la fila plegada que esconde el commit `id`.
    fn row_of(&self, id: &str) -> Option<&str> {
        (self.hidden.iter())
            .find(|(_, commits)| commits.iter().any(|c| c.id == id))
            .map(|(row, _)| row.as_str())
    }

    /// Pliega la rama de punta `tip`, o la despliega si ya lo estaba.
    fn toggle_fold(&mut self, tip: &str) {
        if !self.folded.remove(tip) {
            self.folded.insert(tip.to_string());
        }
        self.show(git_graph::build(self.all.clone()));
    }

    /// Despliega la rama que esconde el commit `id`, si alguna.
    pub(super) fn reveal(&mut self, id: &str) {
        // La punta comparte hash con su fila: ya se puede elegir sin desplegar.
        if let Some(row) = self.row_of(id).filter(|&row| row != id) {
            let row = row.to_string();
            self.toggle_fold(&row);
        }
    }

    /// Las ramas que se pueden plegar desde la fila `i` (el merge que las trajo o cualquiera
    /// de sus commits): el hash de su punta y su nombre.
    fn foldable(&self, i: usize) -> Vec<(String, Option<String>)> {
        let commit = &self.graph.commits[i];
        (self.branches.iter())
            .filter_map(|b| {
                let tip = &self.all[b.commits[0]].id;
                let here = commit.parents.iter().skip(1).any(|p| p == tip)
                    || b.commits.iter().any(|&k| self.all[k].id == commit.id);
                (here && !self.folded.contains(tip)).then(|| (tip.clone(), b.name.clone()))
            })
            .collect()
    }

    /// ¿La fila coincide con la búsqueda? Una plegada, también por lo que esconde.
    fn found(&self, commit: &Commit, needle: &str) -> bool {
        let hidden = self.hidden.get(&commit.id);
        matches(commit, needle) || hidden.is_some_and(|h| h.iter().any(|c| matches(c, needle)))
    }

    /// Filas de la lista antes del primer commit: la del WIP, si hay cambios.
    fn offset(&self) -> usize {
        usize::from(self.wip > 0)
    }

    /// La barra de arriba; `busy` = se está recargando. Devuelve true si se pidió refrescar.
    fn toolbar(&mut self, ui: &mut egui::Ui, busy: bool) -> bool {
        ui.horizontal(|ui| {
            // La búsqueda cede ancho antes que los botones: en una ventana angosta no se pisan.
            let width = (ui.available_width() - 300.0).clamp(140.0, 320.0);
            let search = search_field(
                ui,
                &mut self.filter,
                t("Buscar por asunto, autor, hash o ref…"),
                width,
            );
            // Enter salta a la siguiente coincidencia; con Shift, a la anterior.
            let (enter, back) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.modifiers.shift));
            if search.lost_focus() && enter {
                search.request_focus();
                self.jump(back);
            }
            ui.add_space(8.0);
            toggle(ui, t("Remotas"), &mut self.show_remotes);
            toggle(ui, t("Tags"), &mut self.show_tags);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let refresh =
                    icon_text_button(ui, Icon::Refresh, t("Refrescar"), !busy).clicked() && !busy;
                if busy {
                    ui.spinner();
                }
                refresh
            })
            .inner
        })
        .inner
    }

    /// La fila de encabezado de columnas, con los bordes arrastrables de las columnas de refs
    /// y del grafo (doble clic en el del grafo: el ancho justo para todos los carriles).
    fn header(&mut self, ui: &mut egui::Ui, cols: &Columns) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::hover());
        let th = theme();
        let font = medium(10.5);
        let column = |x: Rangef| Rect::from_x_y_ranges(x, rect.y_range());
        let refs = Rangef::new(cols.refs.min + 8.0, cols.refs.max - 6.0);
        label(
            ui.painter(),
            column(refs),
            t("RAMA / TAG"),
            font.clone(),
            th.muted(),
        );
        let graph = Rangef::new(cols.graph.min + PAD, cols.graph.max);
        label(
            ui.painter(),
            column(graph),
            t("GRAFO"),
            font.clone(),
            th.muted(),
        );
        label(
            ui.painter(),
            column(cols.message),
            t("MENSAJE"),
            font.clone(),
            th.muted(),
        );
        if let Some(date) = cols.date {
            ui.painter().text(
                pos2(date.max, rect.center().y),
                Align2::RIGHT_CENTER,
                t("FECHA"),
                font,
                th.muted(),
            );
        }
        ui.painter().hline(
            rect.x_range(),
            rect.max.y - 0.5,
            Stroke::new(1.0, th.line()),
        );

        let need = graph_need(self.graph.lanes);
        for (k, x) in [cols.refs.max, cols.graph.max].into_iter().enumerate() {
            let handle = Rect::from_center_size(pos2(x, rect.center().y), vec2(9.0, HEADER));
            let id = ui.make_persistent_id(("grafo-borde", k));
            let drag = ui.interact(handle, id, Sense::click_and_drag());
            let active = drag.hovered() || drag.dragged();
            if active {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            let delta = drag.drag_delta().x;
            if k == 0 && drag.dragged() {
                self.refs_w = (cols.refs.span() + delta).clamp(REFS_MIN, REFS_MAX);
            } else if k == 1 && drag.double_clicked() {
                self.graph_w = need.clamp(GRAPH_MIN, GRAPH_MAX);
            } else if k == 1 && drag.dragged() {
                self.graph_w = (cols.graph.span() + delta).clamp(GRAPH_MIN, GRAPH_MAX);
            }
            let (color, inset) = if active {
                (th.accent(), 3.0)
            } else {
                (th.line(), 6.0)
            };
            let y = Rangef::new(rect.min.y + inset, rect.max.y - inset);
            ui.painter().vline(x, y, Stroke::new(1.0, color));
        }
    }

    /// Elige la fila `i` y, si no está a la vista, desplaza la lista hasta ella.
    fn go_to(&mut self, i: usize) {
        self.selected = Some(i);
        self.compare = None;
        // El margen: las filas de las puntas pueden verse a medias.
        if i <= self.visible.start || i + 2 >= self.visible.end {
            self.scroll_to = Some(i);
        }
    }

    /// Salta a la siguiente coincidencia de la búsqueda (o a la anterior), dando la vuelta.
    fn jump(&mut self, back: bool) {
        let needle = self.filter.trim().to_lowercase();
        let commits = &self.graph.commits;
        let found = next_match(commits.len(), self.selected, back, |i| {
            !needle.is_empty() && self.found(&commits[i], &needle)
        });
        if let Some(i) = found {
            self.go_to(i);
        }
    }

    /// Flechas arriba y abajo: el commit anterior o el siguiente.
    fn arrows(&mut self, ctx: &egui::Context) {
        let (up, down) = ctx.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            (
                i.consume_key(none, egui::Key::ArrowUp),
                i.consume_key(none, egui::Key::ArrowDown),
            )
        });
        let Some(last) = self.graph.commits.len().checked_sub(1) else {
            return;
        };
        match self.selected {
            _ if !(up || down) => {}
            None => self.go_to(0),
            Some(i) if up => self.go_to(i.saturating_sub(1)),
            Some(i) => self.go_to((i + 1).min(last)),
        }
    }

    /// La lista de commits, con la fila del WIP arriba si hay cambios y, con `more`, «Cargar
    /// más» al final.
    fn list(&mut self, ui: &mut egui::Ui, more: bool, actions: &mut Actions) -> ListClicks {
        let mut clicks = ListClicks::default();
        if self.graph.commits.is_empty() {
            ui.weak(t("No hay commits que mostrar."));
            return clicks;
        }
        // Filtrar atenúa las filas que no coinciden en vez de ocultarlas: el grafo sigue
        // entero y no hay que recalcular carriles.
        let needle = self.filter.trim().to_lowercase();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        ui.scope(|ui| {
            // Un ScrollArea vertical no recorta a los lados: sin esto, un grafo ancho se
            // dibujaría encima de los paneles.
            let area = ui.available_rect_before_wrap();
            ui.set_clip_rect(area.intersect(ui.clip_rect()));
            // Sin espacio entre filas, para que las líneas no se corten.
            ui.spacing_mut().item_spacing.y = 0.0;
            let need = graph_need(self.graph.lanes);
            let cols = Columns::new(area.x_range(), self.refs_w, self.graph_w, need);
            self.header(ui, &cols);
            let with_initials = several_authors(&self.all);
            let offset = self.offset();
            let mut scroll = egui::ScrollArea::vertical().auto_shrink(false);
            if let Some(i) = self.scroll_to.take() {
                // La fila queda a media altura (o arriba del todo, si es de las primeras).
                let y = (i + offset) as f32 * ROW - (ui.available_height() - ROW) / 2.0;
                scroll = scroll.vertical_scroll_offset(y.max(0.0));
            }
            let count = self.graph.commits.len();
            let total = offset + count + usize::from(more);
            // Se aplica después de dibujar: cambia cuántas filas hay.
            let mut toggled = None;
            scroll.show_rows(ui, ROW, total, |ui, visible| {
                self.visible = visible.start.saturating_sub(offset)..visible.end - offset;
                for index in visible {
                    match index.checked_sub(offset) {
                        None => clicks.wip = self.wip_row(ui, &cols),
                        Some(i) if i == count => {
                            let size = vec2(ui.available_width(), ROW);
                            let layout = egui::Layout::top_down(egui::Align::Center);
                            ui.allocate_ui_with_layout(size, layout, |ui| {
                                clicks.more =
                                    icon_text_button(ui, Icon::Plus, t("Cargar más"), true)
                                        .clicked();
                            });
                        }
                        Some(i) => {
                            let tip = self.row(ui, i, &cols, &needle, now, with_initials, actions);
                            toggled = tip.or(toggled.take());
                        }
                    }
                }
            });
            if let Some(tip) = toggled {
                self.toggle_fold(&tip);
                ui.ctx().request_repaint();
            }
        });
        clicks
    }

    /// La fila del WIP: un nodo punteado en el carril de HEAD (el 0), unido a HEAD por una
    /// línea punteada. Devuelve true si se pulsó.
    fn wip_row(&mut self, ui: &mut egui::Ui, cols: &Columns) -> bool {
        let (rect, response) = selectable_row(ui, ROW, self.wip_open);
        let y = rect.center().y;
        let x = cols.lane_x(0);
        let graph = Rect::from_x_y_ranges(cols.graph, rect.y_range());
        let painter = ui.painter().with_clip_rect(graph.intersect(ui.clip_rect()));
        let color = lane_color(0).gamma_multiply(cols.fade(x));
        if self.graph.head.is_some() {
            let stroke = Stroke::new(LINE, color);
            dashed_vline(&painter, x, Rangef::new(y + NODE, rect.max.y + 0.5), stroke);
        }
        let fill = mix(theme().bg, lane_color(0), 0.12);
        painter.circle_filled(pos2(x, y), NODE - 1.0, fill);
        dashed_circle(&painter, pos2(x, y), NODE - 1.0, Stroke::new(1.5, color));
        let n = self.wip;
        let text = if n == 1 {
            tf("// WIP · {n} archivo", &[("n", &n.to_string())])
        } else {
            tf("// WIP · {n} archivos", &[("n", &n.to_string())])
        };
        let message = Rect::from_x_y_ranges(cols.message, rect.y_range());
        label(
            ui.painter(),
            message,
            text,
            FontId::monospace(12.5),
            theme().secondary(),
        );
        response
            .on_hover_text(t(
                "Cambios sin commitear: clic para prepararlos y commitear",
            ))
            .clicked()
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        cols: &Columns,
        needle: &str,
        now: i64,
        with_initials: bool,
        actions: &mut Actions,
    ) -> Option<String> {
        // El commit desde el que se compara también se ve elegido.
        let base =
            (self.compare.as_ref()).is_some_and(|(from, _)| *from == self.graph.commits[i].id);
        let selected = self.selected == Some(i) || base;
        // El id es del commit y no de la posición: el primer clic abre el panel del detalle, y con
        // un id automático la fila sería otra al llegar el segundo clic de un doble clic.
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW));
        let id = ui.make_persistent_id(("fila", &self.graph.commits[i].id));
        let response = ui.interact(rect, id, Sense::click());
        let lit = motion::hover(ui.ctx(), response.id, response.hovered());
        row_background(ui, rect, selected, lit);
        // La punta de la rama que se pidió plegar o desplegar.
        let mut toggled = None;
        if response.clicked() {
            // Ctrl+clic (Cmd en Mac) en otro commit: compara el elegido con este.
            let command = ui.input(|i| i.modifiers.command);
            self.compare = compare_on_click(
                command,
                self.compare.take(),
                self.selected
                    .and_then(|s| self.graph.commits.get(s))
                    .map(|c| c.id.clone()),
                &self.graph.commits[i].id,
            );
            self.selected = Some(i);
            let id = &self.graph.commits[i].id;
            toggled = self.hidden.contains_key(id).then(|| id.clone());
        }
        if response.double_clicked() && !ui.input(|i| i.modifiers.command) {
            let commit = &self.graph.commits[i];
            match row_checkout(&commit.refs) {
                RowCheckout::Branch(branch) => actions.checkout(ui.ctx(), &branch),
                RowCheckout::Pick(branches) => actions.pick_checkout(branches),
                RowCheckout::Commit => actions.ask_checkout(&commit.id),
                RowCheckout::Nothing => {}
            }
        }
        response.context_menu(|ui| {
            for (tip, name) in self.foldable(i) {
                let text = match name {
                    Some(name) => tf("Plegar {name}", &[("name", &name)]),
                    None => t("Plegar la rama fusionada").into(),
                };
                if graph_actions::item(ui, Icon::ChevronRight, &text, true) {
                    toggled = Some(tip);
                }
            }
            actions.commit_menu(ui, &self.graph.commits[i].id);
        });
        let (commit, row) = (&self.graph.commits[i], &self.graph.rows[i]);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, selected, &commit.subject)
        });

        let opacity = if needle.is_empty() || self.found(commit, needle) {
            1.0
        } else {
            0.3
        };
        let clip = ui.clip_rect();
        let y = rect.center().y;
        let column = |x: Rangef| Rect::from_x_y_ranges(x, rect.y_range());
        let mut painter = ui.painter().clone();
        painter.multiply_opacity(opacity);
        // Las líneas van sin atenuar: el grafo se sigue leyendo entero al filtrar.
        let lines = ui
            .painter()
            .with_clip_rect(column(cols.graph).intersect(clip));
        let mut graph = lines.clone();
        graph.multiply_opacity(opacity);

        let node_x = cols.lane_x(row.lane);
        let fade = cols.fade(node_x);
        let color = lane_color(row.lane).gamma_multiply(fade);

        // La banda: del nodo al final del grafo, más marcada en la fila elegida o bajo el puntero.
        let strength = if selected {
            0.24
        } else if response.hovered() {
            0.14
        } else {
            0.07
        };
        let band = Rect::from_min_max(
            pos2(node_x.min(cols.graph.max), rect.min.y + 3.0),
            pos2(cols.graph.max, rect.max.y - 3.0),
        );
        if band.width() > 0.0 {
            graph.rect_filled(band, 0.0, color.gamma_multiply(strength));
            let mark = Rect::from_min_max(pos2(band.max.x - 2.5, band.min.y), band.max);
            let mark_alpha = if selected { 1.0 } else { 0.5 };
            graph.rect_filled(mark, 0.0, color.gamma_multiply(mark_alpha));
        }

        // Los chips, alineados a la izquierda de su columna; los que no caben van en "+N".
        let labels = ref_labels(&commit.refs, self.show_remotes, self.show_tags);
        let refs = Rangef::new(cols.refs.min + 8.0, cols.refs.max - 6.0);
        let chips = painter.with_clip_rect(column(cols.refs).intersect(clip));
        let mut x = refs.min;
        let mut shown = 0;
        for (k, label) in labels.iter().enumerate() {
            let badge = if k + 1 < labels.len() {
                BADGE_W + 4.0
            } else {
                0.0
            };
            let mut room = refs.max - x - badge;
            // Con la columna muy angosta, el primero se queda con todo el ancho (sin "+N"): un
            // chip recortado dice más que un contador solo. Su tooltip lista todas las refs.
            let squeezed = k == 0 && room < 48.0;
            if squeezed {
                room = refs.max - x;
            }
            // El primero va siempre (recortado si hace falta); los demás, solo si caben enteros.
            if room < 36.0 || (k > 0 && (room < 48.0 || chip_width(&chips, label) > room)) {
                break;
            }
            let chip = paint_chip(&chips, label, x, y, room, color);
            let response = ui.interact(
                chip.intersect(column(cols.refs)),
                ui.make_persistent_id(("chip", i, k)),
                Sense::click(),
            );
            if response.clicked() {
                self.selected = Some(i);
                self.compare = None;
            }
            if response.double_clicked() {
                match label.target() {
                    Some(Target::Local(branch) | Target::Remote(branch)) => {
                        actions.checkout(ui.ctx(), &branch);
                    }
                    Some(Target::Tag(_)) => actions.ask_checkout(&self.graph.commits[i].id),
                    _ => {}
                }
            }
            let hover = if squeezed {
                let all: Vec<String> = labels.iter().map(RefLabel::hover).collect();
                all.join("\n")
            } else {
                label.hover()
            };
            response
                .on_hover_text(hover)
                .context_menu(|ui| ref_menu(ui, label, actions));
            x = chip.max.x + 4.0;
            shown += 1;
        }
        let hidden = &labels[shown..];
        if !hidden.is_empty() && refs.max - x >= BADGE_W {
            let badge = Rect::from_min_size(pos2(x, y - CHIP_H / 2.0), vec2(BADGE_W, CHIP_H));
            let t = theme();
            let fill = mix(t.bg, t.fg, 0.08);
            chips.rect(
                badge,
                5.0,
                fill,
                Stroke::new(1.0, t.line()),
                StrokeKind::Inside,
            );
            chips.text(
                badge.center(),
                Align2::CENTER_CENTER,
                format!("+{}", hidden.len()),
                medium(11.0),
                t.secondary(),
            );
            let response = ui.interact(
                badge,
                ui.make_persistent_id(("chips-mas", i)),
                Sense::click(),
            );
            let names: Vec<String> = hidden.iter().map(RefLabel::hover).collect();
            let response = response.on_hover_text(names.join("\n"));
            egui::Popup::menu(&response).show(|ui| {
                for label in hidden {
                    popmenu::entry(Icon::GitBranch, &label.name)
                        .submenu(ui, |ui| ref_menu(ui, label, actions));
                }
            });
            x = badge.max.x + 4.0;
        }
        // La línea que une los chips con su nodo, por debajo de los carriles que cruza.
        if shown > 0 {
            let stroke = Stroke::new(1.5, color.gamma_multiply(0.75));
            let from = (x - 4.0).max(cols.refs.min);
            let to = node_x.min(cols.graph.max);
            let link = painter.with_clip_rect(
                Rect::from_x_y_ranges(Rangef::new(from, to), rect.y_range()).intersect(clip),
            );
            link.line_segment([pos2(from, y), pos2(to, y)], stroke);
        }

        draw_lines(&lines, cols, row, rect.y_range());
        // La línea punteada del WIP baja por el carril 0 hasta HEAD, que es la punta del tronco.
        if self.wip > 0
            && let Some(head) = self.graph.head.filter(|&head| i <= head)
        {
            let x = cols.lane_x(0);
            let end = if i == head {
                y - NODE
            } else {
                rect.max.y + 0.5
            };
            let stroke = Stroke::new(LINE, lane_color(0).gamma_multiply(cols.fade(x)));
            dashed_vline(&lines, x, Rangef::new(rect.min.y - 0.5, end), stroke);
        }
        let center = pos2(node_x, y);
        node(&graph, center, commit, color, selected, with_initials);

        // El mensaje (el de un merge, más apagado: dice poco) y la fecha.
        let th = theme();
        let subject = if commit.parents.len() > 1 {
            th.secondary()
        } else {
            th.fg
        };
        let font = FontId::proportional(13.0);
        let message = column(cols.message);
        // Un squash merge termina en «(#N)»: en un repo de GitHub, eso va como insignia que abre
        // el PR. En otro remoto, el texto queda tal cual.
        let pr = self.github.as_ref().and_then(|github| {
            let (text, n) = pr_suffix(&commit.subject)?;
            Some((text, n, format!("{github}/pull/{n}")))
        });
        let text = pr
            .as_ref()
            .map_or(commit.subject.as_str(), |(text, ..)| text);
        let mut text_rect = message;
        if let Some((_, n, url)) = &pr {
            let badge_font = FontId::proportional(11.5);
            let badge_text = format!("#{n}");
            let badge_w = painter
                .layout_no_wrap(badge_text.clone(), badge_font.clone(), th.accent())
                .size()
                .x
                + 10.0;
            let text_w = (painter.layout_no_wrap(text.to_string(), font.clone(), subject))
                .size()
                .x;
            // Pegada al texto; si el texto no cabe, al borde de la columna y el texto se corta.
            let x = (message.min.x + text_w + 6.0).min(message.max.x - badge_w);
            if x > message.min.x + 24.0 {
                let badge = Rect::from_min_size(pos2(x, y - 9.0), vec2(badge_w, 18.0));
                text_rect.max.x = x - 6.0;
                let id = ui.make_persistent_id(("pr", i));
                let response = ui.interact(badge.intersect(clip), id, Sense::click());
                let fill = if response.hovered() {
                    th.accent().gamma_multiply(0.30)
                } else {
                    th.accent().gamma_multiply(0.16)
                };
                painter.rect_filled(badge, 9.0, fill);
                painter.text(
                    badge.center(),
                    Align2::CENTER_CENTER,
                    badge_text,
                    badge_font,
                    th.accent(),
                );
                if response.clicked() {
                    crate::links::open(crate::links::Link::Url(url.clone()));
                }
                let _ = response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tf(
                        "Abrir el PR #{n}\n{url}",
                        &[("n", &n.to_string()), ("url", url.as_str())],
                    ));
            }
        }
        label(&painter, text_rect, text, font, subject);
        if let Some(date) = cols.date {
            painter.with_clip_rect(column(date).intersect(clip)).text(
                pos2(date.max, y),
                Align2::RIGHT_CENTER,
                ago(now, commit.time),
                FontId::proportional(12.0),
                th.muted(),
            );
        }

        // Sobre el nodo: autor, hash corto y fecha.
        let over_node = ui.input(|i| i.pointer.hover_pos()).is_some_and(|pos| {
            Rect::from_center_size(center, vec2(NODE * 2.0, NODE * 2.0)).contains(pos)
        });
        if response.hovered() && over_node {
            let text = format!(
                "{}\n{} · {}",
                commit.author,
                &commit.id[..commit.id.len().min(8)],
                date_utc(commit.time)
            );
            let _ = response.on_hover_text(text);
        }
        toggled
    }
}

/// El menú de un chip: el de su ref y, si la rama tiene remota en el mismo commit, el de
/// la remota en un submenú.
fn ref_menu(ui: &mut egui::Ui, label: &RefLabel, actions: &mut Actions) {
    match label.target() {
        Some(target) => actions.ref_menu(ui, &target),
        None => {
            popmenu::title(ui, &label.name);
        }
    }
    if let Some(remote) = &label.remote {
        popmenu::separator(ui);
        popmenu::entry(Icon::Cloud, remote).submenu(ui, |ui| {
            actions.ref_menu(ui, &Target::Remote(remote.clone()));
        });
    }
}

/// Cuántos commits se leen de entrada, y cuántos más con «Cargar más».
const LIMIT: usize = 2000;
/// Cada cuánto se mira si el repo cambió, mientras la pestaña está a la vista.
const FINGERPRINT_EVERY: Duration = Duration::from_secs(3);
/// Lo mismo con la ventana sin el foco: se puede estar mirando en otra pantalla.
const FINGERPRINT_UNFOCUSED: Duration = Duration::from_secs(15);

/// Lo que trae una carga: el grafo, las refs y el WIP, más la huella del repo al empezar.
struct Loaded {
    print: String,
    graph: Graph,
    /// La página del repo en GitHub, para las insignias de PR; `None` si no es de GitHub.
    github: Option<String>,
    refs: Refs,
    /// Estado, tracking y último asunto, para las acciones.
    state: graph_actions::State,
}

/// Todo lo que muestra la pestaña.
fn load_all(repo: &Path, branch: Option<&str>, limit: usize) -> Result<Loaded, String> {
    // La huella va primero: si el repo cambia durante la carga, la próxima lo nota.
    let print = git_graph::fingerprint(repo).unwrap_or_default();
    // El resto, a la vez.
    std::thread::scope(|s| {
        let refs = s.spawn(|| git_graph::refs(repo));
        let github = s.spawn(|| crate::git_ops::github_url(repo));
        let state = s.spawn(|| graph_actions::load(repo));
        let graph = git_graph::load_rev(repo, branch, limit);
        // Sin refs o sin estado el grafo igual sirve.
        let (refs, state) = (git_graph::joined(refs), git_graph::joined(state));
        let github = github.join().ok().flatten();
        graph.map(|graph| Loaded {
            print,
            graph,
            github,
            refs: refs.unwrap_or_default(),
            state,
        })
    })
}

/// Una pestaña "Grafo": el grafo de un repo, leído con git en un hilo aparte.
pub(super) struct GraphTab {
    repo: PathBuf,
    /// None hasta que termina la primera carga.
    view: Option<GraphView>,
    /// Una carga en camino.
    loading: Option<Receiver<Result<Loaded, String>>>,
    /// Las ramas fusionadas en camino: van aparte para no demorar el grafo.
    merging: Option<Receiver<Vec<crate::agents::Merged>>>,
    /// Hubo una carga mientras se calculaban: al terminar, se vuelven a calcular.
    merging_stale: bool,
    /// La última carga falló (se sigue mostrando el grafo anterior, si había).
    error: Option<String>,
    /// Era la pestaña activa en el frame anterior (para recargar cuando vuelve a serlo).
    shown: bool,
    /// Los paneles de refs (izquierda) y detalle (derecha).
    panels: Panels,
    /// Las acciones de git (barra, panel de commit, menús y diálogos).
    actions: Actions,
    /// Cuántos commits se leen (crece con «Cargar más»).
    limit: usize,
    /// Solo los commits de esta rama; `None` = todas.
    branch: Option<String>,
    /// Huella del repo en la última carga, y una huella nueva en camino.
    print: Option<String>,
    printing: Option<Receiver<Result<String, String>>>,
    /// Cuándo se pidió la última huella.
    printed: Instant,
    /// Lo último que se leyó o guardó de graph.json.
    prefs: Prefs,
    /// Las flechas mueven la selección (no si hay una ventana de Orion encima).
    pub(super) keys: bool,
}

impl GraphTab {
    /// Una pestaña vacía: carga el grafo la primera vez que queda activa.
    pub(super) fn new(repo: PathBuf) -> Self {
        let prefs = load_prefs();
        Self {
            panels: Panels::new(repo.clone(), &prefs),
            prefs,
            keys: true,
            actions: Actions::new(repo.clone()),
            repo,
            view: None,
            loading: None,
            merging: None,
            merging_stale: false,
            error: None,
            shown: false,
            limit: LIMIT,
            branch: None,
            print: None,
            printing: None,
            printed: Instant::now(),
        }
    }

    /// Vuelve a leer grafo, refs y WIP en un hilo (si ya hay una carga en camino, no hace nada).
    fn reload(&mut self, ctx: &egui::Context) {
        if self.loading.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (repo, ctx) = (self.repo.clone(), ctx.clone());
        let (branch, limit) = (self.branch.clone(), self.limit);
        std::thread::spawn(move || {
            let _ = tx.send(load_all(&repo, branch.as_deref(), limit));
            ctx.request_repaint(); // para que `poll` lo vea aunque nada más pase
        });
        self.loading = Some(rx);
    }

    /// Calcula en un hilo las ramas ya fusionadas. Va aparte de `reload` porque cuesta segundos
    /// con muchos worktrees y el grafo no lo necesita.
    fn merge(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let (repo, ctx) = (self.repo.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(crate::agents::merged_branches(&repo));
            ctx.request_repaint();
        });
        self.merging = Some(rx);
    }

    /// Como `reload`, pero descarta la carga en camino (leía otra rama u otro límite).
    fn restart(&mut self, ctx: &egui::Context) {
        self.loading = None;
        self.reload(ctx);
    }

    /// Hay una operación de git en curso (mientras, Orion ignora los clics que lanzan otra) o una
    /// recarga en camino (hasta que llega, la pantalla puede mostrar un WIP que ya no existe).
    #[cfg(test)]
    pub(super) fn busy(&self) -> bool {
        self.actions.busy() || self.loading.is_some()
    }

    /// Las ramas fusionadas todavía en camino. No es `busy`: la app no las espera, pero al
    /// llegar puede aparecer «Borrar fusionadas» sobre la lista de ramas y correr las filas.
    #[cfg(test)]
    pub(super) fn merging(&self) -> bool {
        self.merging.is_some()
    }

    /// Cada frame: recarga si la pestaña vuelve a estar a la vista, recoge lo que terminó y,
    /// mientras se ve, cada `FINGERPRINT_EVERY` mira si el repo cambió.
    pub(super) fn poll(&mut self, ctx: &egui::Context, shown: bool) {
        if shown && !self.shown {
            self.reload(ctx);
        }
        self.shown = shown;
        self.panels.poll();
        // Terminó una operación de git: se recarga ya, aunque hubiera una carga en camino.
        if self.actions.poll() {
            self.restart(ctx);
        }

        let result = self.loading.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(t("la carga se interrumpió").into())),
        });
        if let Some(result) = result {
            self.loading = None;
            match result {
                Ok(loaded) => {
                    self.error = None;
                    self.print = Some(loaded.print);
                    self.panels.set_wip(loaded.state.changed());
                    self.actions.set_state(loaded.state, &loaded.refs);
                    self.panels.refs = loaded.refs;
                    match &mut self.view {
                        Some(view) => {
                            view.replace(loaded.graph);
                            view.github = loaded.github;
                        }
                        None => {
                            let mut view = GraphView::new(loaded.graph);
                            view.github = loaded.github;
                            view.refs_w = self.prefs.refs_w.clamp(REFS_MIN, REFS_MAX);
                            view.graph_w = self.prefs.graph_w.clamp(GRAPH_MIN, GRAPH_MAX);
                            view.show_remotes = self.prefs.show_remotes;
                            view.show_tags = self.prefs.show_tags;
                            self.view = Some(view);
                        }
                    }
                }
                Err(e) => self.error = Some(e),
            }
            // Tras cada carga; si ya hay un cálculo en camino, se repite cuando termine.
            self.merging_stale = self.merging.is_some();
            if self.merging.is_none() {
                self.merge(ctx);
            }
        }
        match self.merging.as_ref().map(|rx| rx.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(Err(TryRecvError::Disconnected)) => self.merging = None,
            Some(Ok(merged)) => {
                self.merging = None;
                self.actions.set_merged(merged);
                if std::mem::take(&mut self.merging_stale) {
                    self.merge(ctx);
                }
            }
        }

        let print = self.printing.as_ref().map(|rx| rx.try_recv());
        match print {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(Err(TryRecvError::Disconnected)) => self.printing = None,
            Some(Ok(print)) => {
                self.printing = None;
                // Si falló, se reintenta en la próxima vuelta.
                if let Ok(print) = print
                    && self.print.as_ref() != Some(&print)
                {
                    self.reload(ctx);
                }
            }
        }
        // Con una huella o una carga en camino no se pide otra: su hilo despierta la ventana.
        // Al volver el foco, si ya pasó el intervalo corto, se mira enseguida.
        let every = if ctx.input(|i| i.focused) {
            FINGERPRINT_EVERY
        } else {
            FINGERPRINT_UNFOCUSED
        };
        if shown && self.printing.is_none() && self.loading.is_none() {
            if self.printed.elapsed() >= every {
                let (tx, rx) = mpsc::channel();
                let (repo, ctx) = (self.repo.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(git_graph::fingerprint(&repo));
                    ctx.request_repaint();
                });
                self.printing = Some(rx);
                self.printed = Instant::now();
            }
            ctx.request_repaint_after(every.saturating_sub(self.printed.elapsed()));
        }
    }

    /// La carpeta donde se pidió abrir una terminal (menú de un worktree), si alguna.
    pub(super) fn take_terminal(&mut self) -> Option<PathBuf> {
        self.actions.terminal.take()
    }

    /// El worktree cuya pestaña se pidió enfocar (doble clic en la rama de un agente), si alguno.
    pub(super) fn take_go_to(&mut self) -> Option<PathBuf> {
        self.actions.go_to.take()
    }

    /// La rama cuya tarjeta del orquestador se pidió ver, si alguna.
    pub(super) fn take_open_plan(&mut self) -> Option<String> {
        self.panels.open_plan.take()
    }

    /// El repo que muestra.
    pub(super) fn repo(&self) -> &Path {
        &self.repo
    }

    /// Las ramas de los planes en curso en este repo, con el logo de su ejecutor.
    pub(super) fn set_plan_branches(&mut self, plans: HashMap<String, crate::logo::Logo>) {
        self.panels.plan_branches = plans;
    }

    /// Los worktrees en uso (ver `Orion::worktrees_in_use`): sus ramas no se ofrecen para borrar.
    pub(super) fn set_in_use(&mut self, in_use: Vec<PathBuf>) {
        self.actions.in_use = in_use;
    }

    /// La segunda línea de su fila en la barra lateral.
    /// Cuántos commits leyó (None mientras carga o si falló): la cifra de su fila en el sidebar.
    pub(super) fn commits(&self) -> Option<usize> {
        self.view.as_ref().map(|view| view.all.len())
    }

    pub(super) fn detail(&self) -> String {
        match (&self.view, &self.error) {
            (_, Some(_)) => t("No se pudo leer").into(),
            (None, None) => t("Cargando…").into(),
            (Some(view), None) => tf("{n} commits", &[("n", &view.all.len().to_string())]),
        }
    }

    /// Dibuja la pestaña: un spinner hasta la primera carga, después la vista.
    pub(super) fn ui(&mut self, ui: &mut egui::Ui) {
        let busy = self.loading.is_some();
        if let Some(e) = &self.error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                tf("No pude leer el grafo: {e}", &[("e", e.as_str())]),
            );
        }
        let Some(view) = &mut self.view else {
            if busy {
                ui.centered_and_justified(|ui| ui.spinner());
            }
            return;
        };
        // Antes de la barra de búsqueda y de los campos de texto: si se está escribiendo,
        // las flechas son suyas.
        if self.keys && !self.actions.dialog_open() && !ui.ctx().egui_wants_keyboard_input() {
            view.arrows(ui.ctx());
        }
        let selected = view.selected.map(|i| view.graph.commits[i].id.clone());
        self.actions.bar(ui, selected.as_deref());
        self.actions.messages(ui);
        let refresh = view.toolbar(ui, busy);
        ui.separator();
        // Los paneles van antes que la lista: así la lista ocupa lo que sobra.
        let branch = self
            .panels
            .left(ui, view, self.branch.as_deref(), &mut self.actions);
        self.panels.right(ui, view, &mut self.actions);
        self.actions.conflict_band(ui);
        self.panels.header(ui, view);
        let clicks = view.list(ui, view.all.len() >= self.limit, &mut self.actions);
        if clicks.wip {
            self.panels.open_wip(view);
        }
        let more = clicks.more;
        self.actions.dialogs(ui.ctx());
        // Al soltar el mouse, no a cada píxel mientras se arrastra un borde.
        let now = Prefs {
            refs_w: view.refs_w,
            graph_w: view.graph_w,
            show_remotes: view.show_remotes,
            show_tags: view.show_tags,
            sections: self.panels.sections,
            agents_open: self.panels.agents_open,
            left_w: self.panels.left_w,
            right_w: self.panels.right_w,
        };
        if now != self.prefs && !ui.input(|i| i.pointer.any_down()) {
            save_prefs(&now);
            self.prefs = now;
        }

        let ctx = ui.ctx().clone();
        if let Some(branch) = branch {
            self.branch = branch;
            self.restart(&ctx);
        } else if more {
            self.limit += LIMIT;
            self.restart(&ctx);
        } else if refresh {
            self.reload(&ctx);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use eframe::egui::Shape;

    #[test]
    fn double_click_on_a_row_never_guesses() {
        let go = |refs: &[&str]| {
            let refs: Vec<String> = refs.iter().map(|r| r.to_string()).collect();
            row_checkout(&refs)
        };
        let pick = |b: &[&str]| RowCheckout::Pick(b.iter().map(|b| b.to_string()).collect());
        let branch = |b: &str| RowCheckout::Branch(b.into());
        assert_eq!(go(&["a", "origin/a", "tag: v1"]), branch("a"));
        assert_eq!(go(&["origin/a"]), branch("origin/a"));
        assert_eq!(go(&["a", "origin/b"]), branch("a"));
        assert_eq!(go(&["a", "b"]), pick(&["a", "b"]));
        assert_eq!(go(&["HEAD -> main", "a"]), pick(&["a"]));
        assert_eq!(go(&["HEAD -> main", "origin/main"]), RowCheckout::Nothing);
        assert_eq!(go(&["HEAD"]), RowCheckout::Nothing);
        assert_eq!(go(&["refs/stash"]), RowCheckout::Nothing);
        assert_eq!(go(&["tag: v1"]), RowCheckout::Commit);
        assert_eq!(go(&[]), RowCheckout::Commit);
    }

    #[test]
    fn a_squash_merge_subject_gives_its_pr_number() {
        assert_eq!(
            pr_suffix("feat: grafo con agentes (#118)"),
            Some(("feat: grafo con agentes", 118))
        );
        assert_eq!(pr_suffix("fix: algo (#7) "), Some(("fix: algo", 7)));
        // Solo al final, y solo con un número.
        for plain in [
            "fix (#12) y más",
            "nota (#abc)",
            "nota (#)",
            "nota (#+3)",
            "(#9",
        ] {
            assert_eq!(pr_suffix(plain), None, "{plain}");
        }
    }

    #[test]
    fn ctrl_click_compares_from_the_chosen_commit() {
        let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        let a = Some("a".to_string());
        // Sin Ctrl, un clic deja de comparar.
        assert_eq!(
            compare_on_click(false, pair("a", "b"), a.clone(), "c"),
            None
        );
        // Con Ctrl, desde el elegido hasta el pulsado.
        assert_eq!(compare_on_click(true, None, a.clone(), "b"), pair("a", "b"));
        // Comparando, otro Ctrl+clic cambia solo el «hasta».
        assert_eq!(
            compare_on_click(true, pair("a", "b"), Some("b".into()), "c"),
            pair("a", "c")
        );
        // Sobre el mismo commit, o sin ninguno elegido, no hay nada que comparar.
        assert_eq!(compare_on_click(true, None, a, "a"), None);
        assert_eq!(compare_on_click(true, None, None, "a"), None);
    }

    /// Datos de ejemplo: `main` con una rama lateral que se fusiona.
    pub(in crate::app) fn sample() -> Graph {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let id = |n: usize| format!("{:08x}", 0x9e37_79b9_u32.wrapping_mul(n as u32 + 1)).repeat(5);
        // (padres, refs, horas de antigüedad, asunto, autor)
        type Entry<'a> = (&'a [usize], &'a [&'a str], i64, &'a str, &'a str);
        let entries: [Entry; 8] = [
            (
                &[1],
                &["HEAD -> main"],
                0,
                "docs: explica la pestaña Grafo",
                "Ana Pérez",
            ),
            (
                &[2, 3],
                &["origin/main", "origin/HEAD"],
                3,
                "Merge branch 'orion/tarea-1'",
                "Ana Pérez",
            ),
            (&[5], &[], 5, "fix: el panel no pierde el foco", "Ana Pérez"),
            (
                &[4],
                &["orion/tarea-1", "origin/orion/tarea-1"],
                8,
                "feat: filtro por autor",
                "Claude",
            ),
            (&[5], &[], 26, "feat: lista de commits", "Claude"),
            (&[6], &["tag: v0.1"], 50, "release: v0.1", "Ana Pérez"),
            (&[7], &[], 24 * 40, "feat: lee el log de git", "Ana Pérez"),
            (&[], &[], 24 * 400, "Commit inicial", "Ana Pérez"),
        ];
        let commits = entries
            .into_iter()
            .enumerate()
            .map(|(n, (parents, refs, hours, subject, author))| Commit {
                id: id(n),
                parents: parents.iter().map(|&p| id(p)).collect(),
                refs: refs.iter().map(|r| r.to_string()).collect(),
                author: author.into(),
                time: now - hours * 3600,
                subject: subject.into(),
            })
            .collect();
        git_graph::build(commits)
    }

    #[test]
    fn relative_dates() {
        let ago = |secs: i64| ago(100_000_000, 100_000_000 - secs);
        assert_eq!(ago(-50), "ahora");
        assert_eq!(ago(59), "ahora");
        assert_eq!(ago(60), "hace 1 min");
        assert_eq!(ago(3 * 3600), "hace 3 h");
        assert_eq!(ago(2 * 86_400), "hace 2 d");
        assert_eq!(ago(30 * 86_400), "hace 1 mes");
        assert_eq!(ago(90 * 86_400), "hace 3 meses");
        assert_eq!(ago(800 * 86_400), "hace 2 a");
    }

    #[test]
    fn absolute_dates() {
        assert_eq!(date_utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(date_utc(951_827_696), "2000-02-29 12:34 UTC");
        assert_eq!(date_utc(-1), "1969-12-31 23:59 UTC");
    }

    #[test]
    fn search_finds_subject_author_hash_and_refs() {
        let commit = &sample().commits[3];
        for needle in ["filtro", "claude", &commit.id[..7], "orion/tarea"] {
            assert!(matches(commit, needle), "{needle}");
        }
        assert!(!matches(commit, "nada"));
    }

    #[test]
    fn ref_labels_join_a_branch_with_its_remote() {
        let refs: Vec<String> = [
            "HEAD -> main",
            "origin/main",
            "origin/HEAD",
            "orion/tarea-1",
            "feature/x",
            "origin/solo-remota",
            "tag: v0.1",
            "refs/stash",
        ]
        .map(String::from)
        .to_vec();
        let labels = ref_labels(&refs, true, true);
        let shown: Vec<(RefKind, &str, Option<&str>)> = labels
            .iter()
            .map(|l| (l.kind, l.name.as_str(), l.remote.as_deref()))
            .collect();
        assert_eq!(
            shown,
            vec![
                (RefKind::Head, "main", Some("origin/main")),
                (RefKind::Local, "feature/x", None),
                (RefKind::Local, "orion/tarea-1", None),
                (RefKind::Remote, "origin/solo-remota", None),
                (RefKind::Tag, "v0.1", None),
                (RefKind::Stash, "stash", None),
            ]
        );
        assert_eq!(labels[0].target(), Some(Target::Local("main".into())));

        // Sin remotas ni tags: la nube y los chips sueltos desaparecen.
        let labels = ref_labels(&refs, false, false);
        assert!(labels.iter().all(|l| l.remote.is_none()));
        assert!((labels.iter()).all(|l| !matches!(l.kind, RefKind::Remote | RefKind::Tag)));
        assert_eq!(
            ref_labels(&["HEAD".into()], true, true)[0].kind,
            RefKind::Detached
        );
    }

    #[test]
    fn columns_never_overlap() {
        for width in (0..2400).step_by(7) {
            for (refs_w, graph_w, lanes) in [(170.0, 260.0, 3), (420.0, 900.0, 40), (60.0, 30.0, 1)]
            {
                let x = Rangef::new(100.0, 100.0 + width as f32);
                let cols = Columns::new(x, refs_w, graph_w, graph_need(lanes));
                let ranges = [
                    Some(cols.refs),
                    Some(cols.graph),
                    Some(cols.message),
                    cols.date,
                ];
                let mut last = x.min;
                for range in ranges.into_iter().flatten() {
                    assert!(range.min >= last - 0.01, "{width}: {cols:?}");
                    assert!(range.max >= range.min, "{width}: {cols:?}");
                    assert!(range.max <= x.max + 0.01, "{width}: {cols:?}");
                    last = range.max;
                }
            }
        }
        // Con ancho de sobra, cada columna tiene lo que pidió y el mensaje se lleva el resto.
        let x = Rangef::new(0.0, 1400.0);
        let cols = Columns::new(x, 170.0, 260.0, graph_need(3));
        assert_eq!(cols.refs.span(), 170.0);
        assert_eq!(cols.graph.span(), graph_need(3));
        assert!(!cols.overflow && cols.date.is_some());
        assert!(cols.message.span() > 800.0);
        // Muchos carriles: el grafo se queda en su ancho y los del borde se desvanecen.
        let cols = Columns::new(x, 170.0, 260.0, graph_need(30));
        assert_eq!(cols.graph.span(), 260.0);
        assert!(cols.overflow);
        assert_eq!(cols.fade(cols.lane_x(0)), 1.0);
        assert_eq!(cols.fade(cols.graph.max), 0.0);
    }

    #[test]
    fn bends_are_smooth_quarter_circles() {
        let points = bend(0.0, 44.0, 10.0, 25.0);
        assert_eq!(points.first(), Some(&pos2(0.0, 10.0)));
        assert_eq!(points.last(), Some(&pos2(44.0, 25.0)));
        // Sale en horizontal y llega en vertical, sin saltos entre puntos.
        assert_eq!(points[1].y, 10.0);
        assert!((points[points.len() - 2].x - 44.0).abs() < 0.01);
        for pair in points[1..points.len() - 1].windows(2) {
            assert!(pair[0].distance(pair[1]) < 2.0, "{pair:?}");
        }
    }

    /// Cuánto tardan la carga completa y la huella (mediana de 7), sobre este repo o `ORION_REPO`.
    /// No es un test de verdad: `cargo test load_time -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn load_time() {
        let repo = std::env::var("ORION_REPO").unwrap_or(env!("CARGO_MANIFEST_DIR").into());
        let repo = PathBuf::from(repo);
        let median = |f: &dyn Fn()| {
            let mut times: Vec<_> = (0..7)
                .map(|_| {
                    let start = Instant::now();
                    f();
                    start.elapsed()
                })
                .collect();
            times.sort();
            times[3]
        };
        let load = median(&|| assert!(load_all(&repo, None, LIMIT).is_ok()));
        let print = median(&|| assert!(git_graph::fingerprint(&repo).is_ok()));
        println!("carga completa: {load:?} · huella: {print:?}");
    }

    #[test]
    fn search_jumps_around_the_matches() {
        let commits = sample().commits;
        let hits: Vec<usize> = (0..commits.len())
            .filter(|&i| matches(&commits[i], "claude"))
            .collect();
        assert!(hits.len() >= 2, "{hits:?}");
        let hit = |i: usize| matches(&commits[i], "claude");
        let next = |from, back| next_match(commits.len(), from, back, hit);
        assert_eq!(next(None, false), Some(hits[0]));
        assert_eq!(next(None, true), hits.last().copied());
        assert_eq!(next(Some(hits[0]), false), Some(hits[1]));
        // Da la vuelta en las dos direcciones.
        assert_eq!(next(hits.last().copied(), false), Some(hits[0]));
        assert_eq!(next(Some(hits[0]), true), hits.last().copied());
        assert_eq!(next_match(commits.len(), None, false, |_| false), None);
        // Con la búsqueda vacía no se salta a ningún lado.
        let mut view = GraphView::new(sample());
        view.jump(false);
        assert_eq!(view.selected, None);
    }

    #[test]
    fn prefs_survive_missing_fields() {
        let prefs: Prefs = serde_json::from_str(r#"{"show_tags":false}"#).unwrap();
        assert!(!prefs.show_tags && prefs.show_remotes);
        assert_eq!(prefs.left_w, Prefs::default().left_w);
    }

    #[test]
    fn author_initials() {
        assert_eq!(initials("Ana Pérez"), "AP");
        assert_eq!(initials("juan de la cruz"), "JC");
        assert_eq!(initials("Claude"), "C");
        assert_eq!(initials("  (élise)  "), "É");
        assert_eq!(initials(""), "?");
    }

    #[test]
    fn initials_only_with_several_authors() {
        let draw = |graph: Graph| {
            let mut view = GraphView::new(graph);
            let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
                view.list(ui, false, &mut Actions::new(PathBuf::from(".")));
            });
            output.textures_delta.clear();
            texts(&output)
        };
        let has_initials = |texts: Vec<String>| texts.iter().any(|t| t == "AP");
        assert!(has_initials(draw(sample())));
        let mut solo = sample();
        for commit in &mut solo.commits {
            commit.author = "Ana Pérez".into();
        }
        assert!(!has_initials(draw(solo)));
    }

    #[test]
    fn view_draws_without_input() {
        let mut view = GraphView::new(sample());
        view.selected = Some(1);
        view.filter = "merge".into();
        view.wip = 2;
        let (mut refresh, mut clicks) = (true, ListClicks::default());
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            refresh = view.toolbar(ui, false);
            clicks = view.list(ui, true, &mut Actions::new(PathBuf::from(".")));
        });
        assert!(!refresh && !clicks.more && !clicks.wip);
        // Los cambios de carril salen como codos redondeados.
        assert!(
            output
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, Shape::Path(path) if path.points.len() > 4))
        );
        let texts = texts(&output);
        // La fila del WIP va primero, y la rama con su remota es un solo chip.
        assert!(
            texts.iter().any(|t| t == "// WIP · 2 archivos"),
            "{texts:?}"
        );
        assert!(texts.iter().any(|t| t == "orion/tarea-1"), "{texts:?}");
        assert!(
            !texts.iter().any(|t| t == "origin/orion/tarea-1"),
            "{texts:?}"
        );
        output.textures_delta.clear();
    }

    fn texts(output: &egui::FullOutput) -> Vec<String> {
        output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(text) => Some(text.galley.text().to_string()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn list_has_a_header_and_no_author_column() {
        let mut view = GraphView::new(sample());
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            view.list(ui, false, &mut Actions::new(PathBuf::from(".")));
        });
        let texts = texts(&output);
        for expected in ["RAMA / TAG", "GRAFO", "MENSAJE", "FECHA"] {
            assert!(texts.iter().any(|t| t == expected), "{expected}: {texts:?}");
        }
        // El autor completo ya no ocupa una columna: solo quedan sus iniciales en el nodo.
        assert!(!texts.iter().any(|t| t == "Ana Pérez" || t == "Claude"));
        output.textures_delta.clear();
    }

    #[test]
    fn a_folded_branch_survives_reloads_and_opens_on_demand() {
        let mut view = GraphView::new(sample());
        let ids: Vec<String> = view.all.iter().map(|c| c.id.clone()).collect();
        let (tip, name) = view.foldable(1).remove(0);
        assert_eq!((&tip, name.as_deref()), (&ids[3], Some("orion/tarea-1")));
        // Se pliega con un commit de adentro elegido: queda elegida la fila plegada.
        view.selected = Some(4);
        view.toggle_fold(&tip);
        assert_eq!((view.graph.commits.len(), view.selected), (7, Some(3)));
        // La búsqueda encuentra la fila por lo que esconde.
        view.selected = None;
        view.filter = "lista de commits".into();
        view.jump(false);
        assert_eq!(view.selected, Some(3));
        // `sample` cambia las fechas, no los hashes: sigue plegada.
        view.replace(sample());
        assert_eq!(view.graph.commits.len(), 7);
        view.reveal(&ids[4]);
        assert_eq!((view.graph.commits.len(), view.selected), (8, Some(3)));
    }

    #[test]
    fn reloading_keeps_the_selection_by_id() {
        let mut view = GraphView::new(sample());
        view.selected = Some(3);
        let id = view.graph.commits[3].id.clone();
        // Entró un commit nuevo arriba: el elegido baja una fila.
        let mut newer = sample();
        let mut top = newer.commits[0].clone();
        top.id = "nuevo".into();
        newer.commits.insert(0, top);
        newer.rows.insert(0, newer.rows[0].clone());
        view.replace(newer);
        assert_eq!(view.selected, Some(4));
        assert_eq!(view.graph.commits[4].id, id);
        // El commit ya no está (ej. se reescribió la rama): no queda nada elegido.
        let mut gone = sample();
        gone.commits.remove(3);
        gone.rows.remove(3);
        view.replace(gone);
        assert_eq!(view.selected, None);
    }
}
