//! Dibujar la terminal: celdas con sus colores y estilos, cursor, selección y mouse.
//!
//! La grilla se dibuja en dos pasos. Primero `grid_build` saca del `Term` la foto de lo que se ve
//! (`grid_frame::GridFrame`: filas, colores ya resueltos con la selección, estilos); después un
//! renderer la dibuja sin volver a mirar el `Term`. El de aquí es `paint_grid_egui`, con formas de
//! egui; el de la GPU consume la misma foto. Lo que no es grilla (bloques, cursor, links, menús)
//! se sigue dibujando con egui encima, en `Session::draw`.

use super::chrome::{Icon, icon_button, medium, paint_icon};
use super::motion;
use super::session::Session;
use crate::blocks::{
    Status, format_duration, logical_line, visible_logical_lines, visible_rows_of,
};
use crate::colors::resolve;
use crate::colors::surface;
use crate::colors::theme;
use crate::config::FontSettings;
use crate::fonts::bold_family;
use crate::grid::grid_size;
use crate::grid::is_spacer;
use crate::grid::pixel_to_point;
use crate::grid::term_size;
use crate::i18n::{t, tf};
use crate::input::mouse_report;
use crate::input::scroll_lines;
use crate::pty::pty_size;
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::Column;
use alacritty_terminal::index::Line;
use alacritty_terminal::selection::Selection;
use alacritty_terminal::selection::SelectionType;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::Color;
use alacritty_terminal::vte::ansi::CursorShape;
use alacritty_terminal::vte::ansi::NamedColor;
use eframe::egui;
use eframe::egui::emath::GuiRounding;
use eframe::egui::text::ByteIndex;
use eframe::egui::text::LayoutJob;
use eframe::egui::text::LayoutSection;
use eframe::egui::text::TextFormat;
use grid_build::{Damage, Geometry, build_frame};
use grid_frame::{CellStyle, CellView, GridFrame};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Medio ciclo de parpadeo (encendido o apagado), el mismo valor que usa Windows por defecto.
pub(crate) const BLINK: Duration = Duration::from_millis(530);

/// Margen a la izquierda del texto: ahí va la barra de color de cada bloque.
const GUTTER: f32 = 16.0;
/// Aire entre el texto y los bordes de la ventana (arriba, derecha y abajo).
const PADDING: f32 = 10.0;

/// Borde de arriba de cada fila en pantalla. Antes de cada fila de `gap_rows` (prompts de bloques)
/// se deja `gap` de aire, salvo en la fila 0. Las filas con `hidden[fila]` (salida de un bloque
/// colapsado) no ocupan lugar. El `gap` tiene que venir de `fit_gap`: si no, las filas de abajo
/// pueden quedar fuera del panel.
fn row_tops(cell_h: f32, gap: f32, gap_rows: &[usize], hidden: &[bool], top: f32) -> Vec<f32> {
    let mut y = top;
    let mut tops = Vec::with_capacity(hidden.len());
    for (row, &is_hidden) in hidden.iter().enumerate() {
        if row > 0 && gap_rows.contains(&row) {
            y += gap;
        }
        tops.push(y);
        if !is_hidden {
            y += cell_h;
        }
    }
    tops
}

/// El aire entre bloques que cabe de verdad. La grilla (y la shell) usan todo el alto del panel,
/// así que el aire solo puede ocupar lo que sobra hasta `last_used`, la última fila con algo
/// que ver (texto o cursor). Con la pantalla llena, el aire se achica en vez de cortar filas.
fn fit_gap(
    cell_h: f32,
    gap: f32,
    gap_rows: &[usize],
    hidden: &[bool],
    last_used: usize,
    height: f32,
) -> f32 {
    let used = &hidden[..hidden.len().min(last_used + 1)];
    let gaps = (1..used.len()).filter(|r| gap_rows.contains(r)).count();
    if gaps == 0 {
        return gap;
    }
    let shown = used.iter().filter(|&&is_hidden| !is_hidden).count();
    let spare = height - shown as f32 * cell_h;
    gap.min((spare / gaps as f32).floor()).max(0.0)
}

/// Las celdas de una fila de la pantalla (contando el scroll), sin copiar las demás. Para buscar
/// de abajo hacia arriba se suele parar en las primeras filas.
fn screen_row<T: alacritty_terminal::event::EventListener>(
    term: &alacritty_terminal::Term<T>,
    row: usize,
) -> Vec<&Cell> {
    use alacritty_terminal::grid::Dimensions;
    let grid = term.grid();
    let line = Line(row as i32 - grid.display_offset() as i32);
    let cells = &grid[line];
    (0..grid.columns()).map(|col| &cells[Column(col)]).collect()
}

/// ¿La celda no pinta nada? (un espacio sin fondo ni líneas).
fn is_blank(cell: &Cell) -> bool {
    cell.c == ' '
        && cell.bg == Color::Named(NamedColor::Background)
        && !cell
            .flags
            .intersects(Flags::INVERSE | Flags::ALL_UNDERLINES | Flags::STRIKEOUT)
}

/// Cómo meter un glifo que avanza `advance` en un hueco de ancho `slot`: (escala, margen
/// izquierdo). None si ya mide justo lo que su hueco.
fn glyph_fit(advance: f32, slot: f32) -> Option<(f32, f32)> {
    if (advance - slot).abs() < 0.01 {
        None
    } else if advance > slot {
        Some((slot / advance, 0.0))
    } else {
        Some((1.0, (slot - advance) / 2.0))
    }
}

/// El ancho de cada glifo no ASCII ya medido, por fuente. Se vacía si cambia el estilo.
type GlyphWidths = HashMap<(u64, char), f32>;

/// Lo que guarda el dibujo con egui entre frames, para no rehacer las filas que no cambiaron.
#[derive(Default)]
pub(super) struct EguiGrid {
    /// Las formas ya armadas de cada fila, por su clave (`RowView::key`), con la fila en (0, 0).
    painted_rows: HashMap<u64, Arc<Vec<egui::Shape>>>,
    glyph_widths: GlyphWidths,
    /// El `GridFrame::style_key` con que se armaron: si cambia, se tiran.
    style: u64,
    /// Cuánto del atlas de glifos estaba usado (ver `paint_grid_egui`).
    atlas_fill: f32,
}

/// Un glifo que se dibuja aparte, en su propia columna.
struct LooseGlyph {
    c: char,
    font: egui::FontId,
    color: egui::Color32,
    /// Desde el borde izquierdo de la celda.
    dx: f32,
    scaled: bool,
}

