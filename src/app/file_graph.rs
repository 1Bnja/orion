//! Vista interactiva del grafo de archivos (estilo Obsidian): simulación física force-directed
//! con Barnes-Hut para proyectos grandes, cámara con zoom/paneo, efecto foco por vecindad y panel
//! inspector de dependencias entrantes y salientes.

use super::chrome::{
    Icon, RADIUS, icon_button, icon_text_button, label, medium, search_field, selectable_row,
    toggle,
};
use crate::colors::{mix, readable, surface, theme};
use crate::file_graph::{
    FileGraph, FileNode, LoadSource, LoadedGraph, PinnedPositions, node_context_snippet,
    node_radius,
};
use crate::i18n::{t, tf};
use crate::links::{self, Link};
use eframe::egui::epaint::PathShape;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Key, Modifiers, Painter, PointerButton, Pos2, Rect,
    Sense, Stroke, StrokeKind, Vec2, pos2, vec2,
};
use sim::*;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

mod sim;

/// Colores ANSI visibles para agrupar archivos por carpeta: sin negros, grises ni blancos.
const LANE_COLORS: [usize; 12] = [4, 2, 5, 3, 6, 1, 12, 10, 13, 11, 14, 9];

/// Límites de zoom de la cámara.
const MIN_ZOOM: f32 = 0.15;
const MAX_ZOOM: f32 = 4.0;

/// Opacidad de nodos y aristas fuera de la vecindad enfocada.
const DIM_ALPHA: f32 = 0.18;
/// Umbral de `zoom * radius` para dibujar la etiqueta debajo de un nodo sin foco.
const LABEL_THRESHOLD: f32 = 9.0;
/// Desplazamiento mínimo en puntos de pantalla para distinguir un arrastre real de un clic simple.
const DRAG_PIN_THRESHOLD: f32 = 3.0;

/// Geometría del panel inspector derecho.
const INSPECTOR_DEFAULT_W: f32 = 270.0;
const INSPECTOR_MIN_W: f32 = 210.0;
const INSPECTOR_MAX_W: f32 = 420.0;
const CANVAS_MIN_W: f32 = 220.0;

/// Estado de la cámara 2D sobre el lienzo.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Camera {
    /// Desplazamiento en puntos de pantalla desde el centro del lienzo.
    pan: Vec2,
    /// Escala acotada a `[MIN_ZOOM, MAX_ZOOM]`.
    zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl Camera {
    /// Aplica un factor multiplicativo de zoom manteniendo fijo el punto bajo `cursor`.
    fn zoom_at(&mut self, cursor: Pos2, canvas_center: Pos2, factor: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let world = screen_to_world(cursor, canvas_center, self.pan, self.zoom);
        let next_zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom = next_zoom;
        self.pan = (cursor - canvas_center) - world.to_vec2() * next_zoom;
    }

    /// Centra la cámara en `world` conservando el zoom actual.
    fn center_on(&mut self, world: Pos2) {
        self.pan = -world.to_vec2() * self.zoom;
    }

    /// Encuadra todos los nodos visibles dentro de `canvas_rect` con un margen cómodo.
    fn fit(
        &mut self,
        positions: &[Pos2],
        graph: &FileGraph,
        show_orphans: bool,
        canvas_rect: Rect,
    ) {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        for (i, node) in graph.nodes.iter().enumerate() {
            if !node_visible(node, show_orphans) {
                continue;
            }
            let Some(&p) = positions.get(i) else {
                continue;
            };
            if !p.x.is_finite() || !p.y.is_finite() {
                continue;
            }
            let r = node_radius(node.degree()) + 12.0;
            min_x = min_x.min(p.x - r);
            max_x = max_x.max(p.x + r);
            min_y = min_y.min(p.y - r);
            max_y = max_y.max(p.y + r);
        }

        if !min_x.is_finite() {
            *self = Self::default();
            return;
        }

        let span_x = (max_x - min_x).max(40.0);
        let span_y = (max_y - min_y).max(40.0);
        let avail_x = (canvas_rect.width() - 64.0).max(40.0);
        let avail_y = (canvas_rect.height() - 64.0).max(40.0);
        let zoom = (avail_x / span_x)
            .min(avail_y / span_y)
            .clamp(MIN_ZOOM, 1.5);
        let center = pos2((min_x + max_x) * 0.5, (min_y + max_y) * 0.5);

        self.zoom = zoom;
        self.pan = -center.to_vec2() * zoom;
    }
}

/// Convierte coordenadas del mundo de la simulación a coordenadas de pantalla.
fn world_to_screen(world: Pos2, canvas_center: Pos2, pan: Vec2, zoom: f32) -> Pos2 {
    canvas_center + pan + world.to_vec2() * zoom
}

/// Convierte coordenadas de pantalla a coordenadas del mundo de la simulación.
fn screen_to_world(screen: Pos2, canvas_center: Pos2, pan: Vec2, zoom: f32) -> Pos2 {
    let safe_zoom = if zoom.abs() < 1e-6 { 1.0 } else { zoom };
    ((screen - canvas_center - pan) / safe_zoom).to_pos2()
}

/// ¿Este nodo entra en el lienzo con la configuración actual de huérfanos?
fn node_visible(node: &FileNode, show_orphans: bool) -> bool {
    show_orphans || node.degree() > 0
}

/// Devuelve el índice del nodo visible bajo `screen_pos`, respetando el radio variable
/// `node_radius(degree)` de cada nodo y eligiendo el más cercano si se superponen.
fn hit_test(
    screen_pos: Pos2,
    canvas_center: Pos2,
    pan: Vec2,
    zoom: f32,
    graph: &FileGraph,
    positions: &[Pos2],
    show_orphans: bool,
) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, node) in graph.nodes.iter().enumerate() {
        if !node_visible(node, show_orphans) {
            continue;
        }
        let Some(&world) = positions.get(i) else {
            continue;
        };
        let center = world_to_screen(world, canvas_center, pan, zoom);
        // Al alejarse mucho se mantiene un radio mínimo clicable de 4 pt sin alterar radios grandes.
        let radius = (node_radius(node.degree()) * zoom).max(4.0);
        let dist_sq = (screen_pos - center).length_sq();
        if dist_sq <= radius * radius {
            let better = best.is_none_or(|(_, best_d2)| dist_sq < best_d2);
            if better {
                best = Some((i, dist_sq));
            }
        }
    }
    best.map(|(i, _)| i)
}

/// Hash FNV-1a de 64 bits determinista (sin semilla aleatoria de `HashMap`).
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Color determinista para una carpeta usando la paleta ANSI del tema actual y contraste legible.
fn folder_color(folder: &str) -> Color32 {
    let t = theme();
    let slot = LANE_COLORS[(fnv1a_64(folder.as_bytes()) as usize) % LANE_COLORS.len()];
    readable(t.ansi[slot], t.bg)
}

/// Construye la ruta nativa del sistema operativo a partir de `root` y los segmentos de `rel`.
fn native_path(root: &Path, rel: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    for seg in rel.split('/') {
        if !seg.is_empty() {
            path.push(seg);
        }
    }
    path
}

/// Abre un archivo del grafo en el editor o aplicación predeterminada.
fn open_node(root: &Path, rel: &str) {
    links::open(Link::File {
        path: native_path(root, rel),
        line: None,
        col: None,
    });
}

/// ¿El nodo coincide con la búsqueda (`needle` ya viene en minúsculas y recortado)?
fn matches_filter(node: &FileNode, needle: &str) -> bool {
    !needle.is_empty()
        && (node.name.to_lowercase().contains(needle) || node.path.to_lowercase().contains(needle))
}

// ---------------------------------------------------------------------------
// Dibujo auxiliar
// ---------------------------------------------------------------------------

/// Punta de flecha triangular apoyada en `tip`, apuntando en la dirección unitaria `dir`.
fn draw_arrow_head(painter: &Painter, tip: Pos2, dir: Vec2, size: f32, color: Color32) {
    let perp = vec2(-dir.y, dir.x);
    let base = tip - dir * size;
    let wing = perp * (size * 0.48);
    painter.add(PathShape::convex_polygon(
        vec![tip, base + wing, base - wing],
        color,
        Stroke::NONE,
    ));
}

/// Acciones que el inspector del nodo seleccionado delega a la pestaña / app.
#[derive(Default)]
struct InspectorOutcome {
    toast: Option<String>,
    orchestrate: Option<String>,
}

/// Marco del panel inspector derecho, coherente con `graph_panels.rs`.
fn inspector_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(surface(theme().sidebar()))
        .inner_margin(egui::Margin {
            left: 10,
            right: 10,
            top: 8,
            bottom: 8,
        })
}

