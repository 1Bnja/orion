//! «Revisar cambios»: la vista grande de lo que hizo el agente de una subtarea, para validarlo
//! antes de aprobarlo. A la izquierda sus commits y los archivos que tocó; a la derecha el diff
//! del elegido, desde el commit del que partió la subtarea hasta su rama (solo su trabajo, sin
//! lo de sus dependencias), con números de línea y fondo por línea. Abajo, una fila con
//! descartar, pedir cambios y aprobar.

use super::super::chrome::{Icon, medium};
use super::super::graph_panels::{LineKind, line_kind};
use super::super::overlay::{
    self, Button, Kind, border, dim_text, faint_text, mix, panel_fill, tint,
};
use super::view::{self, Intent};
use super::{Orchestrate, Run};
use crate::agents::BranchSummary;
use crate::colors::theme;
use crate::git_graph::{self, FileChange};
use crate::i18n::{t, tf};
use eframe::egui::{self, Align2, FontId, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

/// El ancho de la ventana mientras se revisa: el diff necesita lugar. `overlay::show` lo achica
/// si la pantalla no da.
pub(super) const WIDTH: f32 = 1240.0;
/// La columna de commits y archivos.
const SIDE: f32 = 300.0;
/// El alto de una línea del diff y el ancho de cada columna de números.
const ROW: f32 = 19.0;
const NUMBER: f32 = 46.0;

/// Una línea del diff ya lista para dibujar: su tipo, su número antes y después, y el texto sin
/// el `+`/`-` del principio.
#[derive(Debug, PartialEq)]
struct Line {
    kind: LineKind,
    old: Option<u32>,
    new: Option<u32>,
    text: String,
}

struct Parsed {
    lines: Vec<Line>,
    /// Si se cortó en `MAX_DIFF_LINES`.
    cut: bool,
    /// Los caracteres de la línea más larga: el ancho del scroll horizontal.
    widest: usize,
}

/// Parte la salida de `git diff` de un archivo. Las cabeceras (`diff --git`, `index`, `---`,
/// `+++`) se saltan: el archivo ya está arriba. Cada `@@ -a,b +c,d @@` reinicia la cuenta.
fn parse(text: &str) -> Parsed {
    let (mut lines, mut widest) = (Vec::new(), 0);
    let (mut old, mut new, mut started) = (0u32, 0u32, false);
    let mut all = text.split_terminator('\n');
    for raw in all.by_ref().take(crate::git_ops::MAX_DIFF_LINES) {
        // La fuente monoespaciada no tiene glifo para el tabulador.
        let raw = raw.trim_end_matches('\r').replace('\t', "    ");
        let kind = line_kind(&raw);
        let line = match kind {
            LineKind::Hunk => {
                let mut parts = raw.split_whitespace().skip(1);
                let start = |part: Option<&str>| {
                    let digits = part?.get(1..)?.split(',').next()?;
                    digits.parse::<u32>().ok()
                };
                (old, new) = (
                    start(parts.next()).unwrap_or(1),
                    start(parts.next()).unwrap_or(1),
                );
                started = true;
                Line {
                    kind,
                    old: None,
                    new: None,
                    text: raw,
                }
            }
            _ if !started || raw.starts_with('\\') => continue,
            LineKind::Added => {
                new += 1;
                Line {
                    kind,
                    old: None,
                    new: Some(new - 1),
                    text: raw[1..].to_string(),
                }
            }
            LineKind::Removed => {
                old += 1;
                Line {
                    kind,
                    old: Some(old - 1),
                    new: None,
                    text: raw[1..].to_string(),
                }
            }
            LineKind::Plain => {
                (old, new) = (old + 1, new + 1);
                let text = raw.get(1..).unwrap_or_default().to_string();
                Line {
                    kind,
                    old: Some(old - 1),
                    new: Some(new - 1),
                    text,
                }
            }
        };
        widest = widest.max(line.text.chars().count());
        lines.push(line);
    }
    Parsed {
        lines,
        cut: all.next().is_some(),
        widest,
    }
}

enum Reply {
    Files(Result<Vec<FileChange>, String>),
    Diff(String, Result<Parsed, String>),
}

/// La revisión abierta de una subtarea. La lista de archivos y cada diff se leen en un hilo,
/// una vez: mientras se revisa, el agente ya terminó y su rama no cambia.
pub(super) struct Inspect {
    /// El índice de la subtarea en el plan.
    pub(super) i: usize,
    pub(super) branch: String,
    repo: PathBuf,
    base: String,
    files: Option<Result<Vec<FileChange>, String>>,
    /// El archivo elegido; al llegar la lista, el primero.
    file: Option<String>,
    diffs: HashMap<String, Option<Result<Parsed, String>>>,
    tx: Sender<Reply>,
    rx: Receiver<Reply>,
}

impl Inspect {
    pub(super) fn open(
        ctx: &egui::Context,
        repo: PathBuf,
        i: usize,
        base: String,
        branch: String,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let (send, ctx) = (tx.clone(), ctx.clone());
        let (r, from, to) = (repo.clone(), base.clone(), branch.clone());
        std::thread::spawn(move || {
            let files = git_graph::compare(&r, &from, &to).map(|d| d.files);
            let _ = send.send(Reply::Files(files));
            ctx.request_repaint();
        });
        Self {
            i,
            branch,
            repo,
            base,
            files: None,
            file: None,
            diffs: HashMap::new(),
            tx,
            rx,
        }
    }

    fn poll(&mut self) {
        while let Ok(reply) = self.rx.try_recv() {
            match reply {
                Reply::Files(files) => {
                    if self.file.is_none() {
                        let first = files.as_ref().ok().and_then(|f| f.first());
                        self.file = first.map(|f| f.path.clone());
                    }
                    self.files = Some(files);
                }
                Reply::Diff(path, diff) => {
                    self.diffs.insert(path, Some(diff));
                }
            }
        }
    }

    fn fetch_diff(&mut self, ctx: &egui::Context, path: &str) {
        if self.diffs.contains_key(path) {
            return;
        }
        self.diffs.insert(path.to_string(), None);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let (repo, base, branch) = (self.repo.clone(), self.base.clone(), self.branch.clone());
        let path = path.to_string();
        std::thread::spawn(move || {
            let diff = git_graph::compare_diff(&repo, &base, &branch, &path);
            // Se parte en el hilo, una sola vez.
            let _ = tx.send(Reply::Diff(path, diff.map(|text| parse(&text))));
            ctx.request_repaint();
        });
    }
}

/// La ventana entera mientras se revisa la subtarea `inspect.i`.
pub(super) fn panel(ui: &mut Ui, o: &Orchestrate, inspect: &mut Inspect, out: &mut Vec<Intent>) {
    inspect.poll();
    let Some((s, run)) = o.plan.get(inspect.i) else {
        return;
    };
    let failed = match run {
        Run::CheckFailed { output, .. } => Some(output.as_str()),
        _ => None,
    };
    let title = tf("Revisar «{title}»", &[("title", &s.title)]);
    let subtitle = format!("{}  ·  {}", inspect.branch, view::display_name(&s.executor));
    let top = overlay::header(ui, &title, &subtitle, t("Volver al plan (Esc)"));
    top.subtitle.on_hover_text(&s.prompt);
    if top.close {
        out.push(Intent::CloseInspect);
    }
    overlay::divider(ui);

    // Posiciones fijas: la columna y el diff se reparten el alto que deja el pie, cada uno con
    // su propio scroll. El alto del pie es el del frame anterior (como en `body_and_footer`).
    let id = egui::Id::unique("orquestador: revisar");
    let room = overlay::body_room(ui, id, view::TOP);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), room), Sense::hover());
    let side_rect = Rect::from_min_size(rect.min, vec2(SIDE, room));
    let main_rect = Rect::from_min_max(pos2(side_rect.max.x + 1.0, rect.min.y), rect.max);
    ui.painter().rect_filled(side_rect, 0.0, tint(0.025));
    (ui.painter()).vline(side_rect.max.x, rect.y_range(), Stroke::new(1.0, border()));

    let layout = egui::Layout::top_down(egui::Align::Min);
    let mut left = ui.new_child(egui::UiBuilder::new().max_rect(side_rect).layout(layout));
    egui::ScrollArea::vertical()
        .id_salt("revisar: lado")
        .auto_shrink([false, false])
        .show(&mut left, |ui| {
            egui::Frame::new().inner_margin(16).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                side(ui, inspect, o.reviews.get(&inspect.branch), failed);
            });
        });
    let mut right = ui.new_child(egui::UiBuilder::new().max_rect(main_rect).layout(layout));
    diff(&mut right, inspect);

    let before = ui.cursor().min.y;
    overlay::divider(ui);
    footer(ui, inspect.i, failed.is_some(), out);
    let height = ui.min_rect().max.y - before;
    ui.ctx()
        .data_mut(|d| d.insert_temp(id.with("alto del pie"), height));
}