/// Agrega a la fila el carácter de una celda que ocupa `cells` columnas de ancho `cell_w`.
///
/// egui avanza el texto según lo que mida cada glifo. Los que vienen de una fuente de respaldo
/// (⏵, emoji, CJK) no miden un número exacto de celdas: corren el resto de la fila y las últimas
/// columnas quedan fuera del panel. A esos se les deja el hueco con espacios y se devuelven para
/// dibujarlos aparte, achicados si no caben.
fn push_cell(
    ctx: &egui::Context,
    widths: &mut GlyphWidths,
    job: &mut LayoutJob,
    c: char,
    format: TextFormat,
    cells: usize,
    cell_w: f32,
) -> Option<LooseGlyph> {
    // El ASCII es de la fuente monoespaciada: ya mide una celda.
    let fit = if c.is_ascii() {
        None
    } else {
        // Medirlo toma el candado de las fuentes, y la interfaz de un agente tiene cientos de `─`.
        // `FontId` no es `Eq` (lleva un f32): va su hash.
        let mut font = DefaultHasher::new();
        format.font_id.hash(&mut font);
        let advance = *(widths.entry((font.finish(), c)))
            .or_insert_with(|| ctx.fonts_mut(|fonts| fonts.glyph_width(&format.font_id, c)));
        glyph_fit(advance, cells as f32 * cell_w)
    };
    let Some((scale, dx)) = fit else {
        push_char(job, c, format);
        return None;
    };
    let mut font = format.font_id.clone();
    font.size *= scale;
    let color = format.color;
    for _ in 0..cells {
        push_char(job, ' ', format.clone());
    }
    Some(LooseGlyph {
        c,
        font,
        color,
        dx,
        scaled: scale < 1.0,
    })
}

/// Lo que cambia cómo se dibuja cualquier fila: si cambia, lo guardado ya no sirve.
fn grid_style_key(settings: &FontSettings, ppp: f32, cell: egui::Vec2, text_dy: f32) -> u64 {
    let mut h = DefaultHasher::new();
    settings.family.hash(&mut h);
    for f in [settings.size, ppp, cell.x, cell.y, text_dy] {
        f.to_bits().hash(&mut h);
    }
    // El fondo del tema decide qué celdas pintan el suyo.
    theme().bg.hash(&mut h);
    h.finish()
}

/// Las formas de una fila (fondos, bloques, texto y glifos sueltos) con su esquina en (0, 0),
/// en el orden que fija el encabezado de `grid_frame`. La medida y las fuentes salen de `frame`.
fn build_row(
    ctx: &egui::Context,
    cells: &[CellView],
    frame: &GridFrame,
    widths: &mut GlyphWidths,
) -> Vec<egui::Shape> {
    let GridFrame {
        cell,
        text_dy,
        pixels_per_point: ppp,
        ref font,
        ref bold_font,
        default_bg,
        ..
    } = *frame;
    let mut shapes = Vec::new();
    let mut text = LayoutJob::default();
    let mut loose = Vec::new();
    for (col, c) in cells.iter().enumerate() {
        let CellView { fg, bg, style, .. } = *c;
        let width = if style.contains(CellStyle::WIDE) {
            2
        } else {
            1
        };
        let min = egui::pos2(col as f32 * cell.x, 0.0);
        let slot = egui::Rect::from_min_size(min, egui::vec2(width as f32 * cell.x, cell.y));
        if bg != default_bg {
            shapes.push(egui::Shape::rect_filled(slot, 0.0, bg));
        }
        if style.contains(CellStyle::SPACER) {
            continue;
        }
        let line = |on: bool| {
            if on {
                egui::Stroke::new(1.0, fg)
            } else {
                egui::Stroke::NONE
            }
        };
        let format = TextFormat {
            font_id: if style.contains(CellStyle::BOLD) {
                bold_font.clone()
            } else {
                font.clone()
            },
            color: fg,
            italics: style.contains(CellStyle::ITALIC),
            underline: line(style.contains(CellStyle::UNDERLINE)),
            strikethrough: line(style.contains(CellStyle::STRIKE)),
            ..Default::default()
        };
        let blocks = block_rects(c.c, slot);
        if !blocks.is_empty() {
            for rect in blocks {
                shapes.push(egui::Shape::rect_filled(rect.round_to_pixels(ppp), 0.0, fg));
            }
            for _ in 0..width {
                push_char(&mut text, ' ', format.clone());
            }
            continue;
        }
        let glyph = push_cell(ctx, widths, &mut text, c.c, format, width, cell.x);
        loose.extend(glyph.map(|glyph| (col, glyph)));
    }
    let galley = ctx.fonts_mut(|f| f.layout_job(text));
    shapes.push(egui::Shape::galley(
        egui::pos2(0.0, text_dy),
        galley,
        theme().fg,
    ));
    for (col, glyph) in loose {
        let galley = ctx.fonts_mut(|f| f.layout_no_wrap(glyph.c.into(), glyph.font, glyph.color));
        // El achicado se centra en la fila; el resto va a la altura del texto.
        let dy = if glyph.scaled {
            ((cell.y - galley.size().y) / 2.0).round()
        } else {
            text_dy
        };
        let pos = egui::pos2(col as f32 * cell.x + glyph.dx, dy);
        shapes.push(egui::Shape::galley(pos, galley, glyph.color));
    }
    shapes
}

/// Dibuja la grilla con formas de egui, que egui tesela en la CPU en cada frame: el camino de
/// siempre, y el de respaldo cuando no hay GPU propia. Solo lee `frame`.
///
/// Cada fila se arma una vez y se reusa mientras no cambie su clave (sus celdas ya resueltas y el
/// estilo). Así un frame en que solo gira un spinner no rehace las otras filas. Las formas se
/// guardan con la fila en (0, 0) y se mueven a su lugar; van por contenido, así que sirven también
/// cuando la fila sube al hacer scroll.
pub(super) fn paint_grid_egui(painter: &egui::Painter, frame: &GridFrame, cache: &mut EguiGrid) {
    let ctx = painter.ctx();
    let painter = painter.with_clip_rect(frame.clip);
    // Cuando el atlas de glifos se llena, egui lo vacía y lo vuelve a armar: las filas guardadas
    // apuntarían a glifos que ya no están ahí. Se nota en que se vació.
    let fill = ctx.fonts_mut(|f| f.font_atlas_fill_ratio());
    let atlas_reset = fill < cache.atlas_fill;
    cache.atlas_fill = fill;
    if frame.style_key != cache.style || atlas_reset {
        cache.style = frame.style_key;
        cache.painted_rows.clear();
        cache.glyph_widths.clear();
    }
    let mut painted = HashMap::with_capacity(frame.rows.len());
    for row in &frame.rows {
        let shapes = match cache.painted_rows.remove(&row.key) {
            Some(shapes) => shapes,
            None => match painted.get(&row.key) {
                Some(shapes) => Arc::clone(shapes),
                None => Arc::new(build_row(ctx, &row.cells, frame, &mut cache.glyph_widths)),
            },
        };
        let shift = egui::vec2(frame.left, row.top);
        painter.extend(shapes.iter().map(|shape| {
            let mut shape = shape.clone();
            shape.translate(shift);
            shape
        }));
        painted.insert(row.key, shapes);
    }
    cache.painted_rows = painted;
}