/// Resumen `'N archivos · M vínculos'` (con aviso de omitidos si `truncated > 0`).
fn summary_text(graph: &FileGraph, with_truncated: bool) -> String {
    let base = tf(
        "{n} archivos · {m} vínculos",
        &[
            ("n", &graph.nodes.len().to_string()),
            ("m", &graph.edges.len().to_string()),
        ],
    );
    if with_truncated && graph.truncated > 0 {
        tf(
            "{base} (+{n} omitidos)",
            &[("base", &base), ("n", &graph.truncated.to_string())],
        )
    } else {
        base
    }
}

/// Tooltip del resumen a la derecha: origen de carga en caché y aviso de truncado si corresponde.
fn summary_tooltip(graph: &FileGraph, source: Option<LoadSource>) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(source) = source {
        let line = match source {
            LoadSource::CacheHit => t("Cargado desde caché (sin cambios)").to_string(),
            LoadSource::Incremental { reparsed, reused } => tf(
                "Actualización incremental: {reparsed} reanalizados, {reused} reutilizados",
                &[
                    ("reparsed", &reparsed.to_string()),
                    ("reused", &reused.to_string()),
                ],
            ),
            LoadSource::FullBuild => t("Análisis completo (caché actualizado)").to_string(),
        };
        parts.push(line);
    }
    if graph.truncated > 0 {
        parts.push(tf(
            "Se mostraron los primeros {shown} archivos ({omitted} omitidos por el tope).",
            &[
                ("shown", &graph.nodes.len().to_string()),
                ("omitted", &graph.truncated.to_string()),
            ],
        ));
    }
    (!parts.is_empty()).then(|| parts.join("\n"))
}

/// Precalcula listas ordenadas de vecinos entrantes y salientes por nodo.
fn build_adjacency(graph: &FileGraph) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
    let n = graph.nodes.len();
    let mut incoming = vec![Vec::new(); n];
    let mut outgoing = vec![Vec::new(); n];
    for edge in &graph.edges {
        if edge.from < n && edge.to < n && edge.from != edge.to {
            outgoing[edge.from].push(edge.to);
            incoming[edge.to].push(edge.from);
        }
    }
    for list in incoming.iter_mut().chain(outgoing.iter_mut()) {
        list.sort_by(|&a, &b| graph.nodes[a].path.cmp(&graph.nodes[b].path));
    }
    (incoming, outgoing)
}

// ---------------------------------------------------------------------------
// Vista interactiva del grafo de archivos
// ---------------------------------------------------------------------------

struct FileGraphView {
    graph: FileGraph,
    incoming: Vec<Vec<usize>>,
    outgoing: Vec<Vec<usize>>,
    sim: Simulation,
    forces: Forces,
    camera: Camera,
    filter: String,
    show_orphans: bool,
    show_arrows: bool,
    selected: Option<usize>,
    hovered: Option<usize>,
    dragged: Option<usize>,
    drag_origin: Option<Pos2>,
    drag_moved: bool,
    panning: bool,
    /// Encuadra los nodos visibles en el primer frame en que conocemos el tamaño del lienzo.
    needs_fit: bool,
    inspector_w: f32,
}

impl FileGraphView {
    #[cfg(test)]
    fn new(graph: FileGraph) -> Self {
        Self::new_with_pinned(graph, &PinnedPositions::new())
    }

    fn new_with_pinned(graph: FileGraph, pinned: &PinnedPositions) -> Self {
        let (incoming, outgoing) = build_adjacency(&graph);
        let mut sim = Simulation::new(&graph);
        sim.apply_pinned(&graph, pinned);
        Self {
            graph,
            incoming,
            outgoing,
            sim,
            forces: Forces::default(),
            camera: Camera::default(),
            filter: String::new(),
            show_orphans: true,
            show_arrows: true,
            selected: None,
            hovered: None,
            dragged: None,
            drag_origin: None,
            drag_moved: false,
            panning: false,
            needs_fit: true,
            inspector_w: INSPECTOR_DEFAULT_W,
        }
    }

    /// Reemplaza el grafo tras una recarga conservando preferencias, selección y nodos fijados por
    /// ruta.
    fn replace(&mut self, graph: FileGraph) {
        let prev_path = self
            .selected
            .and_then(|i| self.graph.nodes.get(i))
            .map(|n| n.path.clone());
        let prev_pinned = self.sim.pinned_positions(&self.graph);
        let (incoming, outgoing) = build_adjacency(&graph);
        let mut sim = Simulation::new(&graph);
        sim.apply_pinned(&graph, &prev_pinned);
        self.selected = prev_path.and_then(|p| graph.nodes.iter().position(|n| n.path == p));
        if let Some(sel) = self.selected
            && !node_visible(&graph.nodes[sel], self.show_orphans)
        {
            self.selected = None;
        }
        self.graph = graph;
        self.incoming = incoming;
        self.outgoing = outgoing;
        self.sim = sim;
        self.hovered = None;
        self.dragged = None;
        self.drag_origin = None;
        self.drag_moved = false;
        self.panning = false;
        self.needs_fit = true;
        if self.sim.pinned_positions(&self.graph).len() != prev_pinned.len() {
            self.persist_layout();
        }
    }

    /// Guarda en disco las posiciones fijadas del proyecto actual.
    /// ponytail: corre en el hilo de la ventana solo al fijar o soltar un nodo (JSON chico);
    /// así queda escrito de inmediato aunque la persona cierre Orion enseguida.
    fn persist_layout(&self) {
        let pinned = self.sim.pinned_positions(&self.graph);
        let _ = crate::file_graph::save_layout(&self.graph.root, &pinned);
    }

    /// Selecciona un nodo y centra la cámara sobre él.
    fn focus_node(&mut self, idx: usize) {
        if let Some(pos) = self.sim.pos.get(idx).copied() {
            if !node_visible(&self.graph.nodes[idx], self.show_orphans) {
                self.show_orphans = true;
                self.sim.wake();
            }
            self.selected = Some(idx);
            self.camera.center_on(pos);
        }
    }