/// El título de un grupo de la columna: chico, en mayúsculas y tenue.
fn caption(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    let text = RichText::new(text.to_uppercase())
        .font(medium(10.5))
        .color(faint_text());
    ui.label(text);
    ui.add_space(2.0);
}

/// La columna de la izquierda: por qué falló la comprobación (si falló), los commits, si quedó
/// algo sin commitear y los archivos, que se eligen con un clic.
fn side(ui: &mut Ui, inspect: &mut Inspect, summary: Option<&BranchSummary>, failed: Option<&str>) {
    if let Some(output) = failed {
        caption(ui, t("No pasó la comprobación"));
        let text = RichText::new(output)
            .monospace()
            .size(11.0)
            .color(theme().ansi[1]);
        ui.add(egui::Label::new(text).wrap());
        ui.add_space(10.0);
    }
    if let Some(summary) = summary {
        caption(
            ui,
            &tf(
                "Commits ({n})",
                &[("n", &summary.commits.len().to_string())],
            ),
        );
        for line in &summary.commits {
            let (hash, subject) = line.split_once(' ').unwrap_or((line, ""));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(hash)
                        .monospace()
                        .size(11.0)
                        .color(faint_text()),
                );
                let subject = RichText::new(subject).size(12.0).color(theme().fg);
                ui.add(egui::Label::new(subject).truncate());
            });
        }
        if summary.dirty {
            ui.add_space(4.0);
            let text = t("Tiene cambios sin commitear: no entran en lo que se aprueba");
            ui.add(egui::Label::new(RichText::new(text).size(11.5).color(theme().ansi[3])).wrap());
        }
        ui.add_space(10.0);
    }
    let files = match &inspect.files {
        None => {
            ui.label(RichText::new(t("Cargando…")).size(12.0).color(dim_text()));
            return;
        }
        Some(Err(e)) => {
            let text = tf("No pude leer el diff: {e}", &[("e", e.as_str())]);
            ui.add(egui::Label::new(RichText::new(text).size(12.0).color(theme().ansi[1])).wrap());
            return;
        }
        Some(Ok(files)) => files,
    };
    caption(
        ui,
        &tf("Archivos ({n})", &[("n", &files.len().to_string())]),
    );
    if files.is_empty() {
        let text = t("Su rama no cambia ningún archivo respecto de donde partió");
        ui.add(egui::Label::new(RichText::new(text).size(11.5).color(faint_text())).wrap());
    }
    let mut picked = None;
    for file in files {
        if file_row(ui, file, inspect.file.as_deref() == Some(&file.path)).clicked() {
            picked = Some(file.path.clone());
        }
    }
    if picked.is_some() {
        inspect.file = picked;
    }
}

