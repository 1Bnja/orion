//! Los paneles de la pestaña Grafo: a la izquierda las refs del repo (ramas, tags, stashes y
//! worktrees) y a la derecha el detalle del commit elegido, o del WIP, con el diff de un archivo.

use super::chrome::{
    Icon, draw_icon, draw_logo, icon_button, icon_text_button, label, medium, section_header,
    selectable_row,
};
use super::graph::{GraphView, Prefs, date_utc};
use super::graph_actions::{Actions, Target, open_file};
use super::motion;
use crate::colors::{surface, theme};
use crate::git_graph::{self, Commit, Details, FileChange, RefItem, Refs};
use crate::git_ops;
use crate::i18n::{t, tf};
use crate::logo::Logo;
use eframe::egui::{self, FontId, RichText, Sense, pos2, vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

/// En el caché de diffs, el "commit" de lo que falta preparar (ningún hash es vacío)...
const WIP: &str = "";
/// ...y el de lo ya preparado.
const STAGED: &str = "+";

fn is_wip(id: &str) -> bool {
    id == WIP || id == STAGED
}

/// En los cachés, una comparación va como «desde..hasta» (ningún hash tiene dos puntos).
fn compare_key(from: &str, to: &str) -> String {
    format!("{from}..{to}")
}

/// Si la rama local `name` es de un agente, con qué logo se muestra: la de un plan en curso, el
/// de su ejecutor; `claude/…` (Claude Code) y `codex/…`, el suyo; otra `orion/…` (de un plan ya
/// terminado o de un agente abierto en un worktree), el genérico. `None` = es tuya.
fn agent_logo(name: &str, plans: &HashMap<String, Logo>) -> Option<Logo> {
    if let Some(&logo) = plans.get(name) {
        return Some(logo);
    }
    let prefix = name.split_once('/')?.0;
    match prefix {
        "claude" => Some(Logo::Claude),
        "codex" => Some(Logo::Codex),
        "orion" => Some(Logo::Generic),
        _ => None,
    }
}

/// Un diff partido en líneas, y si se recortó por largo.
#[derive(Default)]
struct Diff {
    lines: Vec<String>,
    cut: bool,
}

impl Diff {
    fn new(text: &str) -> Self {
        let mut all = text.split_terminator('\n');
        let lines = all.by_ref().take(git_ops::MAX_DIFF_LINES);
        let lines = lines.map(String::from).collect();
        Self {
            lines,
            cut: all.next().is_some(),
        }
    }
}

/// Cómo se pinta una línea de un diff.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum LineKind {
    Added,
    Removed,
    Hunk,
    Plain,
}

/// Clasifica una línea de `git diff`. Las cabeceras `+++ `/`--- ` van sin color.
/// ponytail: mira solo la línea, así que una línea quitada que empiece con `-- ` (o una
/// agregada con `++ `) se lee como cabecera; si molesta, recordar si ya pasó el primer `@@`.
pub(super) fn line_kind(line: &str) -> LineKind {
    if line.starts_with("+++ ") || line.starts_with("--- ") {
        LineKind::Plain
    } else if line.starts_with('+') {
        LineKind::Added
    } else if line.starts_with('-') {
        LineKind::Removed
    } else if line.starts_with("@@") {
        LineKind::Hunk
    } else {
        LineKind::Plain
    }
}

fn short(hash: &str) -> &str {
    &hash[..hash.len().min(8)]
}

/// Lo mínimo que se deja a la lista de commits: los paneles nunca se lo quitan.
const LIST_MIN: f32 = 320.0;
/// Anchos mínimo y máximo de los paneles de refs y de detalle.
const LEFT_MIN: f32 = 120.0;
const LEFT_MAX: f32 = 420.0;
const RIGHT_MIN: f32 = 240.0;
const RIGHT_MAX: f32 = 900.0;

/// El marco de los paneles laterales: el mismo gris de la barra lateral, con aire adentro.
fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(surface(theme().sidebar()))
        .inner_margin(egui::Margin {
            left: 8,
            right: 8,
            top: 6,
            bottom: 6,
        })
}

/// El ícono de un archivo según cómo cambió.
pub(super) fn change_icon(file: &FileChange, wip: bool) -> Icon {
    match (file.added, file.removed) {
        (Some(0), Some(removed)) if removed > 0 => Icon::FileMinus,
        (Some(added), Some(0)) if added > 0 => Icon::FilePlus,
        // En el WIP, sin líneas es un archivo nuevo; en un commit, un binario.
        (None, None) if wip => Icon::FilePlus,
        _ => Icon::FileDiff,
    }
}

/// Lo que devuelve un hilo de git.
enum Reply {
    Details(String, Result<Details, String>),
    Diff((String, String), Result<Diff, String>),
}

/// El estado de los dos paneles. Detalles y diffs se piden a git en hilos y se guardan:
/// un commit no cambia, así que no se vuelven a pedir (los del WIP sí, al recargar).
pub(super) struct Panels {
    repo: PathBuf,
    pub(super) refs: Refs,
    wip: Vec<FileChange>,
    /// El panel derecho muestra el WIP (mientras no haya un commit elegido).
    wip_open: bool,
    /// Qué secciones del panel izquierdo están abiertas (ramas, remotas, tags, stashes,
    /// worktrees).
    pub(super) sections: [bool; 5],
    /// Si la sección «Agentes» está abierta (va aparte de `sections`, que se guarda con 5).
    pub(super) agents_open: bool,
    /// Las ramas de los planes del orquestador en curso en este repo, con el logo de su
    /// ejecutor. Las pone la ventana en cada frame.
    pub(super) plan_branches: HashMap<String, Logo>,
    /// Se pidió ver en el orquestador la tarjeta de esta rama.
    pub(super) open_plan: Option<String>,
    /// Anchos actuales de los dos paneles.
    pub(super) left_w: f32,
    pub(super) right_w: f32,
    /// Aviso del último clic (ej. el commit no está cargado).
    notice: Option<String>,
    /// El archivo cuyo diff se ve: (commit o `WIP`, ruta).
    file: Option<(String, String)>,
    /// `None` = pedido y en camino.
    details: HashMap<String, Option<Result<Details, String>>>,
    diffs: HashMap<(String, String), Option<Result<Diff, String>>>,
    tx: Sender<Reply>,
    rx: Receiver<Reply>,
}