    /// Barra superior: búsqueda, filtros, menú de fuerzas, ajustar, recargar y resumen.
    /// Devuelve `true` si se pulsó «Recargar».
    fn toolbar(&mut self, ui: &mut egui::Ui, busy: bool, source: Option<LoadSource>) -> bool {
        let mut reload = false;
        ui.horizontal(|ui| {
            let search_w = (ui.available_width() - 560.0).clamp(130.0, 260.0);
            let search = search_field(ui, &mut self.filter, t("Buscar archivo o ruta…"), search_w);
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            if search.lost_focus() && enter {
                let needle = self.filter.trim().to_lowercase();
                if let Some(idx) = self
                    .graph
                    .nodes
                    .iter()
                    .enumerate()
                    .find(|(_, n)| node_visible(n, self.show_orphans) && matches_filter(n, &needle))
                    .map(|(i, _)| i)
                {
                    self.focus_node(idx);
                }
            }

            ui.add_space(6.0);
            let prev_orphans = self.show_orphans;
            toggle(ui, t("Huérfanos"), &mut self.show_orphans);
            if self.show_orphans != prev_orphans {
                if let Some(sel) = self.selected
                    && !node_visible(&self.graph.nodes[sel], self.show_orphans)
                {
                    self.selected = None;
                }
                self.sim.wake();
            }

            toggle(ui, t("Flechas"), &mut self.show_arrows);

            let forces_btn = icon_text_button(ui, Icon::Advanced, t("Fuerzas"), true);
            egui::Popup::menu(&forces_btn)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_min_width(240.0);
                    let before = self.forces;
                    ui.label(egui::RichText::new(t("Simulación física")).font(medium(12.5)));
                    ui.add_space(4.0);
                    egui::Grid::new("file-graph-forces-grid")
                        .num_columns(2)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            ui.label(t("Repulsión"));
                            ui.add(
                                egui::Slider::new(&mut self.forces.repel_force, 500.0..=20_000.0)
                                    .logarithmic(true)
                                    .max_decimals(0),
                            );
                            ui.end_row();

                            ui.label(t("Distancia de enlace"));
                            ui.add(
                                egui::Slider::new(&mut self.forces.link_distance, 15.0..=200.0)
                                    .max_decimals(0),
                            );
                            ui.end_row();

                            ui.label(t("Fuerza de enlace"));
                            ui.add(
                                egui::Slider::new(&mut self.forces.link_force, 0.01..=0.35)
                                    .max_decimals(2),
                            );
                            ui.end_row();

                            ui.label(t("Gravedad central"));
                            ui.add(
                                egui::Slider::new(&mut self.forces.center_force, 0.0..=0.15)
                                    .max_decimals(3),
                            );
                            ui.end_row();
                        });
                    ui.add_space(6.0);
                    if icon_text_button(ui, Icon::ArrowBackUp, t("Reiniciar"), true).clicked() {
                        self.forces = Forces::default();
                    }
                    if self.forces != before {
                        self.sim.wake();
                    }
                });

            if icon_text_button(ui, Icon::ArrowBackUp, t("Ajustar"), true)
                .on_hover_text(t("Encuadrar todos los archivos visibles"))
                .clicked()
            {
                self.needs_fit = true;
            }

            if self.sim.has_pinned()
                && icon_text_button(ui, Icon::ArrowBackUp, t("Soltar fijados"), true)
                    .on_hover_text(t("Liberar todos los nodos fijados"))
                    .clicked()
            {
                self.sim.unpin_all();
                self.persist_layout();
            }

            if icon_text_button(ui, Icon::Refresh, t("Recargar"), !busy).clicked() && !busy {
                reload = true;
            }
            if busy {
                ui.spinner();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let text = summary_text(&self.graph, true);
                let mut rt = egui::RichText::new(text)
                    .font(FontId::proportional(12.0))
                    .color(theme().muted());
                if self.graph.truncated > 0 {
                    rt = rt.color(theme().secondary());
                }
                let resp = ui.label(rt);
                if let Some(tip) = summary_tooltip(&self.graph, source) {
                    resp.on_hover_text(tip);
                }
            });
        });
        reload
    }

    /// Panel inspector derecho del archivo seleccionado.
    fn inspector(&mut self, ui: &mut egui::Ui) -> InspectorOutcome {
        let Some(idx) = self.selected.filter(|&i| i < self.graph.nodes.len()) else {
            return InspectorOutcome::default();
        };
        let room = (ui.available_width() - CANVAS_MIN_W).min(INSPECTOR_MAX_W);
        if room < INSPECTOR_MIN_W {
            return InspectorOutcome::default();
        }

        let mut close = false;
        let mut jump_to: Option<usize> = None;
        let mut open_selected = false;
        let mut unpin_selected = false;
        let mut copy_context = false;
        let mut send_orchestrate = false;
        let is_pinned = self.sim.is_pinned(idx);

        let node = &self.graph.nodes[idx];
        let name = node.name.clone();
        let path = node.path.clone();
        let folder = node.folder.clone();
        let degree = node.degree();
        let in_count = node.incoming;
        let out_count = node.outgoing;
        let incoming_ids = self.incoming[idx].clone();
        let outgoing_ids = self.outgoing[idx].clone();

        let panel = egui::Panel::right("file-graph-inspector")
            .resizable(true)
            .default_size(self.inspector_w.min(room))
            .size_range(INSPECTOR_MIN_W..=room)
            .frame(inspector_frame())
            .show_separator_line(true)
            .show(ui, |ui| {
                let th = theme();
                let dot_color = folder_color(&folder);

                // Cabecera: punto de carpeta, nombre y botón cerrar.
                let (header, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                let close_rect = Rect::from_center_size(
                    pos2(header.max.x - 11.0, header.center().y),
                    vec2(22.0, 22.0),
                );
                ui.painter().circle_filled(
                    pos2(header.min.x + 6.0, header.center().y),
                    4.5,
                    dot_color,
                );
                let title_rect = Rect::from_min_max(
                    pos2(header.min.x + 16.0, header.min.y),
                    pos2(close_rect.min.x - 6.0, header.max.y),
                );
                label(ui.painter(), title_rect, &name, medium(13.5), th.fg);
                if icon_button(
                    ui,
                    close_rect,
                    ui.make_persistent_id("file-graph-inspector-close"),
                    Icon::Close,
                )
                .on_hover_text(t("Cerrar panel"))
                .clicked()
                {
                    close = true;
                }

                // Ruta relativa.
                let (path_rect, path_resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                label(
                    ui.painter(),
                    path_rect,
                    &path,
                    FontId::monospace(11.5),
                    th.muted(),
                );
                path_resp.on_hover_text(&path);

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if icon_text_button(ui, Icon::ExternalLink, t("Abrir archivo"), true).clicked()
                    {
                        open_selected = true;
                    }
                    if icon_text_button(ui, Icon::Copy, t("Copiar contexto"), true)
                        .on_hover_text(t("Copiar archivo y sus dependencias para un modelo"))
                        .clicked()
                    {
                        copy_context = true;
                    }
                    if icon_text_button(ui, Icon::Palette, t("Enviar al orquestador"), true)
                        .on_hover_text(t(
                            "Abrir el orquestador con este nodo y sus dependencias como foco",
                        ))
                        .clicked()
                    {
                        send_orchestrate = true;
                    }
                    if is_pinned
                        && icon_text_button(ui, Icon::ArrowBackUp, t("Soltar nodo"), true)
                            .on_hover_text(t("Volver a mover este nodo con la física"))
                            .clicked()
                    {
                        unpin_selected = true;
                    }
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // Métricas.
                egui::Grid::new("file-graph-metrics")
                    .num_columns(2)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(t("Uniones totales"))
                                .font(FontId::proportional(12.0))
                                .color(th.secondary()),
                        );
                        ui.label(egui::RichText::new(degree.to_string()).font(medium(12.0)));
                        ui.end_row();

                        ui.label(
                            egui::RichText::new(t("Lo llaman (entrantes)"))
                                .font(FontId::proportional(12.0))
                                .color(th.secondary()),
                        );
                        ui.label(
                            egui::RichText::new(in_count.to_string())
                                .font(medium(12.0))
                                .color(readable(th.ansi[2], th.bg)),
                        );
                        ui.end_row();

                        ui.label(
                            egui::RichText::new(t("Llama a (salientes)"))
                                .font(FontId::proportional(12.0))
                                .color(th.secondary()),
                        );
                        ui.label(
                            egui::RichText::new(out_count.to_string())
                                .font(medium(12.0))
                                .color(th.accent()),
                        );
                        ui.end_row();
                    });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // Listas desplazables de vecinos entrantes y salientes.
                egui::ScrollArea::vertical()
                    .id_salt("file-graph-neighbors")
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        self.neighbor_section(
                            ui,
                            t("Lo llaman"),
                            &incoming_ids,
                            readable(th.ansi[2], th.bg),
                            &mut jump_to,
                        );
                        ui.add_space(10.0);
                        self.neighbor_section(
                            ui,
                            t("Llama a"),
                            &outgoing_ids,
                            th.accent(),
                            &mut jump_to,
                        );
                    });
            });

        if self.inspector_w <= room {
            self.inspector_w = panel.response.rect.width();
        }
        let mut outcome = InspectorOutcome::default();
        if open_selected {
            open_node(&self.graph.root, &path);
        }
        if copy_context && let Some(snippet) = node_context_snippet(&self.graph, &path, 1) {
            ui.ctx().copy_text(snippet);
            outcome.toast = Some(t("Contexto del nodo copiado al portapapeles").to_string());
        }
        if send_orchestrate && let Some(snippet) = node_context_snippet(&self.graph, &path, 1) {
            outcome.orchestrate = Some(snippet);
        }
        if unpin_selected {
            self.sim.unpin(idx);
            self.persist_layout();
        }
        if close {
            self.selected = None;
        } else if let Some(target) = jump_to {
            self.focus_node(target);
        }
        outcome
    }

    fn neighbor_section(
        &self,
        ui: &mut egui::Ui,
        title: &str,
        neighbors: &[usize],
        accent: Color32,
        jump_to: &mut Option<usize>,
    ) {
        let th = theme();
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(8.0, 16.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.0, accent);
            ui.label(
                egui::RichText::new(tf(
                    "{title} ({n})",
                    &[("title", title), ("n", &neighbors.len().to_string())],
                ))
                .font(medium(12.0))
                .color(th.fg),
            );
        });
        ui.add_space(2.0);
        if neighbors.is_empty() {
            ui.label(
                egui::RichText::new(t("Ninguno"))
                    .font(FontId::proportional(12.0))
                    .color(th.muted()),
            );
            return;
        }
        for &n_idx in neighbors {
            let n = &self.graph.nodes[n_idx];
            let (rect, resp) = selectable_row(ui, 24.0, false);
            let color = folder_color(&n.folder);
            ui.painter()
                .circle_filled(pos2(rect.min.x + 10.0, rect.center().y), 3.5, color);
            let text_rect = Rect::from_min_max(
                pos2(rect.min.x + 20.0, rect.min.y),
                pos2(rect.max.x - 6.0, rect.max.y),
            );
            label(
                ui.painter(),
                text_rect,
                &n.name,
                FontId::proportional(12.5),
                if resp.hovered() {
                    th.fg
                } else {
                    th.secondary()
                },
            );
            if resp.on_hover_text(&n.path).clicked() {
                *jump_to = Some(n_idx);
            }
        }
    }

    /// Lienzo interactivo con simulación física, cámara y dibujo estilo Obsidian.
    fn canvas(&mut self, ui: &mut egui::Ui, keys: bool) {
        let avail = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let center = rect.center();
        let th = theme();

        if self.needs_fit && rect.width() > 1.0 && rect.height() > 1.0 {
            self.camera
                .fit(&self.sim.pos, &self.graph, self.show_orphans, rect);
            self.needs_fit = false;
        }

        // Escape limpia la selección cuando ningún overlay ni campo de texto tiene el foco.
        if keys
            && self.selected.is_some()
            && !egui::Popup::is_any_open(ui.ctx())
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.selected = None;
        }

        // Zoom suave con rueda del mouse (o gesto de pellizco) hacia la posición del cursor.
        if response.hovered() {
            let (scroll_y, pinch, hover_pos) = ui.input(|i| {
                (
                    i.smooth_scroll_delta.y,
                    i.zoom_delta(),
                    i.pointer.hover_pos(),
                )
            });
            let mut factor = 1.0_f32;
            if scroll_y.abs() > 0.0 {
                factor *= (scroll_y * 0.002).exp();
            }
            if (pinch - 1.0).abs() > 1e-4 {
                factor *= pinch;
            }
            if (factor - 1.0).abs() > 1e-4 {
                let cursor = hover_pos.unwrap_or(center);
                self.camera.zoom_at(cursor, center, factor);
            }
        }

        // Arrastre de nodo o paneo del fondo.
        if response.drag_started_by(PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin().or_else(|| i.pointer.hover_pos()));
            if let Some(pos) = origin
                && let Some(idx) = hit_test(
                    pos,
                    center,
                    self.camera.pan,
                    self.camera.zoom,
                    &self.graph,
                    &self.sim.pos,
                    self.show_orphans,
                )
            {
                self.dragged = Some(idx);
                self.drag_origin = Some(pos);
                self.drag_moved = false;
                self.panning = false;
            } else {
                self.dragged = None;
                self.drag_origin = None;
                self.drag_moved = false;
                self.panning = true;
            }
        }

        if response.dragged_by(PointerButton::Primary) {
            if let Some(idx) = self.dragged {
                if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
                    if !self.drag_moved
                        && self
                            .drag_origin
                            .is_some_and(|start| (pointer - start).length() >= DRAG_PIN_THRESHOLD)
                    {
                        self.drag_moved = true;
                    }
                    if self.drag_moved {
                        self.sim.pos[idx] =
                            screen_to_world(pointer, center, self.camera.pan, self.camera.zoom);
                        self.sim.vel[idx] = Vec2::ZERO;
                        self.sim.wake_drag();
                    }
                }
            } else if self.panning {
                self.camera.pan += response.drag_delta();
            }
        }

        if response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            if let Some(idx) = self.dragged.take()
                && self.drag_moved
            {
                let world = self.sim.pos[idx];
                self.sim.pin(idx, world);
                self.persist_layout();
            }
            self.drag_origin = None;
            self.drag_moved = false;
            self.panning = false;
        }

        let active_drag = self.dragged.filter(|_| self.drag_moved);

        // Hover, clic, clic derecho (soltar fijado) y doble clic.
        let pointer_pos = ui.input(|i| i.pointer.hover_pos());
        self.hovered = active_drag.or_else(|| {
            pointer_pos.filter(|p| rect.contains(*p)).and_then(|p| {
                hit_test(
                    p,
                    center,
                    self.camera.pan,
                    self.camera.zoom,
                    &self.graph,
                    &self.sim.pos,
                    self.show_orphans,
                )
            })
        });

        if response.double_clicked_by(PointerButton::Primary) {
            let hit = response.interact_pointer_pos().and_then(|p| {
                hit_test(
                    p,
                    center,
                    self.camera.pan,
                    self.camera.zoom,
                    &self.graph,
                    &self.sim.pos,
                    self.show_orphans,
                )
            });
            if let Some(idx) = hit {
                open_node(&self.graph.root, &self.graph.nodes[idx].path);
            }
        } else if response.clicked_by(PointerButton::Primary) {
            let hit = response.interact_pointer_pos().and_then(|p| {
                hit_test(
                    p,
                    center,
                    self.camera.pan,
                    self.camera.zoom,
                    &self.graph,
                    &self.sim.pos,
                    self.show_orphans,
                )
            });
            self.selected = hit;
        } else if response.clicked_by(PointerButton::Secondary) {
            let hit = response.interact_pointer_pos().and_then(|p| {
                hit_test(
                    p,
                    center,
                    self.camera.pan,
                    self.camera.zoom,
                    &self.graph,
                    &self.sim.pos,
                    self.show_orphans,
                )
            });
            if let Some(idx) = hit
                && self.sim.is_pinned(idx)
            {
                self.sim.unpin(idx);
                self.persist_layout();
            }
        }

        if active_drag.is_some() || self.panning {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if self.hovered.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }

        // Paso de simulación física: pide repintado solo mientras sigue despierta o se arrastra.
        self.sim
            .step(&self.graph, &self.forces, self.show_orphans, active_drag);
        if !self.sim.sleeping || active_drag.is_some() {
            ui.ctx().request_repaint();
        }

        // Fondo y dibujo recortado al rectángulo del lienzo.
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(rect, 0.0, th.bg);

        if self.graph.nodes.is_empty() {
            painter.text(
                center,
                Align2::CENTER_CENTER,
                t("No se encontraron archivos para graficar."),
                FontId::proportional(13.5),
                th.muted(),
            );
            return;
        }

        let focus = self.hovered.or(self.selected);
        let needle = self.filter.trim().to_lowercase();
        let has_filter = !needle.is_empty();

        // Vecinos directos del nodo enfocado para el efecto foco estilo Obsidian.
        let mut neighbors: HashSet<usize> = HashSet::new();
        if let Some(f) = focus {
            neighbors.insert(f);
            for &i in &self.incoming[f] {
                neighbors.insert(i);
            }
            for &o in &self.outgoing[f] {
                neighbors.insert(o);
            }
        }

        let incoming_color = readable(th.ansi[2], th.bg);
        let outgoing_color = th.accent();
        let base_edge_color = mix(th.bg, th.fg, 0.22);
        let arrow_size = (7.0 * self.camera.zoom.sqrt()).clamp(4.0, 10.0);

        // 1. Aristas: primero las atenuadas/normales, después las conectadas al nodo enfocado.
        for pass in 0..2 {
            for edge in &self.graph.edges {
                let (from_node, to_node) =
                    (&self.graph.nodes[edge.from], &self.graph.nodes[edge.to]);
                if !node_visible(from_node, self.show_orphans)
                    || !node_visible(to_node, self.show_orphans)
                {
                    continue;
                }
                let is_focus_edge = focus.is_some_and(|f| edge.from == f || edge.to == f);
                if (pass == 0) == is_focus_edge {
                    continue;
                }

                let p_from = world_to_screen(
                    self.sim.pos[edge.from],
                    center,
                    self.camera.pan,
                    self.camera.zoom,
                );
                let p_to = world_to_screen(
                    self.sim.pos[edge.to],
                    center,
                    self.camera.pan,
                    self.camera.zoom,
                );
                // Descarta aristas completamente fuera del lienzo.
                let seg_bounds = Rect::from_two_pos(p_from, p_to).expand(12.0);
                if !seg_bounds.intersects(rect) {
                    continue;
                }

                let delta = p_to - p_from;
                let dist = delta.length();
                if dist < 1.0 {
                    continue;
                }
                let dir = delta / dist;
                let r_from = node_radius(from_node.degree()) * self.camera.zoom;
                let r_to = node_radius(to_node.degree()) * self.camera.zoom;
                if dist <= r_from + r_to + 1.0 {
                    continue;
                }

                let start = p_from + dir * r_from;
                let tip = p_to - dir * (r_to + 1.5);
                let (color, width) = if let Some(f) = focus {
                    if edge.from == f {
                        (outgoing_color, 1.6)
                    } else if edge.to == f {
                        (incoming_color, 1.6)
                    } else {
                        (base_edge_color.gamma_multiply(DIM_ALPHA), 1.0)
                    }
                } else if has_filter {
                    let hit =
                        matches_filter(from_node, &needle) || matches_filter(to_node, &needle);
                    if hit {
                        (base_edge_color, 1.1)
                    } else {
                        (base_edge_color.gamma_multiply(DIM_ALPHA), 1.0)
                    }
                } else {
                    (base_edge_color, 1.0)
                };

                let end = if self.show_arrows && dist > r_from + r_to + arrow_size + 2.0 {
                    tip - dir * (arrow_size * 0.7)
                } else {
                    tip
                };
                painter.line_segment([start, end], Stroke::new(width, color));
                if self.show_arrows && dist > r_from + r_to + arrow_size + 2.0 {
                    draw_arrow_head(&painter, tip, dir, arrow_size, color);
                }
            }
        }

        // 2. Nodos: primero los atenuados, luego los activos y el seleccionado/hover encima.
        for pass in 0..2 {
            for (i, node) in self.graph.nodes.iter().enumerate() {
                if !node_visible(node, self.show_orphans) {
                    continue;
                }
                let is_match = has_filter && matches_filter(node, &needle);
                let in_focus = focus.is_none_or(|_| neighbors.contains(&i));
                let highlight =
                    focus.is_some_and(|_| neighbors.contains(&i)) || (focus.is_none() && is_match);
                if (pass == 0) == highlight {
                    continue;
                }

                let screen =
                    world_to_screen(self.sim.pos[i], center, self.camera.pan, self.camera.zoom);
                let r = node_radius(node.degree()) * self.camera.zoom;
                if !rect.expand(r + 12.0).contains(screen) {
                    continue;
                }

                let base = folder_color(&node.folder);
                let dimmed =
                    (focus.is_some() && !in_focus) || (focus.is_none() && has_filter && !is_match);
                let fill = if dimmed {
                    base.gamma_multiply(DIM_ALPHA)
                } else {
                    base
                };

                let is_primary = self.hovered == Some(i) || self.selected == Some(i);
                if is_primary {
                    painter.circle_stroke(
                        screen,
                        r + 4.0,
                        Stroke::new(2.2, th.accent().gamma_multiply(0.45)),
                    );
                }

                painter.circle_filled(screen, r, fill);

                if is_primary {
                    painter.circle_stroke(screen, r + 1.0, Stroke::new(1.5, th.accent()));
                } else if is_match {
                    painter.circle_stroke(
                        screen,
                        r + 2.0,
                        Stroke::new(1.5, th.accent().gamma_multiply(0.85)),
                    );
                } else if !dimmed {
                    painter.circle_stroke(screen, r, Stroke::new(0.8, mix(th.bg, fill, 0.55)));
                }

                if self.sim.is_pinned(i) {
                    let pin_alpha = if dimmed { DIM_ALPHA } else { 0.85 };
                    let ring_r = if is_primary { r + 2.8 } else { r + 2.4 };
                    painter.circle_stroke(
                        screen,
                        ring_r,
                        Stroke::new(1.2, th.fg.gamma_multiply(pin_alpha)),
                    );
                    if r >= 4.0 {
                        painter.circle_filled(
                            screen,
                            (r * 0.28).clamp(1.5, 2.8),
                            th.bg.gamma_multiply(pin_alpha),
                        );
                    }
                }
            }
        }

        // 3. Etiquetas inteligentes debajo de cada círculo.
        let label_font = FontId::proportional(11.5);
        for (i, node) in self.graph.nodes.iter().enumerate() {
            if !node_visible(node, self.show_orphans) {
                continue;
            }
            let r_world = node_radius(node.degree());
            let r_screen = r_world * self.camera.zoom;
            let is_match = has_filter && matches_filter(node, &needle);
            let is_primary = self.hovered == Some(i) || self.selected == Some(i);
            let is_neighbor = focus.is_some_and(|_| neighbors.contains(&i));
            let priority = is_primary || is_neighbor || is_match;

            let opacity = if priority {
                1.0
            } else if focus.is_some() || has_filter {
                continue;
            } else if r_screen >= LABEL_THRESHOLD {
                ((r_screen - LABEL_THRESHOLD) / 4.0 + 0.55).clamp(0.55, 1.0)
            } else {
                continue;
            };

            let screen =
                world_to_screen(self.sim.pos[i], center, self.camera.pan, self.camera.zoom);
            if !rect.expand(80.0).contains(screen) {
                continue;
            }

            let text_color = if is_primary {
                th.fg
            } else {
                th.secondary().gamma_multiply(opacity)
            };
            let font = if is_primary {
                medium(12.0)
            } else {
                label_font.clone()
            };
            painter.text(
                pos2(screen.x, screen.y + r_screen + 3.0),
                Align2::CENTER_TOP,
                &node.name,
                font,
                text_color,
            );
        }

        // Tooltip discreto en la esquina inferior izquierda cuando se apunta un nodo.
        if let Some(idx) = self.hovered {
            let n = &self.graph.nodes[idx];
            let incoming_s = n.incoming.to_string();
            let outgoing_s = n.outgoing.to_string();
            let args = [
                ("path", n.path.as_str()),
                ("incoming", incoming_s.as_str()),
                ("outgoing", outgoing_s.as_str()),
            ];
            let info = if self.sim.is_pinned(idx) {
                tf(
                    "{path} · {incoming} entrantes · {outgoing} salientes · fijado (clic derecho para soltar)",
                    &args,
                )
            } else {
                tf(
                    "{path} · {incoming} entrantes · {outgoing} salientes",
                    &args,
                )
            };
            let galley = painter.layout_no_wrap(info, FontId::proportional(11.5), th.fg);
            let pad = vec2(8.0, 4.0);
            let badge = Rect::from_min_size(
                pos2(
                    rect.min.x + 10.0,
                    rect.max.y - galley.size().y - pad.y * 2.0 - 10.0,
                ),
                galley.size() + pad * 2.0,
            );
            painter.rect(
                badge,
                RADIUS,
                surface(th.sidebar()).gamma_multiply(0.92),
                Stroke::new(1.0, th.line()),
                StrokeKind::Inside,
            );
            painter.galley(badge.min + pad, galley, th.fg);
        }
    }
}