/// `+12 −3`, en verde y rojo, de derecha a izquierda desde `right`. Devuelve dónde terminó.
fn counts(ui: &Ui, file: &FileChange, mut right: f32, y: f32) -> f32 {
    let font = FontId::monospace(11.0);
    for (n, sign, color) in [
        (file.removed, "−", theme().ansi[1]),
        (file.added, "+", theme().ansi[2]),
    ] {
        let Some(n) = n else { continue };
        let rect = ui.painter().text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            format!("{sign}{n}"),
            font.clone(),
            color,
        );
        right = rect.min.x - 6.0;
    }
    right
}

/// El nombre del archivo en `fg` y su carpeta, tenue, recortados al ancho de `rect`.
fn path_text(ui: &Ui, path: &str, rect: Rect, size: f32) {
    let (dir, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (Some(dir), name),
        None => (None, path),
    };
    let mut job = egui::text::LayoutJob::default();
    let format = |color| egui::TextFormat::simple(FontId::proportional(size), color);
    job.append(name, 0.0, format(theme().fg));
    if let Some(dir) = dir {
        job.append(&format!("   {dir}"), 0.0, format(faint_text()));
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width().max(0.0));
    let galley = ui.painter().layout_job(job);
    let at = pos2(rect.min.x, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, theme().fg);
}

