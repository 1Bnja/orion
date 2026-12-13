//! La foto de la grilla (`GridFrame`) a partir del `Term`: qué filas se ven, dónde va cada una y
//! cómo se ve cada celda, con los colores ya resueltos.
//!
//! Es la mitad de `Session::draw` que lee la terminal. La otra mitad (las formas de egui, o las
//! instancias de la GPU) solo lee la foto: así los dos renderers dibujan exactamente lo mismo y
//! esta parte no sabe con qué se va a dibujar.
//!
//! La geometría del frame (la medida de la celda, el aire de los bloques, las filas ocultas) no
//! se calcula aquí: la decide `draw`, que también la usa para el mouse, y llega en `Geometry`.

use super::grid_frame::{CellStyle, CellView, GridFrame, RowView};
use crate::colors::{cell_colors, readable, theme};
use crate::grid::is_spacer;
use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::selection::SelectionRange;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use eframe::egui::{FontId, Rect, Vec2};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// Lo que la foto toma de la geometría del frame. Lo arma `Session::draw`.
pub(crate) struct Geometry<'a> {
    pub(crate) left: f32,
    pub(crate) cell: Vec2,
    pub(crate) text_dy: f32,
    pub(crate) pixels_per_point: f32,
    pub(crate) font: FontId,
    pub(crate) bold_font: FontId,
    pub(crate) style_key: u64,
    pub(crate) clip: Rect,
    /// Borde de arriba de cada fila de la pantalla, con el aire de los bloques (`render::row_tops`).
    pub(crate) tops: &'a [f32],
    /// Filas que no se ven: la salida de un bloque colapsado. No entran en la foto.
    pub(crate) hidden: &'a [bool],
}

/// Cómo se ve una celda: sus colores (tema, paleta, inverso, contraste mínimo y, si está
/// seleccionada, el color de la selección) y su estilo.
fn cell_view(cell: &Cell, colors: &Colors, selected: bool) -> CellView {
    let (mut fg, mut bg) = cell_colors(cell, colors);
    if selected {
        bg = theme().selection;
        fg = readable(fg, bg);
    }
    let mut style = CellStyle::empty();
    let flags = cell.flags;
    for (on, bit) in [
        (flags.contains(Flags::BOLD), CellStyle::BOLD),
        (flags.contains(Flags::ITALIC), CellStyle::ITALIC),
        // ponytail: los 5 tipos de subrayado (doble, ondulado…) se ven como uno simple.
        (
            flags.intersects(Flags::ALL_UNDERLINES),
            CellStyle::UNDERLINE,
        ),
        (flags.contains(Flags::STRIKEOUT), CellStyle::STRIKE),
        (flags.contains(Flags::WIDE_CHAR), CellStyle::WIDE),
        (is_spacer(cell), CellStyle::SPACER),
    ] {
        if on {
            style.insert(bit);
        }
    }
    CellView {
        c: cell.c,
        fg,
        bg,
        style,
    }
}

/// Una fila de la pantalla (contando el scroll) tal como se ve, y su clave.
fn build_row<T>(
    term: &Term<T>,
    row: usize,
    selection: Option<&SelectionRange>,
    style_key: u64,
) -> (u64, Arc<[CellView]>) {
    let grid = term.grid();
    let line = Line(row as i32 - grid.display_offset() as i32);
    let cols = grid.columns();
    // Solo se pregunta celda por celda si la selección toca esta línea.
    let selection = selection.filter(|s| (s.start.line..=s.end.line).contains(&line));
    let colors = term.colors();
    let cells: Arc<[CellView]> = grid[line][..Column(cols)]
        .iter()
        .enumerate()
        .map(|(col, cell)| {
            let selected = selection.is_some_and(|s| s.contains(Point::new(line, Column(col))));
            cell_view(cell, colors, selected)
        })
        .collect();
    let mut key = DefaultHasher::new();
    style_key.hash(&mut key);
    cells.hash(&mut key);
    (key.finish(), cells)
}

/// La foto de la grilla en este frame, armada desde cero.
pub(crate) fn build_frame<T: EventListener>(term: &Term<T>, geometry: Geometry) -> GridFrame {
    let Geometry {
        left,
        cell,
        text_dy,
        pixels_per_point,
        font,
        bold_font,
        style_key,
        clip,
        tops,
        hidden,
    } = geometry;
    let selection = term.selection.as_ref().and_then(|s| s.to_range(term));
    let rows = (0..term.screen_lines())
        .filter(|&row| !hidden[row]) // salida de un bloque colapsado
        .map(|row| {
            let (key, cells) = build_row(term, row, selection.as_ref(), style_key);
            RowView {
                top: tops[row],
                key,
                cells,
            }
        })
        .collect();
    GridFrame {
        left,
        cell,
        text_dy,
        pixels_per_point,
        font,
        bold_font,
        default_bg: theme().bg,
        style_key,
        clip,
        rows,
    }
}