impl Panels {
    pub(super) fn new(repo: PathBuf, prefs: &Prefs) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            repo,
            refs: Refs::default(),
            wip: Vec::new(),
            wip_open: false,
            sections: prefs.sections,
            agents_open: prefs.agents_open,
            plan_branches: HashMap::new(),
            open_plan: None,
            left_w: prefs.left_w,
            right_w: prefs.right_w,
            notice: None,
            file: None,
            details: HashMap::new(),
            diffs: HashMap::new(),
            tx,
            rx,
        }
    }

    /// Cambia el WIP por uno recién leído: sus diffs guardados ya no valen.
    pub(super) fn set_wip(&mut self, wip: Vec<FileChange>) {
        self.diffs.retain(|(id, _), _| !is_wip(id));
        self.wip_open &= !wip.is_empty();
        self.wip = wip;
    }

    /// Recoge lo que trajeron los hilos.
    pub(super) fn poll(&mut self) {
        while let Ok(reply) = self.rx.try_recv() {
            match reply {
                Reply::Details(id, details) => {
                    self.details.insert(id, Some(details));
                }
                // Si se borró mientras tanto (el WIP cambió), la respuesta ya es vieja.
                Reply::Diff(key, diff) => {
                    if let Some(slot) = self.diffs.get_mut(&key) {
                        *slot = Some(diff);
                    }
                }
            }
        }
    }

    fn fetch_details(&mut self, ctx: &egui::Context, id: &str) {
        if self.details.contains_key(id) {
            return;
        }
        self.details.insert(id.to_string(), None);
        let (tx, ctx, repo, id) = (
            self.tx.clone(),
            ctx.clone(),
            self.repo.clone(),
            id.to_string(),
        );
        std::thread::spawn(move || {
            let details = match id.split_once("..") {
                Some((from, to)) => git_graph::compare(&repo, from, to),
                None => git_graph::details(&repo, &id),
            };
            let _ = tx.send(Reply::Details(id, details));
            ctx.request_repaint();
        });
    }

    fn fetch_diff(&mut self, ctx: &egui::Context, key: &(String, String)) {
        if self.diffs.contains_key(key) {
            return;
        }
        self.diffs.insert(key.clone(), None);
        let (tx, ctx, repo, key) = (self.tx.clone(), ctx.clone(), self.repo.clone(), key.clone());
        std::thread::spawn(move || {
            let (id, path) = &key;
            let diff = if is_wip(id) {
                git_ops::wip_diff(&repo, path, id == STAGED)
            } else if let Some((from, to)) = id.split_once("..") {
                git_graph::compare_diff(&repo, from, to, path)
            } else {
                git_graph::diff(&repo, id, path)
            };
            // Se parte en líneas aquí, en el hilo, y una sola vez.
            let diff = diff.map(|text| Diff::new(&text));
            let _ = tx.send(Reply::Diff(key, diff));
            ctx.request_repaint();
        });
    }

    /// Elige el commit `hash` y lleva la lista hasta él; si no está cargado, lo avisa.
    fn select(&mut self, view: &mut GraphView, hash: &str) {
        view.compare = None;
        view.reveal(hash);
        match view.graph.commits.iter().position(|c| c.id == hash) {
            Some(i) => {
                view.selected = Some(i);
                view.scroll_to = Some(i);
                self.notice = None;
            }
            None => {
                self.notice = Some(tf(
                    "El commit {hash} no está cargado: prueba «Cargar más» o «Todas las ramas».",
                    &[("hash", short(hash))],
                ));
            }
        }
    }

    /// El panel de refs. `branch` = la rama filtrada. Devuelve `Some(nueva)` si se pidió
    /// cambiar el filtro (`Some(None)` = todas las ramas).
    pub(super) fn left(
        &mut self,
        ui: &mut egui::Ui,
        view: &mut GraphView,
        branch: Option<&str>,
        actions: &mut Actions,
    ) -> Option<Option<String>> {
        let (mut change, mut clicked, mut compare) = (None, None, None);
        // La punta de la rama actual, para «Comparar con la rama actual» (sin rama, no se ofrece).
        let head = (self.refs.local.iter())
            .find(|item| item.current)
            .map(|item| (item.name.clone(), item.target.clone()));
        // El panel cede ante la lista y, con un commit o el WIP abierto, también ante el
        // detalle: se achica hasta su mínimo y, si ni así cabe, se oculta. El detalle solo
        // flota cuando ni la lista y él juntos caben.
        // ponytail: oculto, se pierde también «Todas las ramas» del filtro; vuelve al cerrar el
        // detalle (Esc o clic en el commit) o al agrandar la ventana.
        let avail = ui.available_width();
        let detail = view.selected.is_some() || view.compare.is_some() || self.wip_open;
        let mut max = (avail - LIST_MIN).min(LEFT_MAX);
        if detail && avail >= LIST_MIN + RIGHT_MIN {
            max = max.min(avail - LIST_MIN - RIGHT_MIN);
        }
        if max < LEFT_MIN {
            return None;
        }
        let panel = egui::Panel::left("grafo-refs")
            .resizable(true)
            .default_size(self.left_w.min(max))
            .size_range(LEFT_MIN..=max)
            .frame(panel_frame())
            .show_separator_line(false)
            .show(ui, |ui| {
                // Un nombre largo se corta con "…" (el completo va en el tooltip).
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.spacing_mut().item_spacing.y = 1.0;
                if let Some(branch) = branch {
                    ui.add_space(2.0);
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
                    label(
                        ui.painter(),
                        rect,
                        tf("Solo {branch}", &[("branch", branch)]),
                        medium(12.5),
                        theme().fg,
                    );
                    if icon_text_button(ui, Icon::GitBranch, t("Todas las ramas"), true).clicked() {
                        change = Some(None);
                    }
                    ui.separator();
                }
                // Las ramas de los agentes van en su propia sección, para no mezclarse con las tuyas.
                let plans = &self.plan_branches;
                let (agents, mine): (Vec<&RefItem>, Vec<&RefItem>) = (self.refs.local.iter())
                    .partition(|item| agent_logo(&item.name, plans).is_some());
                // El último valor: qué casilla de `sections` la abre (`None` = `agents_open`).
                let sections: [(&str, Vec<&RefItem>, Icon, Option<usize>); 6] = [
                    ("Ramas", mine, Icon::GitBranch, Some(0)),
                    ("Agentes", agents, Icon::Terminal, None),
                    (
                        "Remotas",
                        self.refs.remote.iter().collect(),
                        Icon::Cloud,
                        Some(1),
                    ),
                    ("Tags", self.refs.tags.iter().collect(), Icon::Tag, Some(2)),
                    (
                        "Stashes",
                        self.refs.stashes.iter().collect(),
                        Icon::Archive,
                        Some(3),
                    ),
                    (
                        "Worktrees",
                        self.refs.worktrees.iter().collect(),
                        Icon::Folder,
                        Some(4),
                    ),
                ];
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        for (title, items, icon, slot) in sections {
                            let open = slot.map_or(self.agents_open, |i| self.sections[i]);
                            // Sin ramas de agentes, la sección no se muestra.
                            if title == "Agentes" && items.is_empty() {
                                continue;
                            }
                            let id = ui.scope_id().with(("sección", title));
                            let shown = motion::openness(ui.ctx(), id, open);
                            if section_header(ui, icon, t(title), items.len(), shown) {
                                match slot {
                                    Some(i) => self.sections[i] = !open,
                                    None => self.agents_open = !open,
                                }
                            }
                            motion::reveal(ui, id, shown, |ui| {
                                // Las ramas de agentes son locales: se tratan como «Ramas».
                                let local = matches!(title, "Ramas" | "Agentes");
                                let branches = local || title == "Remotas";
                                let merged = actions.merged_count(plans);
                                if title == "Ramas" && merged > 0 {
                                    let text = tf(
                                        "Borrar fusionadas ({merged})",
                                        &[("merged", &merged.to_string())],
                                    );
                                    if icon_text_button(ui, Icon::Trash, &text, true)
                                        .on_hover_text(t("Borrar ramas ya fusionadas…"))
                                        .clicked()
                                    {
                                        actions.ask_delete_merged(plans);
                                    }
                                }
                                for &item in &items {
                                    // De un worktree basta la carpeta; la ruta va en el tooltip.
                                    let name = match title {
                                        "Worktrees" => Path::new(&item.name)
                                            .file_name()
                                            .map_or(item.name.clone(), |n| {
                                                n.to_string_lossy().into_owned()
                                            }),
                                        _ => item.name.clone(),
                                    };
                                    let (rect, response) = selectable_row(ui, 24.0, false);
                                    let mut x = rect.min.x + 6.0;
                                    let logo = (title == "Agentes")
                                        .then(|| agent_logo(&item.name, plans))
                                        .flatten();
                                    if item.current {
                                        draw_icon(
                                            ui,
                                            Icon::Check,
                                            pos2(x + 7.0, rect.center().y),
                                            theme().accent(),
                                        );
                                    } else if let Some(logo) = logo {
                                        let left = pos2(x, rect.center().y);
                                        draw_logo(ui, logo, left, theme().secondary());
                                    }
                                    x += 18.0;
                                    // Junto a una rama local, cuánto va adelante y atrás de su upstream.
                                    let mut end = rect.max.x - 6.0;
                                    // De un plan en curso: un botón lleva a su tarjeta en el orquestador.
                                    let in_plan =
                                        title == "Agentes" && plans.contains_key(&item.name);
                                    if in_plan {
                                        let button = egui::Rect::from_center_size(
                                            pos2(end - 9.0, rect.center().y),
                                            vec2(18.0, 18.0),
                                        );
                                        let id = egui::Id::unique(("grafo-plan", &item.name));
                                        if icon_button(ui, button, id, Icon::ExternalLink)
                                            .on_hover_text(t("Ver su tarjeta en el orquestador"))
                                            .clicked()
                                        {
                                            self.open_plan = Some(item.name.clone());
                                        }
                                        end -= 22.0;
                                    }
                                    let track = local
                                        .then(|| actions.tracking(&item.name))
                                        .flatten()
                                        .filter(|&(ahead, behind)| ahead + behind > 0);
                                    if let Some((ahead, behind)) = track {
                                        let text = [(ahead, '↑'), (behind, '↓')]
                                            .iter()
                                            .filter(|(n, _)| *n > 0)
                                            .map(|(n, arrow)| format!("{arrow}{n}"))
                                            .collect::<Vec<_>>()
                                            .join(" ");
                                        let drawn = ui.painter().text(
                                            pos2(end, rect.center().y),
                                            egui::Align2::RIGHT_CENTER,
                                            text,
                                            FontId::proportional(11.5),
                                            theme().muted(),
                                        );
                                        end = drawn.min.x - 6.0;
                                    }
                                    // Ya fusionada: atenuada y con el ícono de merge.
                                    let merged = local && actions.is_merged(&item.name);
                                    if merged {
                                        let center = pos2(end - 8.0, rect.center().y);
                                        draw_icon(ui, Icon::GitMerge, center, theme().muted());
                                        end -= 22.0;
                                    }
                                    let text_rect = egui::Rect::from_min_max(
                                        pos2(x, rect.min.y),
                                        pos2(end, rect.max.y),
                                    );
                                    let (font, color) = if item.current {
                                        (medium(13.0), theme().fg)
                                    } else if merged {
                                        (FontId::proportional(13.0), theme().muted())
                                    } else {
                                        (FontId::proportional(13.0), theme().secondary())
                                    };
                                    label(ui.painter(), text_rect, name, font, color);
                                    let mut hover =
                                        format!("{}\n{}", item.name, short(&item.target));
                                    if in_plan {
                                        hover += t("\nDe un plan del orquestador en curso");
                                    }
                                    if merged {
                                        hover += t("\nYa fusionada en la rama actual");
                                    }
                                    let response = response.on_hover_text(hover);
                                    if response.clicked() {
                                        clicked = Some(item.target.clone());
                                    }
                                    let target = match title {
                                        "Ramas" | "Agentes" => {
                                            Some(Target::Local(item.name.clone()))
                                        }
                                        "Remotas" => Some(Target::Remote(item.name.clone())),
                                        "Tags" => Some(Target::Tag(item.name.clone())),
                                        "Stashes" => Some(Target::Stash(
                                            item.name.clone(),
                                            item.target.clone(),
                                        )),
                                        _ => Some(Target::Worktree(PathBuf::from(&item.name))),
                                    };
                                    if response.double_clicked() {
                                        if branches {
                                            actions.checkout(ui.ctx(), &item.name);
                                        } else if title == "Tags" {
                                            actions.ask_checkout(&item.target);
                                        }
                                    }
                                    response.context_menu(|ui| {
                                        if branches {
                                            let only = icon_text_button(
                                                ui,
                                                Icon::GitBranch,
                                                t("Solo esta rama"),
                                                true,
                                            );
                                            if only.clicked() {
                                                change = Some(Some(item.name.clone()));
                                                ui.close();
                                            }
                                            if let Some((current, tip)) = &head
                                                && *tip != item.target
                                                && icon_text_button(
                                                    ui,
                                                    Icon::FileDiff,
                                                    t("Comparar con la rama actual"),
                                                    true,
                                                )
                                                .on_hover_text(tf(
                                                    "Lo que cambia de {current} a {to}",
                                                    &[("current", current), ("to", &item.name)],
                                                ))
                                                .clicked()
                                            {
                                                compare = Some((tip.clone(), item.target.clone()));
                                                ui.close();
                                            }
                                            if in_plan
                                                && icon_text_button(
                                                    ui,
                                                    Icon::ExternalLink,
                                                    t("Ver en el orquestador"),
                                                    true,
                                                )
                                                .clicked()
                                            {
                                                self.open_plan = Some(item.name.clone());
                                                ui.close();
                                            }
                                            ui.separator();
                                        }
                                        if let Some(target) = &target {
                                            actions.ref_menu(ui, target);
                                        }
                                    });
                                }
                                if items.is_empty() {
                                    let (rect, _) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 22.0),
                                        Sense::hover(),
                                    );
                                    label(
                                        ui.painter(),
                                        rect.shrink2(vec2(24.0, 0.0)),
                                        t("Vacío"),
                                        FontId::proportional(12.0),
                                        theme().muted(),
                                    );
                                }
                            });
                        }
                    });
            });
        // Lo que eligió la persona se recuerda; lo que impuso una ventana chica, no.
        if self.left_w <= max {
            self.left_w = panel.response.rect.width();
        }
        if let Some(hash) = clicked {
            self.select(view, &hash);
        }
        if let Some((from, to)) = compare {
            // Si la punta está cargada, queda elegida en la lista; el detalle muestra el diff.
            view.reveal(&to);
            view.selected = view.graph.commits.iter().position(|c| c.id == to);
            view.compare = Some((from, to));
            self.wip_open = false;
            self.notice = None;
        }
        change
    }

    /// El panel del commit elegido o del WIP; si no hay ninguno, no se dibuja.
    pub(super) fn right(&mut self, ui: &mut egui::Ui, view: &mut GraphView, actions: &mut Actions) {
        let compare = view.compare.clone();
        if view.selected.is_some() || compare.is_some() {
            self.wip_open = false;
        }
        // Comparando, el detalle es el de la comparación y no el del commit elegido.
        let commit = (view.selected)
            .and_then(|i| view.graph.commits.get(i))
            .filter(|_| compare.is_none())
            .cloned();
        if commit.is_none() && compare.is_none() && !self.wip_open {
            return;
        }
        let ctx = ui.ctx().clone();
        let id = match (&compare, &commit) {
            (Some((from, to)), _) => compare_key(from, to),
            (None, Some(commit)) => commit.id.clone(),
            (None, None) => WIP.to_string(),
        };
        let wip = commit.is_none() && compare.is_none();
        // Cambió el commit: el diff abierto era de otro.
        let same = |of: &str| of == id || (wip && is_wip(of));
        if self.file.as_ref().is_some_and(|(of, _)| !same(of)) {
            self.file = None;
        }
        // Para la cabecera de la comparación: el asunto de cada punta, si está cargada.
        let subject = |hash: &str| {
            (view.graph.commits.iter())
                .find(|c| c.id == hash)
                .map(|c| c.subject.clone())
        };
        let ends = compare
            .as_ref()
            .map(|(from, to)| [(from.clone(), subject(from)), (to.clone(), subject(to))]);
        let mut stop_comparing = false;
        let files = match (&commit, &compare) {
            (None, None) => Some(self.wip.clone()),
            _ => {
                self.fetch_details(&ctx, &id);
                let details = self.details[&id].as_ref().and_then(|d| d.as_ref().ok());
                details.map(|d| d.files.clone())
            }
        };
        let mut select = None;
        // Lo que se mira antes de armar el contenido, que toma prestados `self` y `actions`.
        let right_w = self.right_w;
        let room = (ui.available_width() - LIST_MIN).min(RIGHT_MAX);
        let docked = room >= RIGHT_MIN;
        // Flotando, Esc lo cierra (si no hay un diálogo abierto, que es de quien es el Esc).
        let esc = !docked
            && !actions.dialog_open()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut body = |ui: &mut egui::Ui| {
            let height = ui.available_height() * if self.file.is_some() { 0.45 } else { 1.0 };
            egui::ScrollArea::vertical()
                .id_salt("grafo-detalle-info")
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add_space(6.0);
                    if let Some(ends) = &ends {
                        stop_comparing = self.compare_info(ui, &id, ends);
                        ui.add_space(8.0);
                        if let Some(files) = &files {
                            self.file_list(ui, &id, files);
                        }
                        return;
                    }
                    match &commit {
                        Some(commit) => {
                            select = self.commit_info(ui, commit);
                            ui.add_space(8.0);
                            if let Some(files) = &files {
                                self.file_list(ui, &id, files);
                            }
                        }
                        // El WIP: preparar, quitar, resolver conflictos y commitear.
                        None => {
                            let open = self
                                .file
                                .as_ref()
                                .map(|(of, path)| (of == STAGED, path.as_str()));
                            if let Some((staged, path)) = actions.commit_panel(ui, open) {
                                let same = open == Some((staged, path.as_str()));
                                let of = if staged { STAGED } else { WIP };
                                self.file = (!same).then(|| (of.to_string(), path));
                            }
                        }
                    }
                });
            if let Some(key) = self.file.clone() {
                self.diff_view(ui, &ctx, key, actions);
            }
        };
        if docked {
            let panel = egui::Panel::right("grafo-detalle")
                .resizable(true)
                .default_size(right_w.min(room))
                .size_range(RIGHT_MIN..=room)
                .frame(panel_frame())
                .show_separator_line(false)
                .show(ui, |ui| body(ui));
            // Lo que eligió la persona se recuerda; lo que impuso una ventana chica, no.
            if right_w <= room {
                self.right_w = panel.response.rect.width();
            }
        } else {
            // No cabe al lado de la lista: flota encima de ella, del lado derecho, con sombra.
            let area = ui.available_rect_before_wrap();
            let width = right_w
                .min(area.width() - 12.0)
                .max(area.width().min(RIGHT_MIN));
            let rect = egui::Rect::from_min_size(
                pos2(area.max.x - width, area.min.y),
                vec2(width, area.height()),
            );
            egui::Area::new(ui.make_persistent_id("grafo-detalle-flotante"))
                .order(egui::Order::Foreground)
                .fixed_pos(rect.min)
                .show(ui.ctx(), |ui| {
                    let frame = panel_frame()
                        .stroke(egui::Stroke::new(1.0, theme().line()))
                        .shadow(ui.style().visuals.popup_shadow);
                    frame.show(ui, |ui| {
                        let inner = rect.shrink2(vec2(8.0, 6.0));
                        ui.set_min_size(inner.size());
                        ui.set_max_size(inner.size());
                        body(ui);
                    });
                });
            if esc {
                view.selected = None;
                view.compare = None;
                self.wip_open = false;
                view.wip_open = false;
            }
        }
        if stop_comparing {
            view.compare = None;
        }
        if let Some(hash) = select {
            self.select(view, &hash);
        }
    }

    /// La cabecera de una comparación: de qué commit a cuál, y un botón para dejar de comparar
    /// (que devuelve true). `id` es su clave en los cachés.
    fn compare_info(
        &self,
        ui: &mut egui::Ui,
        id: &str,
        ends: &[(String, Option<String>); 2],
    ) -> bool {
        let mut stop = false;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t("Comparando"))
                    .font(medium(13.0))
                    .color(theme().fg),
            );
            let rect = egui::Rect::from_center_size(
                pos2(ui.max_rect().max.x - 11.0, ui.min_rect().center().y),
                vec2(22.0, 22.0),
            );
            let close = icon_button(
                ui,
                rect,
                ui.make_persistent_id("dejar-de-comparar"),
                Icon::Close,
            );
            stop = close.on_hover_text(t("Dejar de comparar")).clicked();
        });
        for ((hash, subject), arrow) in ends.iter().zip([t("Desde"), t("Hasta")]) {
            ui.horizontal(|ui| {
                ui.weak(arrow);
                ui.label(RichText::new(short(hash)).monospace());
                if let Some(subject) = subject {
                    ui.label(subject);
                }
            });
        }
        if let Some(Some(Err(e))) = self.details.get(id) {
            let error = ui.visuals().error_fg_color;
            ui.colored_label(error, tf("No pude compararlos: {e}", &[("e", e.as_str())]));
        }
        stop
    }

    /// Hash, autor, fecha, mensaje y padres. Devuelve el padre pulsado, si alguno.
    fn commit_info(&self, ui: &mut egui::Ui, commit: &Commit) -> Option<String> {
        let mut select = None;
        // El hash entero no cabe en un panel angosto: se corta con "…" en vez de ensanchar el
        // panel (y sacarlo de la ventana). El botón copia el hash completo.
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
        let copy_rect =
            egui::Rect::from_center_size(pos2(row.max.x - 11.0, row.center().y), vec2(22.0, 22.0));
        let text = egui::Rect::from_min_max(row.min, pos2(copy_rect.min.x - 4.0, row.max.y));
        label(
            ui.painter(),
            text,
            &commit.id,
            FontId::monospace(12.5),
            theme().fg,
        );
        let copy = icon_button(
            ui,
            copy_rect,
            ui.make_persistent_id("copiar-hash"),
            Icon::Copy,
        );
        if copy
            .on_hover_text(tf("Copiar hash\n{id}", &[("id", commit.id.as_str())]))
            .clicked()
        {
            ui.ctx().copy_text(commit.id.clone());
        }
        ui.weak(format!("{}  ·  {}", commit.author, date_utc(commit.time)));
        ui.add_space(6.0);
        match self.details.get(&commit.id) {
            Some(Some(Ok(details))) => {
                ui.label(&details.message);
            }
            Some(Some(Err(e))) => {
                ui.label(&commit.subject);
                let error = ui.visuals().error_fg_color;
                ui.colored_label(
                    error,
                    tf("No pude leer el detalle: {e}", &[("e", e.as_str())]),
                );
            }
            _ => {
                ui.label(&commit.subject);
                ui.spinner();
            }
        }
        if !commit.parents.is_empty() {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.weak(if commit.parents.len() == 1 {
                    t("Padre:")
                } else {
                    t("Padres:")
                });
                for parent in &commit.parents {
                    if ui.link(RichText::new(short(parent)).monospace()).clicked() {
                        select = Some(parent.clone());
                    }
                }
            });
        }
        select
    }

    /// Los archivos con sus líneas; clic abre (o cierra) su diff.
    fn file_list(&mut self, ui: &mut egui::Ui, id: &str, files: &[FileChange]) {
        if files.is_empty() {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
            label(
                ui.painter(),
                rect,
                t("Sin cambios de archivos."),
                FontId::proportional(12.0),
                theme().muted(),
            );
            return;
        }
        let wip = is_wip(id);
        let small = FontId::proportional(11.5);
        for file in files {
            let open = self
                .file
                .as_ref()
                .is_some_and(|(of, path)| of == id && *path == file.path);
            let (rect, response) = selectable_row(ui, 24.0, open);
            draw_icon(
                ui,
                change_icon(file, wip),
                pos2(rect.min.x + 12.0, rect.center().y),
                theme().secondary(),
            );
            let mut x = rect.min.x + 26.0;
            match (file.added, file.removed) {
                (Some(added), Some(removed)) => {
                    let added_rect =
                        egui::Rect::from_min_max(pos2(x, rect.min.y), pos2(x + 46.0, rect.max.y));
                    x += label(
                        ui.painter(),
                        added_rect,
                        format!("+{added}"),
                        small.clone(),
                        theme().ansi[2],
                    ) + 4.0;
                    let removed_rect =
                        egui::Rect::from_min_max(pos2(x, rect.min.y), pos2(x + 42.0, rect.max.y));
                    x += label(
                        ui.painter(),
                        removed_rect,
                        format!("-{removed}"),
                        small.clone(),
                        theme().ansi[1],
                    ) + 8.0;
                }
                // ponytail: en el WIP `None` es casi siempre un archivo sin rastrear; un
                // binario ya rastreado y editado también sale como "nuevo".
                _ => {
                    let tag_rect =
                        egui::Rect::from_min_max(pos2(x, rect.min.y), pos2(x + 42.0, rect.max.y));
                    x += label(
                        ui.painter(),
                        tag_rect,
                        if wip { t("nuevo") } else { t("bin") },
                        small.clone(),
                        theme().muted(),
                    ) + 8.0;
                }
            }
            let path_rect =
                egui::Rect::from_min_max(pos2(x, rect.min.y), pos2(rect.max.x - 6.0, rect.max.y));
            label(
                ui.painter(),
                path_rect,
                &file.path,
                FontId::proportional(12.5),
                theme().fg,
            );
            let response = response.on_hover_text(&file.path);
            if response.double_clicked() {
                open_file(&self.repo, &file.path);
            } else if response.clicked() {
                self.file = (!open).then(|| (id.to_string(), file.path.clone()));
            }
        }
    }

    /// El diff de un archivo, coloreado, en su propia área con scroll.
    fn diff_view(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        key: (String, String),
        actions: &mut Actions,
    ) {
        ui.separator();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        let close_rect = egui::Rect::from_center_size(
            pos2(rect.max.x - 12.0, rect.center().y),
            vec2(22.0, 22.0),
        );
        label(
            ui.painter(),
            egui::Rect::from_min_max(rect.min, pos2(close_rect.min.x - 6.0, rect.max.y)),
            match key.0.as_str() {
                STAGED => tf("{name} · preparado", &[("name", &key.1)]),
                WIP => tf("{name} · sin preparar", &[("name", &key.1)]),
                _ => key.1.clone(),
            },
            medium(12.5),
            theme().fg,
        );
        let close = icon_button(
            ui,
            close_rect,
            ui.make_persistent_id("cerrar-diff"),
            Icon::Close,
        );
        if close.on_hover_text(t("Cerrar diff")).clicked() {
            self.file = None;
        }
        self.fetch_diff(ctx, &key);
        match &self.diffs[&key] {
            None => {
                ui.spinner();
            }
            Some(Err(e)) => {
                let error = ui.visuals().error_fg_color;
                ui.colored_label(error, tf("No pude leer el diff: {e}", &[("e", e.as_str())]));
            }
            Some(Ok(diff)) if diff.lines.is_empty() => {
                ui.weak(t("Sin diff de texto (binario o sin cambios)."));
            }
            Some(Ok(diff)) => {
                let th = theme();
                let height = ui.spacing().interact_size.y;
                // Los bloques se pueden preparar o quitar solo en el WIP, con el diff entero.
                let staged = key.0 == STAGED;
                let hunks = is_wip(&key.0) && !diff.cut;
                let busy = actions.busy();
                let mut apply = None;
                let count = diff.lines.len() + usize::from(diff.cut);
                egui::ScrollArea::both()
                    .id_salt("grafo-diff")
                    .auto_shrink(false)
                    .show_rows(ui, height, count, |ui, rows| {
                        for i in rows {
                            let Some(line) = diff.lines.get(i) else {
                                ui.weak(t("… diff recortado: es demasiado largo."));
                                continue;
                            };
                            let kind = line_kind(line);
                            let color = match kind {
                                LineKind::Added => th.ansi[2],
                                LineKind::Removed => th.ansi[1],
                                LineKind::Hunk => th.muted(),
                                LineKind::Plain => th.fg,
                            };
                            // La fuente monoespaciada no tiene glifo para el tabulador.
                            let shown = line.trim_end_matches('\r').replace('\t', "    ");
                            let shown = RichText::new(shown).monospace().color(color);
                            ui.horizontal(|ui| {
                                ui.set_height(height);
                                if hunks
                                    && kind == LineKind::Hunk
                                    && let Some(patch) = git_ops::hunk_patch(&diff.lines, i)
                                {
                                    let (icon, text) = if staged {
                                        (Icon::Close, t("Quitar bloque"))
                                    } else {
                                        (Icon::Plus, t("Preparar bloque"))
                                    };
                                    if icon_text_button(ui, icon, text, !busy).clicked() && !busy {
                                        apply = Some(patch);
                                    }
                                }
                                ui.add(egui::Label::new(shown).extend());
                            });
                        }
                    });
                if let Some(patch) = apply {
                    actions.apply_hunk(ctx, patch, staged);
                }
            }
        }
    }

    /// Encima de la lista, el aviso del último clic. Además le pasa a la lista el WIP, que
    /// ella dibuja como su primera fila.
    pub(super) fn header(&mut self, ui: &mut egui::Ui, view: &mut GraphView) {
        view.wip = self.wip.len();
        view.wip_open = self.wip_open && view.selected.is_none();
        let Some(notice) = &self.notice else {
            return;
        };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        let close_rect = egui::Rect::from_center_size(
            pos2(rect.max.x - 12.0, rect.center().y),
            vec2(22.0, 22.0),
        );
        label(
            ui.painter(),
            egui::Rect::from_min_max(rect.min, pos2(close_rect.min.x - 6.0, rect.max.y)),
            notice,
            FontId::proportional(12.0),
            theme().ansi[3],
        );
        let close = icon_button(
            ui,
            close_rect,
            ui.make_persistent_id("ocultar-aviso"),
            Icon::Close,
        );
        if close.on_hover_text(t("Ocultar aviso")).clicked() {
            self.notice = None;
        }
    }

    /// Se pulsó la fila del WIP en la lista: el panel derecho pasa a mostrarlo.
    pub(super) fn open_wip(&mut self, view: &mut GraphView) {
        self.wip_open = true;
        view.selected = None;
        view.wip_open = true;
        self.notice = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::graph::tests::sample;
    use eframe::egui::Shape;

    #[test]
    fn comparing_shows_both_ends_and_the_files_between_them() {
        let mut view = GraphView::new(sample());
        let (from, to) = (
            view.graph.commits[2].id.clone(),
            view.graph.commits[0].id.clone(),
        );
        view.selected = Some(0);
        view.compare = Some((from.clone(), to.clone()));
        let mut panels = Panels::new(PathBuf::from("."), &Prefs::default());
        // Ya guardado: no se lanza git.
        let details = Details {
            message: String::new(),
            files: vec![FileChange {
                path: "src/comparado.rs".into(),
                added: Some(3),
                removed: Some(1),
            }],
        };
        let key = compare_key(&from, &to);
        panels.details.insert(key, Some(Ok(details)));
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            let mut actions = Actions::new(PathBuf::from("."));
            panels.right(ui, &mut view, &mut actions);
        });
        output.textures_delta.clear();
        let texts: Vec<String> = (output.shapes.iter())
            .filter_map(|s| match &s.shape {
                Shape::Text(text) => Some(text.galley.text().to_string()),
                _ => None,
            })
            .collect();
        for expected in ["Comparando", "Desde", "Hasta", short(&from), short(&to)] {
            assert!(texts.iter().any(|t| t == expected), "{expected}: {texts:?}");
        }
        assert!(
            texts.iter().any(|t| t.contains("comparado.rs")),
            "{texts:?}"
        );
    }

    #[test]
    fn agent_branches_get_their_own_logo_and_yours_none() {
        let plans = HashMap::from([("orion/api-1".to_string(), Logo::Gemini)]);
        // De un plan en curso: el logo de su ejecutor, aunque empiece con `orion/`.
        assert_eq!(agent_logo("orion/api-1", &plans), Some(Logo::Gemini));
        assert_eq!(agent_logo("orion/viejo-1", &plans), Some(Logo::Generic));
        assert_eq!(agent_logo("claude/wizardly-x", &plans), Some(Logo::Claude));
        assert_eq!(agent_logo("codex/fix", &plans), Some(Logo::Codex));
        // Las tuyas quedan en «Ramas», también con barra en el nombre.
        for mine in ["main", "feat/grafo", "fix/orion", "claudette/x"] {
            assert_eq!(agent_logo(mine, &plans), None, "{mine}");
        }
    }

    #[test]
    fn diff_line_kinds() {
        assert_eq!(line_kind("+nueva"), LineKind::Added);
        assert_eq!(line_kind("+"), LineKind::Added);
        assert_eq!(line_kind("-vieja"), LineKind::Removed);
        assert_eq!(line_kind("@@ -1,2 +1,3 @@ fn main"), LineKind::Hunk);
        assert_eq!(line_kind(" contexto"), LineKind::Plain);
        assert_eq!(line_kind(""), LineKind::Plain);
        assert_eq!(line_kind("+++ b/src/main.rs"), LineKind::Plain);
        assert_eq!(line_kind("--- a/src/main.rs"), LineKind::Plain);
        assert_eq!(line_kind("diff --git a/x b/x"), LineKind::Plain);
    }

    #[test]
    fn panels_draw_without_input() {
        let mut view = GraphView::new(sample());
        view.selected = Some(1);
        let id = view.graph.commits[1].id.clone();
        let mut panels = Panels::new(PathBuf::from("."), &Prefs::default());
        let item = |name: &str, current| RefItem {
            name: name.into(),
            target: id.clone(),
            current,
        };
        panels.refs = Refs {
            local: vec![item("main", true), item("orion/tarea-1", false)],
            remote: vec![item("origin/main", false)],
            tags: vec![item("v0.1", false)],
            stashes: Vec::new(),
            worktrees: vec![item("C:/repos/orion", true)],
        };
        let change = |path: &str, added, removed| FileChange {
            path: path.into(),
            added,
            removed,
        };
        panels.set_wip(vec![
            change("a.txt", Some(1), Some(0)),
            change("b.txt", None, None),
        ]);
        // Detalle y diff ya guardados: no se lanza git.
        let details = Details {
            message: "Merge branch 'orion/tarea-1'\n\ncuerpo".into(),
            files: vec![
                change("src/a.rs", Some(2), Some(1)),
                change("logo.png", None, None),
            ],
        };
        panels.details.insert(id.clone(), Some(Ok(details)));
        let key = (id.clone(), "src/a.rs".to_string());
        let diff = "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-viejo\n+nuevo";
        panels.diffs.insert(key.clone(), Some(Ok(Diff::new(diff))));
        panels.file = Some(key);

        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            let mut actions = Actions::new(PathBuf::from("."));
            assert_eq!(panels.left(ui, &mut view, Some("main"), &mut actions), None);
            panels.right(ui, &mut view, &mut actions);
            panels.header(ui, &mut view);
        });
        let texts: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(text) => Some(text.galley.text().to_string()),
                _ => None,
            })
            .collect();
        for expected in [
            "Todas las ramas",
            "Ramas",
            // `orion/tarea-1` va aparte, en «Agentes»: «Ramas» queda con `main` sola.
            "Agentes",
            "(1)",
            "+2",
            "bin",
            "-viejo",
            "+nuevo",
        ] {
            assert!(texts.iter().any(|t| t == expected), "{expected}: {texts:?}");
        }
        assert!(texts.iter().any(|t| t == &id), "hash: {texts:?}");
        // La lista se entera del WIP para dibujarlo como su primera fila.
        assert_eq!(view.wip, 2);
        // Sin clics, nada cambió.
        assert_eq!(view.selected, Some(1));
        assert!(panels.notice.is_none());
        output.textures_delta.clear();
    }

    /// #79: con la ventana angosta los paneles no se comen ni pisan la lista. Cada panel se
    /// queda con lo que sobra después del mínimo de la lista; el de refs se oculta si no cabe
    /// y el de detalle pasa a flotar encima, sin perderse.
    #[test]
    fn los_paneles_no_pisan_la_lista_en_una_ventana_angosta() {
        for width in [300.0, 360.0, 480.0, 560.0, 640.0, 760.0, 900.0, 1400.0] {
            let mut view = GraphView::new(sample());
            view.selected = Some(1);
            let id = view.graph.commits[1].id.clone();
            let mut panels = Panels::new(PathBuf::from("."), &Prefs::default());
            panels
                .details
                .insert(id.clone(), Some(Ok(Details::default())));
            let ctx = egui::Context::default();
            let mut central = egui::Rect::NOTHING;
            let mut texts = Vec::new();
            // Unos frames: los paneles se acomodan a su tamaño en el segundo.
            for _ in 0..3 {
                let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 700.0));
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    let mut actions = Actions::new(PathBuf::from("."));
                    panels.left(ui, &mut view, None, &mut actions);
                    panels.right(ui, &mut view, &mut actions);
                    central = ui.available_rect_before_wrap();
                });
                texts = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        Shape::Text(text) => Some(text.galley.text().to_string()),
                        _ => None,
                    })
                    .collect();
                output.textures_delta.clear();
            }
            let room = LIST_MIN.min(width);
            assert!(central.width() >= room - 0.5, "{width}: lista {central:?}");
            assert!(central.max.x <= width + 0.5, "{width}: lista {central:?}");
            // El detalle sigue a la vista, al costado o flotando.
            assert!(texts.contains(&id), "{width}: {texts:?}");
            // Si lista y detalle caben juntos, el detalle va al costado (el de refs cede).
            if width >= LIST_MIN + RIGHT_MIN {
                assert!(
                    central.max.x <= width - RIGHT_MIN + 0.5,
                    "{width}: {central:?}"
                );
            }
            // Con espacio de sobra, los dos paneles van al costado con su ancho de siempre.
            if width >= 1400.0 {
                assert_eq!(central.min.x, Prefs::default().left_w);
                assert_eq!(central.max.x, width - Prefs::default().right_w);
            }
        }
    }
}