/// Una fila de archivo: el nombre, su carpeta y sus líneas +/−; la elegida, marcada.
fn file_row(ui: &mut Ui, file: &FileChange, selected: bool) -> egui::Response {
    let size = vec2(ui.available_width(), 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if selected || response.hovered() {
        let fill = tint(if selected { 0.09 } else { 0.045 });
        ui.painter().rect_filled(rect, 6.0, fill);
    }
    if selected {
        let bar = Rect::from_min_size(rect.min + vec2(0.0, 6.0), vec2(2.5, rect.height() - 12.0));
        ui.painter().rect_filled(bar, 1.5, theme().accent());
    }
    let right = counts(ui, file, rect.max.x - 10.0, rect.center().y);
    let text = Rect::from_min_max(
        pos2(rect.min.x + 12.0, rect.min.y),
        pos2(right - 8.0, rect.max.y),
    );
    path_text(ui, &file.path, text, 12.5);
    response.on_hover_text(&file.path)
}

/// Un aviso centrado en lo que queda del área del diff.
fn empty(ui: &mut Ui, text: &str, color: egui::Color32) {
    let rect = ui.available_rect_before_wrap();
    let text = RichText::new(text).size(12.5).color(color);
    ui.put(rect, egui::Label::new(text).wrap());
}

/// La columna de la derecha: el archivo elegido arriba y su diff, con números de línea y fondo
/// verde o rojo por línea, con su propio scroll en las dos direcciones.
fn diff(ui: &mut Ui, inspect: &mut Inspect) {
    let Some(path) = inspect.file.clone() else {
        if let Some(Ok(_)) = &inspect.files {
            empty(
                ui,
                t("Sin diff de texto (binario o sin cambios)."),
                dim_text(),
            );
        }
        return;
    };
    // La barra del archivo.
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let file = match &inspect.files {
        Some(Ok(files)) => files.iter().find(|f| f.path == path),
        _ => None,
    };
    let right = file.map_or(bar.max.x - 16.0, |f| {
        counts(ui, f, bar.max.x - 16.0, bar.center().y)
    });
    let text = Rect::from_min_max(
        pos2(bar.min.x + 16.0, bar.min.y),
        pos2(right - 12.0, bar.max.y),
    );
    path_text(ui, &path, text, 13.0);
    (ui.painter()).hline(bar.x_range(), bar.max.y, Stroke::new(1.0, border()));

    inspect.fetch_diff(ui.ctx(), &path);
    let diff = match &inspect.diffs[&path] {
        None => {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.spinner();
            });
            return;
        }
        Some(Err(e)) => {
            empty(
                ui,
                &tf("No pude leer el diff: {e}", &[("e", e.as_str())]),
                theme().ansi[1],
            );
            return;
        }
        Some(Ok(diff)) if diff.lines.is_empty() => {
            empty(
                ui,
                t("Sin diff de texto (binario o sin cambios)."),
                dim_text(),
            );
            return;
        }
        Some(Ok(diff)) => diff,
    };
    let th = theme();
    let font = FontId::monospace(12.0);
    let char_width = ui.fonts_mut(|f| f.glyph_width(&font, 'M'));
    let gutter = 2.0 * NUMBER + 22.0;
    let width = (gutter + diff.widest as f32 * char_width + 24.0).max(ui.available_width());
    let count = diff.lines.len() + usize::from(diff.cut);
    let added = mix(panel_fill(), th.ansi[2], 0.16);
    let removed = mix(panel_fill(), th.ansi[1], 0.16);
    egui::ScrollArea::both()
        .id_salt(("revisar: diff", &path))
        .auto_shrink([false, false])
        .show_rows(ui, ROW, count, |ui, rows| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for i in rows {
                let (rect, _) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
                let painter = ui.painter();
                let y = rect.center().y;
                let Some(line) = diff.lines.get(i) else {
                    let text = t("… diff recortado: es demasiado largo.");
                    painter.text(
                        pos2(rect.min.x + gutter, y),
                        Align2::LEFT_CENTER,
                        text,
                        font.clone(),
                        dim_text(),
                    );
                    continue;
                };
                let (fill, sign, color) = match line.kind {
                    LineKind::Added => (Some(added), "+", th.ansi[2]),
                    LineKind::Removed => (Some(removed), "−", th.ansi[1]),
                    LineKind::Hunk => (Some(tint(0.05)), "", th.muted()),
                    LineKind::Plain => (None, "", th.fg),
                };
                if let Some(fill) = fill {
                    painter.rect_filled(rect, 0.0, fill);
                }
                if line.kind == LineKind::Hunk {
                    let at = pos2(rect.min.x + 16.0, y);
                    painter.text(at, Align2::LEFT_CENTER, &line.text, font.clone(), color);
                    continue;
                }
                for (n, x) in [(line.old, NUMBER), (line.new, 2.0 * NUMBER)] {
                    if let Some(n) = n {
                        let at = pos2(rect.min.x + x - 6.0, y);
                        painter.text(
                            at,
                            Align2::RIGHT_CENTER,
                            n.to_string(),
                            font.clone(),
                            faint_text(),
                        );
                    }
                }
                let at = pos2(rect.min.x + 2.0 * NUMBER + 6.0, y);
                painter.text(at, Align2::LEFT_CENTER, sign, font.clone(), color);
                let at = pos2(rect.min.x + gutter, y);
                painter.text(at, Align2::LEFT_CENTER, &line.text, font.clone(), th.fg);
            }
        });
}