// ---------------------------------------------------------------------------
// Pestaña FileGraphTab (contrato pub(super) alineado con GraphTab)
// ---------------------------------------------------------------------------

/// Pestaña del grafo de archivos de una carpeta, analizado en un hilo aparte.
pub(super) struct FileGraphTab {
    root: PathBuf,
    view: Option<FileGraphView>,
    source: Option<LoadSource>,
    loading: Option<Receiver<Result<(LoadedGraph, PinnedPositions), String>>>,
    error: Option<String>,
    /// True una vez lanzada la primera carga al mostrarse la pestaña.
    started: bool,
    /// Los atajos de la vista (como Escape) corren solo si no hay un overlay de Orion encima.
    pub(super) keys: bool,
    pending_toast: Option<String>,
    pending_orchestrate: Option<String>,
}

impl FileGraphTab {
    /// Pestaña lista para cargar `root` la primera vez que se muestre.
    pub(super) fn new(root: PathBuf) -> Self {
        Self {
            root,
            view: None,
            source: None,
            loading: None,
            error: None,
            started: false,
            keys: true,
            pending_toast: None,
            pending_orchestrate: None,
        }
    }

    /// Devuelve la carpeta analizada por esta pestaña.
    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    /// Toma un aviso pendiente (por ejemplo, al copiar el contexto de un nodo).
    pub(super) fn take_toast(&mut self) -> Option<String> {
        self.pending_toast.take()
    }