/// Qué fila hay en la altura `y`. El aire entre bloques cuenta como parte de la fila de arriba.
fn row_at(tops: &[f32], y: f32) -> usize {
    tops.partition_point(|&t| t <= y).saturating_sub(1)
}

/// Color de un bloque según su estado: verde bien, rojo error, amarillo corriendo, gris escribiendo.
pub(super) fn status_color(status: Status) -> egui::Color32 {
    let mono = theme().mono; // monocromo: solo un fallo lleva color
    match status {
        Status::Editing => theme().ansi[8],
        Status::Running(_) if mono => theme().fg,
        Status::Running(_) => theme().ansi[3],
        Status::Done(Some(0), _) | Status::Done(None, _) if mono => theme().ansi[8],
        Status::Done(Some(0), _) | Status::Done(None, _) => theme().ansi[2],
        Status::Done(Some(_), _) => theme().ansi[1],
    }
}

/// Margen a los lados del texto en la etiqueta del bloque y en sus botones.
const CHIP_PAD: f32 = 6.0;
const CHIP_RADIUS: f32 = 4.0;

/// La fila donde va la etiqueta de un bloque: la primera de `rows` (fila, dónde termina su
/// texto) que deja aire antes de `left`, donde empieza la etiqueta. None = ninguna.
fn label_row(mut rows: impl Iterator<Item = (usize, f32)>, left: f32) -> Option<usize> {
    rows.find(|&(_, end)| end + 12.0 <= left)
        .map(|(row, _)| row)
}

/// Texto de la etiqueta de la derecha: "✓ 120 ms", "✗ 3 · 1.2 s", "● 4.0 s" mientras corre.
fn status_label(status: Status) -> Option<String> {
    Some(match status {
        Status::Editing => return None,
        Status::Running(t) => format!("● {}", format_duration(t)),
        Status::Done(Some(0) | None, t) => format!("✓ {}", format_duration(t)),
        Status::Done(Some(code), t) => format!("✗ {code} · {}", format_duration(t)),
    })
}

/// Agrega un carácter al LayoutJob. Si tiene el mismo estilo que el anterior, extiende esa sección:
/// así egui maneja unos pocos tramos por fila en vez de una sección por letra.
pub(crate) fn push_char(job: &mut LayoutJob, c: char, format: TextFormat) {
    let start = ByteIndex(job.text.len());
    job.text.push(c);
    let end = ByteIndex(job.text.len());
    match job.sections.last_mut() {
        Some(s) if s.format == format => s.byte_range.end = end,
        _ => job.sections.push(LayoutSection {
            leading_space: 0.0,
            byte_range: start..end,
            format,
        }),
    }
}