/// Una fila: «Descartar» a la izquierda; a la derecha qué cambiar, «Pedir cambios» y
/// «Aprobar». El mensaje es el mismo borrador que el de la tarjeta (memoria de egui, por
/// subtarea). Si no pasó la comprobación no se aprueba, y el mensaje es opcional: el pedido ya
/// lleva el error.
fn footer(ui: &mut Ui, i: usize, failed: bool, out: &mut Vec<Intent>) {
    let id = egui::Id::unique(("cambios", i));
    let mut message: String = ui.data_mut(|d| d.get_temp(id).unwrap_or_default());
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(overlay::PAD, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                if Button::new(t("Descartar"), Kind::Danger)
                    .show(ui)
                    .on_hover_text(t("Borra su rama y su worktree y la marca bloqueada"))
                    .clicked()
                {
                    out.push(Intent::Discard(i));
                }
                if Button::new(t("Probar"), Kind::Secondary)
                    .icon(Icon::Terminal)
                    .show(ui)
                    .on_hover_text(t(
                        "Abre una terminal en su worktree y escribe el comando de .orion/run",
                    ))
                    .clicked()
                {
                    out.push(Intent::Try(i));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !failed
                        && Button::new(t("Aprobar"), Kind::Primary)
                            .show(ui)
                            .on_hover_text(t(
                                "Da por buena su rama: las subtareas que dependen de ella arrancan",
                            ))
                            .clicked()
                    {
                        out.push(Intent::Approve(i));
                    }
                    let ready = failed || !message.trim().is_empty();
                    let ask = Button::new(t("Pedir cambios"), Kind::Secondary)
                        .enabled(ready)
                        .show(ui)
                        .on_hover_text(t("Vuelve a lanzar su agente con lo que escribiste"));
                    let hint = if failed {
                        t("Algo más que deba cambiar (opcional)…")
                    } else {
                        t("Qué debería cambiar…")
                    };
                    let field_id = egui::Id::unique(("revisar: mensaje", i));
                    let edit = egui::TextEdit::singleline(&mut message)
                        .hint_text(hint)
                        .desired_width(ui.available_width().min(520.0));
                    let field = overlay::field(ui, field_id, edit);
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ready && (ask.clicked() || enter) {
                        out.push(Intent::Changes(i, message.trim().to_string()));
                        message.clear();
                    }
                });
            });
        });
    ui.data_mut(|d| d.insert_temp(id, message));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_diff_skips_headers_and_numbers_both_sides() {
        let text = "diff --git a/x b/x\nindex 1..2 100644\n--- a/x\n+++ b/x\n\
                    @@ -10,3 +10,3 @@ fn f\n a\n-b\n+c\n\\ No newline at end of file\n d\n";
        let parsed = parse(text);
        let shape: Vec<_> = (parsed.lines.iter())
            .map(|l| (l.kind, l.old, l.new, l.text.as_str()))
            .collect();
        assert_eq!(
            shape,
            [
                (LineKind::Hunk, None, None, "@@ -10,3 +10,3 @@ fn f"),
                (LineKind::Plain, Some(10), Some(10), "a"),
                (LineKind::Removed, Some(11), None, "b"),
                (LineKind::Added, None, Some(11), "c"),
                (LineKind::Plain, Some(12), Some(12), "d"),
            ]
        );
        assert!(!parsed.cut);
    }
}