    /// Toma una solicitud pendiente para abrir el orquestador con contexto de un nodo.
    pub(super) fn take_orchestrate(&mut self) -> Option<String> {
        self.pending_orchestrate.take()
    }

    /// Lanza la carga del grafo en un hilo aparte si no hay una carga en curso.
    /// Con `fresh = false` aprovecha el caché centralizado; con `fresh = true` reanaliza todo.
    fn reload(&mut self, ctx: &egui::Context, fresh: bool) {
        if self.loading.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (root, ctx) = (self.root.clone(), ctx.clone());
        std::thread::spawn(move || {
            let loaded = if fresh {
                crate::file_graph::load_fresh(&root)
            } else {
                crate::file_graph::load_cached(&root)
            };
            let payload = loaded.map(|g| {
                let pinned = crate::file_graph::load_layout(&root);
                (g, pinned)
            });
            let _ = tx.send(payload);
            ctx.request_repaint();
        });
        self.loading = Some(rx);
        self.started = true;
    }

    /// Cada frame: lanza la carga la primera vez que se muestra y recoge resultados pendientes.
    pub(super) fn poll(&mut self, ctx: &egui::Context, shown: bool) {
        if shown && !self.started && self.view.is_none() && self.loading.is_none() {
            self.reload(ctx, false);
        }

        let result = self.loading.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(t("la carga se interrumpió").into())),
        });

        if let Some(result) = result {
            self.loading = None;
            match result {
                Ok((loaded, pinned)) => {
                    self.error = None;
                    self.source = Some(loaded.source);
                    match &mut self.view {
                        Some(view) => view.replace(loaded.graph),
                        None => {
                            self.view = Some(FileGraphView::new_with_pinned(loaded.graph, &pinned))
                        }
                    }
                }
                Err(e) => self.error = Some(e),
            }
        }
    }

    /// Segunda línea de su fila en la barra lateral.
    pub(super) fn detail(&self) -> String {
        match (&self.view, &self.error) {
            (Some(view), _) => summary_text(&view.graph, false),
            (None, Some(_)) => t("No se pudo leer").into(),
            (None, None) => t("Cargando…").into(),
        }
    }

    /// Dibuja la pestaña: error/spinner si corresponde, o barra + inspector + lienzo.
    pub(super) fn ui(&mut self, ui: &mut egui::Ui) {
        let busy = self.loading.is_some();
        let mut retry = false;
        if let Some(e) = &self.error {
            let no_view = self.view.is_none();
            ui.horizontal(|ui| {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    tf(
                        "No pude leer el grafo de archivos: {e}",
                        &[("e", e.as_str())],
                    ),
                );
                if no_view
                    && icon_text_button(ui, Icon::Refresh, t("Reintentar"), !busy).clicked()
                    && !busy
                {
                    retry = true;
                }
            });
        }
        if retry {
            let ctx = ui.ctx().clone();
            self.reload(&ctx, false);
        }

        let Some(view) = &mut self.view else {
            if busy {
                ui.centered_and_justified(|ui| ui.spinner());
            }
            return;
        };

        let reload = view.toolbar(ui, busy, self.source);
        ui.separator();
        let outcome = view.inspector(ui);
        view.canvas(ui, self.keys);

        if let Some(msg) = outcome.toast {
            self.pending_toast = Some(msg);
        }
        if let Some(context) = outcome.orchestrate {
            self.pending_orchestrate = Some(context);
        }
        if reload {
            let ctx = ui.ctx().clone();
            self.reload(&ctx, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_graph::{FileEdge, build_from_sources};

    /// Crea un grafo sintético de `count` nodos repartidos en clusters conectados + nodos sueltos.
    fn synthetic_graph(count: usize) -> FileGraph {
        let mut nodes = Vec::with_capacity(count);
        let mut edges = Vec::new();
        for i in 0..count {
            let cluster = i / 10;
            let folder = format!("pkg_{cluster}");
            let name = format!("file_{i}.rs");
            let path = format!("{folder}/{name}");
            nodes.push(FileNode {
                path,
                name,
                folder,
                ext: "rs".into(),
                incoming: 0,
                outgoing: 0,
            });
        }
        // Enlaza en estrella + anillo los primeros clusters, dejando los últimos nodos desconectados.
        let connected_limit = count.saturating_sub(count / 10).max(2).min(count);
        for cluster_start in (0..connected_limit).step_by(10) {
            let end = (cluster_start + 10).min(connected_limit);
            for i in (cluster_start + 1)..end {
                edges.push(FileEdge {
                    from: cluster_start,
                    to: i,
                });
                if i + 1 < end {
                    edges.push(FileEdge { from: i, to: i + 1 });
                }
            }
        }
        for e in &edges {
            nodes[e.from].outgoing += 1;
            nodes[e.to].incoming += 1;
        }
        FileGraph {
            root: PathBuf::from("/repo"),
            nodes,
            edges,
            truncated: 0,
        }
    }

    #[test]
    fn simulation_converges_and_separates_connected_vs_disconnected() {
        let graph = build_from_sources(
            PathBuf::from("/repo"),
            &[
                ("src/main.rs", "mod a;\nmod b;"),
                ("src/a.rs", "use crate::b;"),
                ("src/b.rs", ""),
                ("docs/uno.md", ""),
                ("docs/dos.md", ""),
                ("docs/tres.md", ""),
            ],
        );
        assert!(!graph.edges.is_empty());

        let mut sim = Simulation::new(&graph);
        let forces = Forces::default();
        for _ in 0..1000 {
            sim.step(&graph, &forces, true, None);
            if sim.sleeping {
                break;
            }
        }

        assert!(
            sim.sleeping,
            "la simulación debería dormir (energía={})",
            sim.energy
        );
        assert!(sim.energy < REST_ENERGY);
        for (p, v) in sim.pos.iter().zip(&sim.vel) {
            assert!(p.x.is_finite() && p.y.is_finite(), "posición no finita");
            assert!(v.x.is_finite() && v.y.is_finite(), "velocidad no finita");
        }

        let avg_connected: f32 = graph
            .edges
            .iter()
            .map(|e| (sim.pos[e.from] - sim.pos[e.to]).length())
            .sum::<f32>()
            / graph.edges.len() as f32;

        let connected_pairs: HashSet<(usize, usize)> = graph
            .edges
            .iter()
            .flat_map(|e| [(e.from, e.to), (e.to, e.from)])
            .collect();
        let mut disc_sum = 0.0_f32;
        let mut disc_n = 0usize;
        for i in 0..graph.nodes.len() {
            for j in (i + 1)..graph.nodes.len() {
                if !connected_pairs.contains(&(i, j)) {
                    disc_sum += (sim.pos[i] - sim.pos[j]).length();
                    disc_n += 1;
                }
            }
        }
        let avg_disconnected = disc_sum / disc_n as f32;
        assert!(
            avg_connected < avg_disconnected,
            "conectados ({avg_connected}) deberían quedar más cerca que desconectados ({avg_disconnected})"
        );
    }

    #[test]
    fn barnes_hut_converges_and_stays_finite_for_large_graph() {
        let graph = synthetic_graph(220);
        assert!(graph.nodes.len() > BARNES_HUT_THRESHOLD);

        let mut sim = Simulation::new(&graph);
        let forces = Forces::default();
        for _ in 0..1200 {
            sim.step(&graph, &forces, true, None);
            if sim.sleeping {
                break;
            }
        }

        assert!(
            sim.sleeping,
            "Barnes-Hut debería estabilizarse y dormir (energía={})",
            sim.energy
        );
        for (p, v) in sim.pos.iter().zip(&sim.vel) {
            assert!(p.x.is_finite() && p.y.is_finite(), "posición no finita");
            assert!(v.x.is_finite() && v.y.is_finite(), "velocidad no finita");
        }

        // Compara distancia media de aristas contra pares alejados entre distintos clusters.
        let avg_edge: f32 = graph
            .edges
            .iter()
            .map(|e| (sim.pos[e.from] - sim.pos[e.to]).length())
            .sum::<f32>()
            / graph.edges.len() as f32;
        let mut far_sum = 0.0_f32;
        let mut far_n = 0usize;
        for i in (0..graph.nodes.len()).step_by(10) {
            for j in ((i + 10)..graph.nodes.len()).step_by(10) {
                far_sum += (sim.pos[i] - sim.pos[j]).length();
                far_n += 1;
            }
        }
        let avg_far = far_sum / far_n as f32;
        assert!(
            avg_edge < avg_far,
            "aristas ({avg_edge}) deberían ser más cortas que distancia entre clusters ({avg_far})"
        );
    }

    #[test]
    fn barnes_hut_handles_coincident_positions_safely() {
        let graph = synthetic_graph(190);
        let mut sim = Simulation::new(&graph);
        // Fuerza a todos los nodos al mismo punto exacto para ejercitar MAX_QUAD_DEPTH.
        sim.pos.fill(Pos2::ZERO);
        sim.wake();
        sim.step(&graph, &Forces::default(), true, None);
        for (p, v) in sim.pos.iter().zip(&sim.vel) {
            assert!(p.x.is_finite() && p.y.is_finite());
            assert!(v.x.is_finite() && v.y.is_finite());
        }
    }

    #[test]
    fn world_and_screen_conversions_are_inverses() {
        let center = pos2(640.0, 360.0);
        let cases = [
            (pos2(0.0, 0.0), vec2(0.0, 0.0), 1.0),
            (pos2(125.5, -83.25), vec2(-42.0, 19.5), 0.35),
            (pos2(-310.0, 420.75), vec2(180.0, -95.0), 2.75),
            (pos2(0.01, -0.02), vec2(0.5, -0.5), MIN_ZOOM),
            (pos2(12.3, 45.6), vec2(-10.0, 20.0), MAX_ZOOM),
        ];
        for (world, pan, zoom) in cases {
            let screen = world_to_screen(world, center, pan, zoom);
            let roundtrip = screen_to_world(screen, center, pan, zoom);
            assert!(
                (roundtrip - world).length() < 1e-3,
                "ida y vuelta falló para {world:?} con zoom {zoom}: {roundtrip:?}"
            );
        }
    }

    #[test]
    fn hit_test_respects_variable_radii_and_hidden_orphans() {
        // Nodo 0: hub con grado 9 (radio ~14.6). Nodo 1: conectado grado 1 (radio ~8.2).
        // Nodo 2: huérfano grado 0 (radio 5.0).
        let graph = FileGraph {
            root: PathBuf::from("/repo"),
            nodes: vec![
                FileNode {
                    path: "hub.rs".into(),
                    name: "hub.rs".into(),
                    folder: String::new(),
                    ext: "rs".into(),
                    incoming: 4,
                    outgoing: 5,
                },
                FileNode {
                    path: "leaf.rs".into(),
                    name: "leaf.rs".into(),
                    folder: String::new(),
                    ext: "rs".into(),
                    incoming: 1,
                    outgoing: 0,
                },
                FileNode {
                    path: "orphan.rs".into(),
                    name: "orphan.rs".into(),
                    folder: String::new(),
                    ext: "rs".into(),
                    incoming: 0,
                    outgoing: 0,
                },
            ],
            edges: vec![FileEdge { from: 0, to: 1 }],
            truncated: 0,
        };
        let positions = vec![pos2(0.0, 0.0), pos2(100.0, 0.0), pos2(200.0, 0.0)];
        let center = pos2(300.0, 200.0);
        let pan = Vec2::ZERO;
        let zoom = 1.0;

        let r_hub = node_radius(graph.nodes[0].degree());
        let r_leaf = node_radius(graph.nodes[1].degree());
        assert!(r_hub > r_leaf + 4.0);

        // A distancia `r_leaf + 2.0`: dentro del hub, pero fuera de la hoja.
        let probe = r_leaf + 2.0;
        let hub_probe = world_to_screen(pos2(probe, 0.0), center, pan, zoom);
        let leaf_probe = world_to_screen(pos2(100.0 + probe, 0.0), center, pan, zoom);
        assert_eq!(
            hit_test(hub_probe, center, pan, zoom, &graph, &positions, true),
            Some(0)
        );
        assert_eq!(
            hit_test(leaf_probe, center, pan, zoom, &graph, &positions, true),
            None
        );

        // Huérfano: visible con `show_orphans = true`, ignorado con `show_orphans = false`.
        let orphan_screen = world_to_screen(pos2(200.0, 0.0), center, pan, zoom);
        assert_eq!(
            hit_test(orphan_screen, center, pan, zoom, &graph, &positions, true),
            Some(2)
        );
        assert_eq!(
            hit_test(orphan_screen, center, pan, zoom, &graph, &positions, false),
            None
        );
    }

    #[test]
    fn tab_detail_and_native_path_match_contract() {
        let mut tab = FileGraphTab::new(PathBuf::from("/proyecto"));
        assert_eq!(tab.root(), Path::new("/proyecto"));
        assert_eq!(tab.detail(), "Cargando…");

        tab.error = Some("sin permisos".into());
        assert_eq!(tab.detail(), "No se pudo leer");

        let graph = build_from_sources(
            PathBuf::from("/proyecto"),
            &[("src/main.rs", "mod a;"), ("src/a.rs", "")],
        );
        tab.view = Some(FileGraphView::new(graph));
        assert_eq!(tab.detail(), "2 archivos · 1 vínculos");

        assert_eq!(
            native_path(Path::new("/proyecto"), "src/app/file_graph.rs"),
            PathBuf::from("/proyecto")
                .join("src")
                .join("app")
                .join("file_graph.rs")
        );
    }

    #[test]
    fn summary_tooltip_formats_load_source_and_truncation() {
        let mut graph = build_from_sources(
            PathBuf::from("/proyecto"),
            &[("src/main.rs", "mod a;"), ("src/a.rs", "")],
        );

        assert_eq!(summary_tooltip(&graph, None), None);
        assert_eq!(
            summary_tooltip(&graph, Some(LoadSource::CacheHit)),
            Some("Cargado desde caché (sin cambios)".into())
        );
        assert_eq!(
            summary_tooltip(
                &graph,
                Some(LoadSource::Incremental {
                    reparsed: 3,
                    reused: 17,
                })
            ),
            Some("Actualización incremental: 3 reanalizados, 17 reutilizados".into())
        );
        assert_eq!(
            summary_tooltip(&graph, Some(LoadSource::FullBuild)),
            Some("Análisis completo (caché actualizado)".into())
        );

        graph.truncated = 5;
        assert_eq!(
            summary_tooltip(&graph, None),
            Some("Se mostraron los primeros 2 archivos (5 omitidos por el tope).".into())
        );
        assert_eq!(
            summary_tooltip(&graph, Some(LoadSource::CacheHit)),
            Some(
                "Cargado desde caché (sin cambios)\nSe mostraron los primeros 2 archivos (5 omitidos por el tope)."
                    .into()
            )
        );
    }

    #[test]
    fn barnes_hut_and_simulation_handle_single_node_safely() {
        let graph = build_from_sources(PathBuf::from("/repo"), &[("src/only.rs", "")]);
        let mut sim = Simulation::new(&graph);
        let tree = QuadTree::build(&sim.pos, &[0]);
        let force = tree.repel(0, 0, &sim.pos, Forces::default().repel_force);
        assert_eq!(force, Vec2::ZERO);

        sim.step(&graph, &Forces::default(), true, None);
        assert!(sim.sleeping);
        assert!(sim.pos[0].x.is_finite() && sim.pos[0].y.is_finite());
        assert!(sim.vel[0].x.is_finite() && sim.vel[0].y.is_finite());
    }

    #[test]
    fn camera_zoom_at_keeps_cursor_anchor_fixed_and_fit_frames_nodes() {
        let center = pos2(500.0, 300.0);
        let cursor = pos2(680.0, 210.0);
        let mut cam = Camera {
            pan: vec2(-30.0, 15.0),
            zoom: 1.0,
        };
        let before_world = screen_to_world(cursor, center, cam.pan, cam.zoom);
        cam.zoom_at(cursor, center, 1.75);
        let after_screen = world_to_screen(before_world, center, cam.pan, cam.zoom);
        assert!((after_screen - cursor).length() < 1e-3);

        // Valores inválidos no alteran la cámara ni introducen NaN.
        let snapshot = cam;
        cam.zoom_at(cursor, center, f32::NAN);
        cam.zoom_at(cursor, center, -1.0);
        assert_eq!(cam, snapshot);

        let graph = build_from_sources(PathBuf::from("/repo"), &[("a.rs", "mod b;"), ("b.rs", "")]);
        let positions = vec![pos2(-200.0, -100.0), pos2(200.0, 100.0)];
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        cam.fit(&positions, &graph, true, canvas);
        assert!(cam.zoom >= MIN_ZOOM && cam.zoom <= 1.5);
        for &p in &positions {
            let s = world_to_screen(p, canvas.center(), cam.pan, cam.zoom);
            assert!(canvas.contains(s), "nodo fuera del lienzo tras fit: {s:?}");
        }
    }

    #[test]
    fn simulation_wakes_and_view_replace_preserves_selection() {
        let g1 = build_from_sources(
            PathBuf::from("/repo"),
            &[("src/main.rs", "mod a;"), ("src/a.rs", "")],
        );
        let a_idx = g1
            .nodes
            .iter()
            .position(|n| n.path == "src/a.rs")
            .expect("falta src/a.rs");
        let mut view = FileGraphView::new(g1);
        view.selected = Some(a_idx);

        for _ in 0..1000 {
            view.sim.step(&view.graph, &view.forces, true, None);
            if view.sim.sleeping {
                break;
            }
        }
        assert!(view.sim.sleeping);

        view.sim.wake_drag();
        assert!(!view.sim.sleeping);
        view.sim.sleeping = true;
        view.sim.wake();
        assert!(!view.sim.sleeping);
        assert!((view.sim.alpha - 1.0).abs() < f32::EPSILON);

        let g2 = build_from_sources(
            PathBuf::from("/repo"),
            &[
                ("README.md", ""),
                ("src/main.rs", "mod a;"),
                ("src/a.rs", ""),
            ],
        );
        view.replace(g2);
        let sel = view
            .selected
            .expect("debería conservar la selección por ruta");
        assert_eq!(view.graph.nodes[sel].path, "src/a.rs");
        assert!(view.needs_fit);
        assert!(!view.sim.sleeping);
    }

    #[test]
    fn pinned_node_stays_fixed_and_pulls_neighbors_to_rest() {
        let graph = build_from_sources(
            PathBuf::from("/repo"),
            &[
                ("src/main.rs", "mod a;\nmod c;"),
                ("src/a.rs", "mod b;"),
                ("src/b.rs", ""),
                ("src/c.rs", ""),
                ("docs/orphan.md", ""),
            ],
        );
        let main_idx = graph
            .nodes
            .iter()
            .position(|n| n.path == "src/main.rs")
            .unwrap();
        let a_idx = graph
            .nodes
            .iter()
            .position(|n| n.path == "src/a.rs")
            .unwrap();
        let c_idx = graph
            .nodes
            .iter()
            .position(|n| n.path == "src/c.rs")
            .unwrap();

        let mut sim = Simulation::new(&graph);
        let forces = Forces::default();
        for _ in 0..1000 {
            sim.step(&graph, &forces, true, None);
            if sim.sleeping {
                break;
            }
        }
        assert!(sim.sleeping);

        let target = pos2(450.0, -300.0);
        let before_a = (sim.pos[a_idx] - target).length();
        let before_c = (sim.pos[c_idx] - target).length();

        sim.pin(main_idx, target);
        assert!(sim.is_pinned(main_idx));
        assert!(sim.has_pinned());
        assert!(!sim.sleeping);

        for _ in 0..1200 {
            sim.step(&graph, &forces, true, None);
            assert_eq!(sim.pos[main_idx], target);
            assert_eq!(sim.vel[main_idx], Vec2::ZERO);
            if sim.sleeping {
                break;
            }
        }

        assert!(
            sim.sleeping,
            "la simulación debería volver a dormir alrededor del nodo fijado (energía={})",
            sim.energy
        );
        for (p, v) in sim.pos.iter().zip(&sim.vel) {
            assert!(p.x.is_finite() && p.y.is_finite(), "posición no finita");
            assert!(v.x.is_finite() && v.y.is_finite(), "velocidad no finita");
        }
        let after_a = (sim.pos[a_idx] - target).length();
        let after_c = (sim.pos[c_idx] - target).length();
        assert!(
            after_a < before_a * 0.5,
            "a.rs debería seguir al nodo fijado (antes={before_a}, después={after_a})"
        );
        assert!(
            after_c < before_c * 0.5,
            "c.rs debería seguir al nodo fijado (antes={before_c}, después={after_c})"
        );
    }

    #[test]
    fn pinned_node_works_with_barnes_hut_large_graph() {
        let graph = synthetic_graph(220);
        assert!(graph.nodes.len() > BARNES_HUT_THRESHOLD);

        let mut sim = Simulation::new(&graph);
        let forces = Forces::default();
        for _ in 0..1200 {
            sim.step(&graph, &forces, true, None);
            if sim.sleeping {
                break;
            }
        }
        assert!(sim.sleeping);

        // El nodo 0 es el centro del primer cluster, conectado a los nodos 1..10.
        let target = pos2(800.0, 600.0);
        let before_avg: f32 = (1..10).map(|i| (sim.pos[i] - target).length()).sum::<f32>() / 9.0;

        sim.pin(0, target);
        for _ in 0..1500 {
            sim.step(&graph, &forces, true, None);
            assert_eq!(sim.pos[0], target);
            assert_eq!(sim.vel[0], Vec2::ZERO);
            if sim.sleeping {
                break;
            }
        }

        assert!(
            sim.sleeping,
            "Barnes-Hut debería dormir tras fijar un nodo (energía={})",
            sim.energy
        );
        for (p, v) in sim.pos.iter().zip(&sim.vel) {
            assert!(p.x.is_finite() && p.y.is_finite(), "posición no finita");
            assert!(v.x.is_finite() && v.y.is_finite(), "velocidad no finita");
        }

        let after_avg: f32 = (1..10).map(|i| (sim.pos[i] - target).length()).sum::<f32>() / 9.0;
        assert!(
            after_avg < before_avg * 0.5,
            "vecinos en Barnes-Hut deberían seguir al nodo fijado (antes={before_avg}, después={after_avg})"
        );
    }

    #[test]
    fn unpin_and_unpin_all_release_nodes_and_wake_simulation() {
        let graph = build_from_sources(
            PathBuf::from("/repo"),
            &[
                ("src/main.rs", "mod a;"),
                ("src/a.rs", ""),
                ("src/b.rs", ""),
            ],
        );
        let main_idx = graph
            .nodes
            .iter()
            .position(|n| n.path == "src/main.rs")
            .unwrap();
        let b_idx = graph
            .nodes
            .iter()
            .position(|n| n.path == "src/b.rs")
            .unwrap();

        let mut sim = Simulation::new(&graph);
        let forces = Forces::default();
        let p_main = pos2(400.0, 0.0);
        let p_b = pos2(-400.0, 0.0);
        sim.pin(main_idx, p_main);
        sim.pin(b_idx, p_b);

        for _ in 0..1200 {
            sim.step(&graph, &forces, true, None);
            if sim.sleeping {
                break;
            }
        }
        assert!(sim.sleeping);

        // Soltar solo `main` debe despertar la simulación y moverlo, manteniendo `b` fijo.
        sim.unpin(main_idx);
        assert!(!sim.is_pinned(main_idx));
        assert!(sim.is_pinned(b_idx));
        assert!(sim.has_pinned());
        assert!(!sim.sleeping);

        for _ in 0..30 {
            sim.step(&graph, &forces, true, None);
        }
        assert!(
            (sim.pos[main_idx] - p_main).length() > 1.0,
            "el nodo liberado debería responder a las fuerzas"
        );
        assert_eq!(sim.pos[b_idx], p_b);
        assert_eq!(sim.vel[b_idx], Vec2::ZERO);

        for _ in 0..1200 {
            sim.step(&graph, &forces, true, None);
            if sim.sleeping {
                break;
            }
        }
        assert!(sim.sleeping);

        // Soltar todos libera `b` y vuelve a despertar la simulación.
        sim.unpin_all();
        assert!(!sim.has_pinned());
        assert!(!sim.is_pinned(b_idx));
        assert!(!sim.sleeping);

        for _ in 0..30 {
            sim.step(&graph, &forces, true, None);
        }
        assert!(
            (sim.pos[b_idx] - p_b).length() > 1.0,
            "b.rs debería moverse tras unpin_all"
        );

        // Reemplazar por un grafo más chico mantiene el estado de fijados consistente y en rango.
        let mut view = FileGraphView::new(graph);
        view.sim.pin(2, pos2(100.0, 100.0));
        assert!(view.sim.has_pinned());
        let smaller = build_from_sources(PathBuf::from("/repo"), &[("src/only.rs", "")]);
        view.replace(smaller);
        assert!(!view.sim.has_pinned());
        assert!(!view.sim.is_pinned(2));
    }

    #[test]
    fn saved_pinned_positions_restore_on_open_and_survive_replace() {
        let g1 = build_from_sources(
            PathBuf::from("/repo"),
            &[
                ("src/main.rs", "mod a;"),
                ("src/a.rs", ""),
                ("src/obsolete.rs", ""),
            ],
        );
        let mut saved = PinnedPositions::new();
        saved.insert("src/main.rs".into(), [250.0, -125.0]);
        saved.insert("src/obsolete.rs".into(), [-80.0, 90.0]);
        saved.insert("src/deleted.rs".into(), [10.0, 20.0]);

        let mut view = FileGraphView::new_with_pinned(g1, &saved);
        let main_idx = view
            .graph
            .nodes
            .iter()
            .position(|n| n.path == "src/main.rs")
            .unwrap();
        let a_idx = view
            .graph
            .nodes
            .iter()
            .position(|n| n.path == "src/a.rs")
            .unwrap();
        let obs_idx = view
            .graph
            .nodes
            .iter()
            .position(|n| n.path == "src/obsolete.rs")
            .unwrap();

        assert!(view.sim.is_pinned(main_idx));
        assert_eq!(view.sim.pos[main_idx], pos2(250.0, -125.0));
        assert!(view.sim.is_pinned(obs_idx));
        assert_eq!(view.sim.pos[obs_idx], pos2(-80.0, 90.0));
        assert!(!view.sim.is_pinned(a_idx));

        // Al recargar sin `src/obsolete.rs`, `src/main.rs` conserva su posición y el borrado cae.
        let g2 = build_from_sources(
            PathBuf::from("/repo"),
            &[
                ("README.md", ""),
                ("src/main.rs", "mod a;"),
                ("src/a.rs", ""),
            ],
        );
        view.replace(g2);

        let new_main = view
            .graph
            .nodes
            .iter()
            .position(|n| n.path == "src/main.rs")
            .unwrap();
        assert!(view.sim.is_pinned(new_main));
        assert_eq!(view.sim.pos[new_main], pos2(250.0, -125.0));

        let exported = view.sim.pinned_positions(&view.graph);
        assert_eq!(exported.len(), 1);
        assert_eq!(exported.get("src/main.rs"), Some(&[250.0, -125.0]));
    }
}