/// Bloques (▀▄█▌▐▛▜…) como rectángulos que llenan la celda: con letras quedan huecos por el interlineado.
fn block_rects(c: char, cell: egui::Rect) -> Vec<egui::Rect> {
    let part = |x0: f32, y0: f32, x1: f32, y1: f32| {
        egui::Rect::from_min_max(cell.lerp_inside([x0, y0]), cell.lerp_inside([x1, y1]))
    };
    let n = c as u32;
    match n {
        0x2580 => vec![part(0.0, 0.0, 1.0, 0.5)],
        0x2581..=0x2588 => vec![part(0.0, 1.0 - (n - 0x2580) as f32 / 8.0, 1.0, 1.0)],
        0x2589..=0x258F => vec![part(0.0, 0.0, (0x2590 - n) as f32 / 8.0, 1.0)],
        0x2590 => vec![part(0.5, 0.0, 1.0, 1.0)],
        0x2594 => vec![part(0.0, 0.0, 1.0, 0.125)],
        0x2595 => vec![part(0.875, 0.0, 1.0, 1.0)],
        0x2596..=0x259F => {
            let quads = [4, 8, 1, 13, 9, 7, 11, 2, 6, 14][(n - 0x2596) as usize];
            [(1, 0.0, 0.0), (2, 0.5, 0.0), (4, 0.0, 0.5), (8, 0.5, 0.5)]
                .into_iter()
                .filter(|(bit, ..)| quads & bit != 0)
                .map(|(_, x, y)| part(x, y, x + 0.5, y + 0.5))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// ¿El cursor está en su fase "encendida"? Alterna cada BLINK desde `since` (el último input).
pub(crate) fn cursor_on(blinking: bool, since: Duration) -> bool {
    !blinking || (since.as_millis() / BLINK.as_millis()).is_multiple_of(2)
}

/// Un bloque tal como se ve ahora en pantalla.
#[derive(Clone, Copy)]
struct BlockView {
    /// Posición en `Blocks::list`.
    index: usize,
    status: Status,
    /// Primera y última fila visible del bloque (inclusive).
    first: usize,
    last: usize,
    /// ¿Se ve el prompt? (si no, el bloque empezó más arriba de la pantalla).
    prompt_visible: bool,
    /// Primera fila visible de la salida, si se ve.
    output_row: Option<usize>,
    collapsed: bool,
    output_lines: usize,
}

/// Algo que se pidió sobre un bloque (con el mouse o el teclado).
pub(super) enum BlockAction {
    CopyCommand(usize),
    CopyOutput(usize),
    ToggleCollapse(usize),
}

/// Cuánto se ve un aviso antes de irse solo, y el último tramo en que se desvanece.
const TOAST_SECS: f32 = 5.0;
const TOAST_FADE: f32 = 0.3;
/// Más grande que el texto de la terminal: un aviso se tiene que leer de un vistazo.
const TOAST_FONT: f32 = 15.0;

/// El aviso breve ("Salida copiada"), abajo al centro de `area`, durante `TOAST_SECS`.
/// Va en una capa por encima de las ventanas y los overlays (`Order::Tooltip`): si no, queda
/// atenuado detrás del fondo de la ventana del orquestador. Tiene una X: devuelve true si la
/// persona la cerró, y quien llama borra el aviso.
pub(super) fn draw_toast(ctx: &egui::Context, area: egui::Rect, toast: &(String, Instant)) -> bool {
    let (text, since) = toast;
    let elapsed = since.elapsed().as_secs_f32();
    if elapsed >= TOAST_SECS {
        return false;
    }
    let alpha = ((TOAST_SECS - elapsed) / TOAST_FADE).min(1.0);
    let light = theme().is_light();
    // Sube a su lugar al aparecer. El id es de este aviso: uno nuevo vuelve a entrar.
    let shown = motion::entrance(ctx, egui::Id::unique(("aviso", since)));
    let pos = egui::pos2(area.center().x, area.max.y - 24.0 + 10.0 * (1.0 - shown));
    let closed = egui::Area::new(egui::Id::unique("aviso-inferior"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fade_in(false)
        .show(ctx, |ui| {
            // Como mucho el 60% del área: un mensaje largo salta de línea en vez de salirse.
            ui.set_max_width(area.width() * 0.6);
            ui.set_opacity(alpha * shown);
            let shadow = egui::epaint::Shadow {
                offset: [0, 6],
                blur: 18,
                spread: 0,
                color: egui::Color32::from_black_alpha(if light { 40 } else { 110 }),
            };
            egui::Frame::new()
                .fill(theme().sidebar())
                .stroke(egui::Stroke::new(1.0, theme().line()))
                .corner_radius(10.0)
                .shadow(shadow)
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let label = egui::RichText::new(text.as_str())
                            .font(medium(TOAST_FONT))
                            .color(theme().fg);
                        ui.add(egui::Label::new(label).wrap());
                        ui.add_space(12.0);
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                        icon_button(ui, rect, ui.scope_id().with("cerrar"), Icon::Close)
                            .on_hover_text(t("Cerrar"))
                            .clicked()
                    })
                    .inner
                })
                .inner
        })
        .inner;
    // Quieto no pide frames hasta que empieza a irse; desde ahí, todos, para que se vaya suave.
    let still = TOAST_SECS - TOAST_FADE - elapsed;
    ctx.request_repaint_after(Duration::from_secs_f32(still.max(0.0)));
    closed
}

impl Session {
    /// Bloques que se ven ahora, de arriba hacia abajo.
    /// En apps de pantalla completa (vim, less) no hay bloques: la pantalla alternativa no tiene prompts.
    fn block_views(&self) -> Vec<BlockView> {
        if self.term.mode().contains(TermMode::ALT_SCREEN) {
            return Vec::new();
        }
        let lines = visible_logical_lines(&self.term);
        let cursor_line = logical_line(&self.term, self.term.grid().cursor.point.line);
        let views = self
            .blocks
            .list
            .iter()
            .enumerate()
            .filter_map(|(index, block)| {
                let span = block.span(cursor_line);
                let (first, last) = visible_rows_of(&lines, span)?;
                let output_row = block
                    .output
                    .and_then(|out| visible_rows_of(&lines, (out, span.1)))
                    .map(|(row, _)| row);
                Some(BlockView {
                    index,
                    status: block.status(),
                    first,
                    last,
                    prompt_visible: lines[first] == block.prompt,
                    output_row,
                    collapsed: block.collapsed,
                    output_lines: block.output_lines(),
                })
            });
        views.collect()
    }

    /// Aplica lo que se pidió sobre un bloque: copiar (con aviso) o colapsar/expandir.
    pub(super) fn apply_block_action(&mut self, ctx: &egui::Context, action: BlockAction) {
        let (text, what) = match action {
            BlockAction::ToggleCollapse(i) => {
                if let Some(block) = self.blocks.list.get_mut(i) {
                    block.collapsed = !block.collapsed;
                }
                return;
            }
            BlockAction::CopyCommand(i) => {
                let text = self.blocks.list.get(i).map(|b| b.command.clone());
                (text, t("Comando copiado"))
            }
            BlockAction::CopyOutput(i) => {
                let text = self
                    .blocks
                    .list
                    .get(i)
                    .and_then(|b| b.output_text(&self.term));
                (text, t("Salida copiada"))
            }
        };
        self.toast = Some(match text {
            Some(text) => {
                ctx.copy_text(text);
                what.into()
            }
            None => t("Esa salida ya no está en el historial").into(),
        });
    }

    /// Grilla, cursor, selección y menú de clic derecho.
    /// `menu_open`: la ventana de configuración está abierta (el teclado y la rueda son para ella).
    /// `active`: es el panel con el foco (los otros splits muestran el cursor hueco).
    /// Devuelve true si se pidió abrir la configuración desde el menú de clic derecho.
    pub(super) fn draw(
        &mut self,
        ui: &mut egui::Ui,
        settings: &FontSettings,
        menu_open: bool,
        active: bool,
    ) -> bool {
        let mut open_menu = false;
        egui::Frame::central_panel(ui.style())
            .fill(surface(theme().bg)) // semitransparente con Mica o acrílico
            .corner_radius(super::PANE_RADIUS)
            .show(ui, |ui| {
                let size = settings.size;
                // Fuente monoespaciada: todas las letras miden lo mismo, así que 'M' sirve de celda.
                let font = egui::FontId::new(size, egui::FontFamily::Monospace);
                let bold_font = egui::FontId::new(size, bold_family());
                let (width, text_height) = ui
                    .ctx()
                    .fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
                // Interlineado: la fila es más alta que la letra y la letra va centrada en ella.
                // Redondeado a píxeles enteros para que las fuentes pixeladas no se vean borrosas.
                // Píxeles de la pantalla, no puntos: con escala 150 % un punto es 1,5 píxeles.
                let ppp = ui.ctx().pixels_per_point();
                let to_pixels = |points: f32| (points * ppp).round() / ppp;
                let cell = egui::vec2(width, to_pixels(text_height * settings.line_height));
                let text_dy = to_pixels((cell.y - text_height) / 2.0);
                let margins = egui::vec2(GUTTER + PADDING, 2.0 * PADDING);
                let grid = if self.hold_grid {
                    self.grid
                } else {
                    grid_size(ui.available_size() - margins, cell)
                };
                if grid != self.grid {
                    self.grid = grid;
                    // La grilla y la shell tienen que coincidir: si no, la shell corta líneas donde no debe.
                    self.term.resize(term_size(grid));
                    let _ = self.shell.master.resize(pty_size(grid));
                    // El programa se redibuja al nuevo tamaño: eso no es que esté trabajando.
                    self.poke();
                }

                // `area` = toda la superficie (para el mouse); `rect` = donde va el texto, después del margen.
                let (area, response) =
                    ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                let rect = egui::Rect::from_min_max(
                    area.min + egui::vec2(GUTTER, PADDING),
                    area.max - egui::vec2(PADDING, PADDING),
                );

                // El teclado es de la terminal, como en un cuadro de texto. Sin esto, egui usa Tab para
                // mover el foco entre botones: al autocompletar con Tab, el foco caía en "+ Nueva pestaña"
                // y el Enter siguiente lo "apretaba". Con el menú o la paleta abiertos, el foco es de ellos.
                if active && !menu_open {
                    response.request_focus();
                    let keys = egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    };
                    ui.memory_mut(|m| m.set_focus_lock_filter(response.id, keys));
                }

                // ¿La app pidió el mouse? (vim, btop, lazygit…) Shift+mouse sigue seleccionando, como en otras terminales.
                let mode = *self.term.mode();
                let shift = ui.input(|i| i.modifiers.shift);
                let mouse_mode = mode.intersects(TermMode::MOUSE_MODE) && !shift && !menu_open;
                let sgr = mode.contains(TermMode::SGR_MOUSE);
                let cell_at = |pos| {
                    let (point, _) = pixel_to_point(pos, rect.min, cell, grid, 0);
                    (point.column.0, point.line.0 as usize)
                };
                let mut report = Vec::new();

                // Rueda del mouse: positivo = hacia arriba (historial más viejo).
                // Con el menú abierto, la rueda es para su lista de fuentes.
                // Con splits, la rueda es solo para el panel que está bajo el mouse.
                let hover = ui.input(|i| i.pointer.hover_pos());
                let delta = if menu_open || !hover.is_some_and(|p| area.contains(p)) {
                    0.0
                } else {
                    ui.input(|i| i.smooth_scroll_delta.y)
                };
                let lines = scroll_lines(&mut self.scroll_acc, delta, cell.y);
                if lines != 0 {
                    let alt_scroll = TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL;
                    if let (true, Some(pos)) = (mouse_mode, hover) {
                        // La app recibe la rueda como botones 64 (arriba) y 65 (abajo).
                        let (col, row) = cell_at(pos);
                        let button = if lines > 0 { 64 } else { 65 };
                        for _ in 0..lines.unsigned_abs() {
                            report.extend(mouse_report(button, col, row, true, sgr));
                        }
                    } else if mode.contains(alt_scroll) {
                        // Apps de pantalla completa sin mouse (less, man): la rueda se vuelve flechas.
                        let arrow: &[u8] = if lines > 0 { b"\x1b[A" } else { b"\x1b[B" };
                        report.extend(arrow.repeat(lines.unsigned_abs() as usize));
                    } else {
                        self.term.scroll_display(Scroll::Delta(lines));
                    }
                }

                if mouse_mode {
                    let mods = ui.input(|i| i.modifiers);
                    let extra = 8 * mods.alt as u8 + 16 * mods.ctrl as u8;
                    for event in ui.input(|i| i.events.clone()) {
                        match event {
                            // Apretar adentro de la terminal; soltar se informa aunque sea afuera.
                            egui::Event::PointerButton {
                                pos,
                                button,
                                pressed,
                                ..
                            } if area.contains(pos)
                                || (!pressed && self.mouse_button.is_some()) =>
                            {
                                let code = match button {
                                    egui::PointerButton::Primary => 0,
                                    egui::PointerButton::Middle => 1,
                                    egui::PointerButton::Secondary => 2,
                                    _ => continue,
                                };
                                self.mouse_button = pressed.then_some(code);
                                let (col, row) = cell_at(pos);
                                report.extend(mouse_report(code + extra, col, row, pressed, sgr));
                            }
                            egui::Event::PointerMoved(pos) if area.contains(pos) => {
                                let at = cell_at(pos);
                                // Solo al cambiar de celda: moverse dentro de la misma no le dice nada nuevo a la app.
                                if self.mouse_cell == Some(at) {
                                    continue;
                                }
                                self.mouse_cell = Some(at);
                                let drag = TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION;
                                let code = match self.mouse_button {
                                    Some(b) if mode.intersects(drag) => b + 32, // arrastrando
                                    None if mode.contains(TermMode::MOUSE_MOTION) => 3 + 32, // moverse sin botón
                                    _ => continue,
                                };
                                report.extend(mouse_report(code + extra, at.0, at.1, true, sgr));
                            }
                            _ => {}
                        }
                    }
                }
                if !report.is_empty() {
                    // Por `write`: lo que el programa redibuje al mover el mouse es reacción.
                    self.write(&report);
                }

                // --- Dónde va cada fila: con aire antes de cada bloque ---
                let views = self.block_views();
                // Quiet air between prompts — enough to breathe, not a hard separator.
                let wanted_gap = (cell.y * 0.25).round();
                let gap_rows: Vec<usize> = views
                    .iter()
                    .filter(|v| v.prompt_visible)
                    .map(|v| v.first)
                    .collect();
                let rows = grid.1 as usize;
                // La salida de los bloques colapsados no ocupa lugar.
                let mut hidden = vec![false; rows];
                for view in views.iter().filter(|v| v.collapsed) {
                    if let Some(out) = view.output_row {
                        hidden[out..=view.last].fill(true);
                    }
                }
                let offset = self.term.grid().display_offset();
                let cursor_row = self.term.grid().cursor.point.line.0 + offset as i32;
                let last_text = (0..rows).rev().find(|&row| {
                    let cells = screen_row(&self.term, row);
                    !cells.iter().all(|c| is_blank(c))
                });
                let last_cursor = usize::try_from(cursor_row).ok().filter(|&r| r < rows);
                let last_used = last_text.max(last_cursor).unwrap_or(0);
                let gap = fit_gap(
                    cell.y,
                    wanted_gap,
                    &gap_rows,
                    &hidden,
                    last_used,
                    rect.height(),
                );
                let tops = row_tops(cell.y, gap, &gap_rows, &hidden, rect.min.y);
                let row_bottom = |row: usize| tops[row] + if hidden[row] { 0.0 } else { cell.y };

                // Bloque bajo el mouse: para sus botones y para el menú de clic derecho.
                let hovered = hover
                    .filter(|pos| area.contains(*pos) && !mouse_mode)
                    .and_then(|pos| {
                        let row = row_at(&tops, pos.y);
                        views
                            .iter()
                            .find(|v| (v.first..=v.last).contains(&row))
                            .copied()
                    });
                if response.secondary_clicked() {
                    self.context_block = hovered.map(|v| v.index);
                }
                let mut actions = Vec::new();
                let marked = self.marked_block;

                // Clic derecho: acciones del bloque (si hay uno ahí), copiar, pegar y configuración.
                if !mouse_mode {
                    response.context_menu(|ui| {
                        let block = self
                            .context_block
                            .and_then(|i| Some((i, self.blocks.list.get(i)?)));
                        if let Some((i, block)) =
                            block.filter(|(_, b)| matches!(b.status(), Status::Done(..)))
                        {
                            if ui.button(t("Copiar comando")).clicked() {
                                actions.push(BlockAction::CopyCommand(i));
                                ui.close();
                            }
                            if ui.button(t("Copiar salida")).clicked() {
                                actions.push(BlockAction::CopyOutput(i));
                                ui.close();
                            }
                            let toggle = if block.collapsed {
                                t("Expandir bloque")
                            } else {
                                t("Colapsar bloque")
                            };
                            if ui.button(toggle).clicked() {
                                actions.push(BlockAction::ToggleCollapse(i));
                                ui.close();
                            }
                            ui.separator();
                        }
                        let has_selection = self.term.selection.is_some();
                        if ui
                            .add_enabled(has_selection, egui::Button::new(t("Copiar")))
                            .clicked()
                        {
                            self.copy_selection(ui.ctx());
                            ui.close();
                        }
                        if ui.button(t("Pegar")).clicked() {
                            ui.ctx()
                                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button(format!(
                                "{}{}",
                                t("Dividir a la derecha"),
                                keys!("   ", "+Shift+D", "")
                            ))
                            .clicked()
                        {
                            self.split_request = Some(true);
                            ui.close();
                        }
                        if ui
                            .button(format!(
                                "{}{}",
                                t("Dividir hacia abajo"),
                                keys!("   ", "+Shift+E", "")
                            ))
                            .clicked()
                        {
                            self.split_request = Some(false);
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button(format!("{}{}", t("Configuración…"), keys!("   ", "+,", "")))
                            .clicked()
                        {
                            open_menu = true;
                            ui.close();
                        }
                    });
                }

                // --- Selección con el mouse ---
                // El mouse está en coordenadas "con aire"; se pasan a una grilla pareja antes de buscar la celda.
                let to_point = |pos: egui::Pos2| {
                    let row = row_at(&tops, pos.y);
                    let dy = (pos.y - tops[row]).clamp(0.0, cell.y - 0.01);
                    let even = egui::pos2(pos.x, rect.min.y + row as f32 * cell.y + dy);
                    pixel_to_point(even, rect.min, cell, grid, offset)
                };
                // Ctrl + mouse (Cmd en Mac) sobre un link o una ruta: se subraya y el clic la abre.
                let command = ui.input(|i| i.modifiers.command);
                let link = hover
                    .filter(|p| command && !mouse_mode && rect.contains(*p))
                    .and_then(|pos| {
                        let row = row_at(&tops, pos.y);
                        let col = ((pos.x - rect.min.x) / cell.x) as usize;
                        let cells = screen_row(&self.term, row);
                        let cells = Some(&cells).filter(|c| col < c.len())?;
                        let (cols, link) = crate::links::link_at(cells, col, self.cwd.as_deref())?;
                        Some((row, cols, link))
                    });
                if link.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let underline = link.as_ref().map(|(row, cols, _)| (*row, cols.clone()));
                if let (true, Some((_, _, link))) = (response.clicked(), link) {
                    crate::links::open(link);
                } else if let (false, Some(pos)) = (mouse_mode, response.interact_pointer_pos()) {
                    let (point, side) = to_point(pos);
                    let start = |ty| Some(Selection::new(ty, point, side));
                    if response.triple_clicked() {
                        self.term.selection = start(SelectionType::Lines); // línea completa
                    } else if response.double_clicked() {
                        self.term.selection = start(SelectionType::Semantic); // palabra
                    } else if response.drag_started() {
                        // egui detecta el arrastre tras unos píxeles: la selección empieza donde apretaste.
                        let pressed = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
                        let (origin, origin_side) = to_point(pressed);
                        let mut selection =
                            Selection::new(SelectionType::Simple, origin, origin_side);
                        selection.update(point, side);
                        self.term.selection = Some(selection);
                    } else if response.dragged() {
                        if let Some(selection) = &mut self.term.selection {
                            selection.update(point, side);
                        }
                    } else if response.clicked() {
                        self.term.selection = None; // clic simple: deseleccionar
                    }
                }

                // Recortado a la zona del texto: nada pisa el margen de arriba ni el de abajo.
                let clip = egui::Rect::from_x_y_ranges(area.x_range(), rect.y_range());
                let painter = ui.painter().with_clip_rect(clip);

                // --- Bloques: debajo del texto van el tinte, el separador y la barra de color ---
                let rows_rect = |first: usize, last: usize| {
                    egui::Rect::from_x_y_ranges(area.x_range(), tops[first]..=row_bottom(last))
                };
                for view in &views {
                    let BlockView {
                        status,
                        first,
                        last,
                        ..
                    } = *view;
                    let r = rows_rect(first, last);
                    let failed = matches!(status, Status::Done(Some(code), _) if code != 0);
                    // Continuous stream: no card borders — only hover, fail tint, and a thin status rail.
                    if marked == Some(view.index) {
                        painter.rect_filled(r, 4.0, theme().hover());
                        let stroke = egui::Stroke::new(1.0, theme().accent());
                        painter.rect_stroke(r.shrink(1.0), 4.0, stroke, egui::StrokeKind::Inside);
                    } else if hovered.is_some_and(|h| h.index == view.index) {
                        painter.rect_filled(r, 0.0, theme().hover());
                    }
                    if failed {
                        let red = theme().ansi[1];
                        let tint =
                            egui::Color32::from_rgba_unmultiplied(red.r(), red.g(), red.b(), 14);
                        painter.rect_filled(r, 0.0, tint);
                    }
                    let bar = egui::Rect::from_x_y_ranges(
                        area.min.x + 6.0..=area.min.x + 8.0,
                        r.min.y + 3.0..=r.max.y - 3.0,
                    );
                    painter.rect_filled(bar, 1.5, status_color(status));
                }

                // --- La grilla: primero la foto (qué se ve, ya resuelto) y después su dibujo ---
                let geometry = Geometry {
                    left: rect.min.x,
                    cell,
                    text_dy,
                    pixels_per_point: ppp,
                    font: font.clone(),
                    bold_font: bold_font.clone(),
                    style_key: grid_style_key(settings, ppp, cell, text_dy),
                    clip,
                    tops: &tops,
                    hidden: &hidden,
                };
                let damage = Damage::take(&mut self.term);
                let frame = build_frame(&self.term, geometry, &damage, &mut self.grid_cache);
                // En la GPU si se pidió y está sana; si falla, `gpu::healthy` queda en false y desde
                // el frame siguiente se vuelve a egui sin que se note más que un frame.
                if crate::renderer::grid_wants_gpu() && gpu::healthy() {
                    gpu::paint(&painter, egui::Id::unique(("grilla", self.id)), &frame);
                } else {
                    paint_grid_egui(&painter, &frame, &mut self.egui_grid);
                }
                if let Some((row, cols)) = underline {
                    let x = |c: usize| rect.min.x + c as f32 * cell.x;
                    let y = tops[row] + text_dy + text_height;
                    painter.hline(
                        x(cols.start)..=x(cols.end),
                        y,
                        egui::Stroke::new(1.0, theme().ansi[4]),
                    );
                }

                // --- Bloques: encima del texto, la etiqueta con el resultado y lo que tardó ---
                let small = egui::FontId::new(size * 0.8, egui::FontFamily::Monospace);
                let mut running = false;
                for view in views.iter().filter(|v| v.prompt_visible) {
                    let Some(mut label) = status_label(view.status) else {
                        continue;
                    };
                    running |= matches!(view.status, Status::Running(_));
                    let done = matches!(view.status, Status::Done(..));
                    if view.collapsed {
                        label = tf(
                            "▸ {n} líneas · {etiqueta}",
                            &[("n", &view.output_lines.to_string()), ("etiqueta", &label)],
                        );
                    }
                    let color = status_color(view.status);
                    let galley = painter.layout_no_wrap(label, small.clone(), color);
                    // Etiqueta y botones: el mismo alto, centrados en su fila.
                    let chip_height = (galley.size().y + 4.0).min(cell.y - 2.0);
                    let left = rect.max.x - 4.0 - galley.size().x - CHIP_PAD;
                    // Va en la primera fila del bloque cuyo texto no llega hasta ella: con un
                    // comando largo baja a su segunda línea (o a la salida) en vez de taparlo.
                    let text_end = |row: usize| {
                        screen_row(&self.term, row)
                            .iter()
                            .rposition(|c| c.c != ' ' && !is_spacer(c))
                            .map_or(rect.min.x, |col| rect.min.x + (col + 1) as f32 * cell.x)
                    };
                    let rows = (view.first..=view.last).filter(|&r| !hidden[r]);
                    let center_y = match label_row(rows.map(|r| (r, text_end(r))), left) {
                        Some(row) => tops[row] + cell.y / 2.0,
                        // Todas las filas llegan hasta el borde: al aire de arriba del bloque si
                        // hay, y si no, sobre el texto (con su fondo, se sigue leyendo).
                        None if view.first > 0 => tops[view.first] - gap / 2.0,
                        None => tops[view.first] + cell.y / 2.0,
                    };
                    let pill = egui::Rect::from_min_max(
                        egui::pos2(left, (center_y - chip_height / 2.0).round()),
                        egui::pos2(rect.max.x - 4.0 + CHIP_PAD, 0.0),
                    );
                    let pill = pill.with_max_y(pill.min.y + chip_height);
                    let pos = egui::pos2(
                        pill.min.x + CHIP_PAD,
                        pill.center().y - galley.size().y / 2.0,
                    );
                    // Clic en la etiqueta: colapsar o expandir el bloque.
                    let id = ui.scope_id().with(("bloque", view.index));
                    let click = ui.interact(pill, id, egui::Sense::click());
                    let border = if click.hovered() && done {
                        color
                    } else {
                        theme().line()
                    };
                    painter.rect_filled(pill, CHIP_RADIUS, theme().bg);
                    painter.rect_stroke(
                        pill,
                        CHIP_RADIUS,
                        egui::Stroke::new(1.0, border),
                        egui::StrokeKind::Inside,
                    );
                    painter.galley(pos, galley, color);
                    if done {
                        let tip = if view.collapsed {
                            t("Clic para expandir")
                        } else {
                            t("Clic para colapsar")
                        };
                        if click
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            actions.push(BlockAction::ToggleCollapse(view.index));
                        }
                    }

                    // Bloque terminado bajo el mouse o marcado: botones para copiar, a la izquierda
                    // de la etiqueta. Se dibujan como ella (mismo alto, borde y fondo), con el
                    // ícono de copiar y el texto en una sola línea.
                    let active = hovered.is_some_and(|h| h.index == view.index)
                        || marked == Some(view.index);
                    if done && active {
                        let mut right = pill.min.x - 4.0;
                        let buttons = [
                            (
                                t("salida"),
                                t("Copiar la salida"),
                                BlockAction::CopyOutput(view.index),
                            ),
                            (
                                t("comando"),
                                t("Copiar el comando"),
                                BlockAction::CopyCommand(view.index),
                            ),
                        ];
                        let icon = (chip_height - 6.0).clamp(8.0, 12.0);
                        for (text, tip, action) in buttons {
                            let galley =
                                painter.layout_no_wrap(text.into(), small.clone(), theme().fg);
                            let width = CHIP_PAD + icon + 4.0 + galley.size().x + CHIP_PAD;
                            let r = egui::Rect::from_min_max(
                                egui::pos2(right - width, pill.min.y),
                                egui::pos2(right, pill.max.y),
                            );
                            let response = ui.interact(r, id.with(text), egui::Sense::click());
                            let (fg, border) = if response.hovered() {
                                (theme().fg, theme().fg.gamma_multiply(0.5))
                            } else {
                                (theme().muted(), theme().line())
                            };
                            painter.rect_filled(r, CHIP_RADIUS, theme().bg);
                            painter.rect_stroke(
                                r,
                                CHIP_RADIUS,
                                egui::Stroke::new(1.0, border),
                                egui::StrokeKind::Inside,
                            );
                            let icon_center =
                                egui::pos2(r.min.x + CHIP_PAD + icon / 2.0, r.center().y);
                            paint_icon(&painter, Icon::Copy, icon_center, fg, icon);
                            let text_pos = egui::pos2(
                                r.min.x + CHIP_PAD + icon + 4.0,
                                r.center().y - galley.size().y / 2.0,
                            );
                            painter.galley(text_pos, galley, fg);
                            if response
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(tip)
                                .clicked()
                            {
                                actions.push(action);
                            }
                            right = r.min.x - 4.0;
                        }
                    }
                }
                if running {
                    // El reloj del comando que corre se actualiza solo (egui no repinta si nada cambia).
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                }

                // El cursor usa el color "Cursor" del Term (las apps pueden cambiarlo con OSC 12).
                let color = resolve(Color::Named(NamedColor::Cursor), self.term.colors());

                // --- Cursor ---
                let content = self.term.renderable_content();
                let (cursor, offset) = (content.cursor, content.display_offset);
                // Con splits, solo el panel activo tiene el cursor "vivo".
                let focused = active && ui.input(|i| i.focused);
                let blinking = self.term.cursor_style().blinking && focused;
                let since = self.blink_epoch.elapsed();
                if blinking {
                    // egui duerme si nada cambia: le pedimos despertar justo en el próximo cambio de fase.
                    let phase =
                        Duration::from_millis((since.as_millis() % BLINK.as_millis()) as u64);
                    ui.ctx().request_repaint_after(BLINK - phase);
                }
                // Sin foco, cursor hueco y fijo: se ve dónde estás, sin distraer.
                let shape = match cursor.shape {
                    CursorShape::Hidden => CursorShape::Hidden,
                    _ if !focused => CursorShape::HollowBlock,
                    shape => shape,
                };
                let row = cursor.point.line.0 + offset as i32;
                // Si scrolleaste hacia arriba (#12), el cursor puede quedar fuera de la vista.
                let in_view = (0..self.grid.1 as i32).contains(&row);
                // El asistente: el comando sugerido en gris desde el cursor, como si ya estuviera
                // escrito (va antes que el cursor: el bloque tapa su primera letra, como en fish),
                // y al lado del prompt, una tarjeta con la explicación y los botones.
                if in_view {
                    let x = rect.min.x + cursor.point.column.0 as f32 * cell.x;
                    let cursor_cell =
                        egui::Rect::from_min_size(egui::pos2(x, tops[row as usize]), cell);
                    if let Some(command) = self.ghost_command() {
                        let pos = cursor_cell.min + egui::vec2(0.0, text_dy);
                        painter.with_clip_rect(rect).text(
                            pos,
                            egui::Align2::LEFT_TOP,
                            command,
                            font.clone(),
                            theme().muted(),
                        );
                    }
                    self.draw_assist_card(ui, cursor_cell, rect);
                }
                if shape != CursorShape::Hidden && in_view && cursor_on(blinking, since) {
                    let x = rect.min.x + cursor.point.column.0 as f32 * cell.x;
                    let min = egui::pos2(x, tops[row as usize]);
                    let r = egui::Rect::from_min_size(min, cell);
                    let thin = 2.0;
                    match shape {
                        CursorShape::Block => {
                            // Bloque relleno y, encima, la letra que tapa con el color del fondo.
                            painter.rect_filled(r, 0.0, color);
                            let c = self.term.grid()[cursor.point].c;
                            let pos = r.min + egui::vec2(0.0, text_dy);
                            painter.text(pos, egui::Align2::LEFT_TOP, c, font.clone(), theme().bg);
                        }
                        CursorShape::Beam => {
                            painter.rect_filled(r.with_max_x(r.min.x + thin), 0.0, color);
                        }
                        CursorShape::Underline => {
                            painter.rect_filled(r.with_min_y(r.max.y - thin), 0.0, color);
                        }
                        _ => {
                            let stroke = egui::Stroke::new(1.0, color);
                            painter.rect_stroke(r, 0.0, stroke, egui::StrokeKind::Inside);
                        }
                    }
                }

                // Lo que se pidió sobre los bloques en este frame (botones, etiqueta o menú).
                for action in actions {
                    self.apply_block_action(ui.ctx(), action);
                }
            });
        open_menu
    }
}

// El contrato entre la grilla y los dos renderers, y quien lo arma desde el `Term`.
pub(crate) mod grid_build;
pub(crate) mod grid_frame;

// La grilla dibujada en la GPU: `Session::draw` la elige con `renderer::grid_wants_gpu`.
pub(crate) mod gpu;

#[cfg(test)]
mod frame_cost;

#[cfg(test)]
mod golden;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_label_goes_down_to_the_first_row_that_has_room() {
        // La etiqueta empieza en x = 500: la fila 3 llega hasta 495 (sin aire), la 4 hasta 120.
        let rows = [(3, 495.0), (4, 120.0), (5, 80.0)];
        assert_eq!(label_row(rows.into_iter(), 500.0), Some(4));
        // Un comando corto: se queda en su fila.
        assert_eq!(
            label_row([(3, 200.0), (4, 100.0)].into_iter(), 500.0),
            Some(3)
        );
        // Todas llenas: no hay fila.
        assert_eq!(label_row([(3, 600.0)].into_iter(), 500.0), None);
    }

    #[test]
    fn rows_leave_room_before_blocks() {
        // 4 filas de 10 px; un bloque empieza en la fila 2: ahí se suman 5 px de aire.
        let all = [false; 4];
        let tops = row_tops(10.0, 5.0, &[0, 2], &all, 0.0);
        assert_eq!(tops, [0.0, 10.0, 25.0, 35.0]); // sin aire en la fila 0
        // El aire entre la fila 1 y la 2 cuenta como fila 1; arriba de todo, fila 0.
        assert_eq!(row_at(&tops, 21.0), 1);
        assert_eq!(row_at(&tops, 25.0), 2);
        assert_eq!(row_at(&tops, 9.9), 0);
        assert_eq!(row_at(&tops, -3.0), 0);
        // Filas 1 y 2 ocultas (bloque colapsado): no ocupan lugar, y el mouse cae en la fila de abajo.
        let tops = row_tops(10.0, 0.0, &[], &[false, true, true, false], 0.0);
        assert_eq!(tops, [0.0, 10.0, 10.0, 10.0]);
        assert_eq!(row_at(&tops, 12.0), 3);
    }

    #[test]
    fn block_air_never_pushes_rows_out_of_the_pane() {
        let all = [false; 4];
        let gap = |last_used, height| fit_gap(10.0, 5.0, &[1, 2], &all, last_used, height);
        // Pantalla llena y sin espacio libre: no hay aire, la última fila entra entera.
        assert_eq!(gap(3, 40.0), 0.0);
        // Sobran 7 px (menos que una fila): se reparten, redondeando hacia abajo.
        assert_eq!(gap(3, 47.0), 3.0);
        let tops = row_tops(10.0, gap(3, 47.0), &[1, 2], &all, 0.0);
        assert!(tops[3] + 10.0 <= 47.0);
        // Las filas vacías de abajo sí pueden ceder su lugar al aire.
        assert_eq!(gap(2, 40.0), 5.0);
        // Un bloque colapsado libera sus filas.
        let hidden = [false, false, true, false];
        assert_eq!(fit_gap(10.0, 5.0, &[1], &hidden, 3, 40.0), 5.0);
        // Un panel más bajo que una fila no da aire negativo.
        assert_eq!(gap(3, 5.0), 0.0);
    }

    #[test]
    fn fallback_glyphs_do_not_push_the_row_sideways() {
        assert_eq!(glyph_fit(13.0, 13.0), None);
        assert_eq!(glyph_fit(19.5, 13.0), Some((13.0 / 19.5, 0.0)));
        assert_eq!(glyph_fit(20.0, 26.0), Some((1.0, 3.0))); // angosto: centrado

        // Con las fuentes de egui: cada carácter queda en su columna, mida lo que mida.
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let font = egui::FontId::monospace(14.0);
            let cell_w = ui.ctx().fonts_mut(|f| f.glyph_width(&font, 'M'));
            let mut job = LayoutJob::default();
            let format = TextFormat::simple(font.clone(), egui::Color32::WHITE);
            let mut loose = 0;
            for (c, cells) in [('⏵', 1), ('漢', 2), ('😀', 2), ('a', 1)] {
                let glyph = push_cell(
                    ui.ctx(),
                    &mut GlyphWidths::new(),
                    &mut job,
                    c,
                    format.clone(),
                    cells,
                    cell_w,
                );
                loose += usize::from(glyph.is_some());
            }
            assert!(loose > 0); // alguno no mide lo que su hueco
            let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
            let last = galley.rows[0].glyphs.last().unwrap();
            assert_eq!(last.chr, 'a');
            assert!((last.pos.x - 5.0 * cell_w).abs() <= 1.0, "{}", last.pos.x);
        });
        output.textures_delta.clear(); // sin ventana no hay dónde subir las letras
    }

    #[test]
    fn cursor_blinks_in_phases() {
        let ms = Duration::from_millis;
        assert!(cursor_on(true, ms(0))); // recién tecleado: visible
        assert!(cursor_on(true, ms(529)));
        assert!(!cursor_on(true, ms(530))); // segunda fase: apagado
        assert!(cursor_on(true, ms(1060)));
        assert!(cursor_on(false, ms(530))); // sin parpadeo: siempre visible
    }
}
