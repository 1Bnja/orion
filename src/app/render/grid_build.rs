//! La foto de la grilla (`GridFrame`) a partir del `Term`: qué filas se ven, dónde va cada una y
//! cómo se ve cada celda, con los colores ya resueltos.
//!
//! Es la mitad de `Session::draw` que lee la terminal. La otra mitad (las formas de egui, o las
//! instancias de la GPU) solo lee la foto: así los dos renderers dibujan exactamente lo mismo y
//! esta parte no sabe con qué se va a dibujar.
//!
//! La geometría del frame (la medida de la celda, el aire de los bloques, las filas ocultas) no
//! se calcula aquí: la decide `draw`, que también la usa para el mouse, y llega en `Geometry`.
//!
//! Recorrer todas las celdas y resolver sus colores en cada frame era la mayor parte del costo de
//! una pantalla quieta. Por eso la foto se arma sobre la anterior: alacritty lleva la cuenta de
//! qué filas tocó la shell (`Damage`), y una fila sin daño, con la misma selección y sin nada
//! global distinto (estilo, tamaño, scroll, colores) se reusa tal cual, `Arc` y clave incluidos.
//! Ante la duda se rehace: una fila de más cuesta poco, una fila vieja en pantalla es un error. La
//! prueba de propiedad del final compara, frame a frame y con bytes al azar, la foto reusada con
//! una armada desde cero.

use super::grid_frame::{CellStyle, CellView, GridFrame, RowView};
use crate::colors::{cell_colors, readable, theme};
use crate::grid::is_spacer;
use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::selection::SelectionRange;
use alacritty_terminal::term::TermDamage;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::{COUNT, Colors};
use eframe::egui::{FontId, Rect, Vec2};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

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

/// Qué filas de la pantalla cambiaron desde el frame anterior, según el seguimiento de daño de
/// alacritty.
///
/// alacritty marca una fila cuando le escribe o borra algo, o cuando el cursor pasa por ella, y
/// marca todo (`Full`) cuando lo que cambia no cabe en una fila: el scroll (de la shell o del
/// historial), un cambio de tamaño, entrar o salir de la pantalla alternativa, borrar la pantalla,
/// cambiar un color de la paleta (OSC 4/10/11), el modo de inserción, reiniciar la terminal. La
/// selección no cuenta como daño: la compara `build_frame`.
pub(crate) enum Damage {
    Full,
    /// `true` en las filas de la pantalla (contando el scroll) que cambiaron.
    Rows(Vec<bool>),
}

impl Damage {
    /// Lo que cambió desde la última vez, y lo da por visto (`reset_damage`). Va una vez por frame,
    /// después de todo lo que puede cambiar el `Term` y antes de armar la foto: si alguien más lo
    /// leyera, esta foto se perdería ese daño.
    pub(crate) fn take<T: EventListener>(term: &mut Term<T>) -> Self {
        let rows = term.screen_lines();
        let damage = match term.damage() {
            TermDamage::Full => Damage::Full,
            TermDamage::Partial(lines) => {
                let mut damaged = vec![false; rows];
                for bounds in lines {
                    damaged[bounds.line] = true;
                    // Escribir sobre un carácter ancho en las columnas 0 o 1 le quita la marca de
                    // relleno (`LEADING_WIDE_CHAR_SPACER`) a la última celda de la fila de arriba,
                    // y alacritty no marca esa fila. Se rehace por las dudas: es una fila más.
                    if bounds.left <= 1 && bounds.line > 0 {
                        damaged[bounds.line - 1] = true;
                    }
                }
                Damage::Rows(damaged)
            }
        };
        term.reset_damage();
        damage
    }

    fn row(&self, row: usize) -> bool {
        match self {
            Damage::Full => true,
            Damage::Rows(rows) => rows.get(row).copied().unwrap_or(true),
        }
    }
}

/// Las filas del frame anterior, para reusar las que no cambiaron sin recorrer sus celdas.
#[derive(Default)]
pub(crate) struct GridCache {
    /// Clave y celdas de cada fila de la pantalla. None = no se armó (estaba oculta).
    rows: Vec<Option<(u64, Arc<[CellView]>)>>,
    /// Lo que cambia todas las filas a la vez (ver `global_key`).
    global: u64,
    /// La selección con que se armaron.
    selection: Option<SelectionRange>,
    /// Cuántas filas se armaron en el último frame; las demás se reusaron.
    pub(crate) rebuilt: usize,
    /// Cuánto tardó la última foto (lo muestra `frame_cost`).
    pub(crate) last_build: Duration,
}

/// Lo que, si cambia, cambia cómo se ve cualquier fila aunque sus celdas sean las mismas: el estilo,
/// el tamaño, el scroll del historial y los colores con que se resuelven las celdas (el tema y lo
/// que la app redefinió de la paleta). alacritty ya marca todo cuando cambian el tamaño, el scroll
/// o la paleta; se repite aquí porque no cuesta nada y no depende de ese detalle. El tema es de
/// Orion: alacritty no se entera.
fn global_key<T>(term: &Term<T>, style_key: u64) -> u64 {
    let mut h = DefaultHasher::new();
    style_key.hash(&mut h);
    let grid = term.grid();
    (grid.columns(), grid.screen_lines(), grid.display_offset()).hash(&mut h);
    let theme = theme();
    (
        theme.fg,
        theme.bg,
        theme.selection,
        theme.ansi,
        theme.cursor,
    )
        .hash(&mut h);
    let colors = term.colors();
    for i in 0..COUNT {
        colors[i].map(|c| (c.r, c.g, c.b)).hash(&mut h);
    }
    h.finish()
}

/// La foto de la grilla en este frame. Las filas que no cambiaron (sin daño, misma selección y
/// nada global distinto) se toman de `cache` sin mirar sus celdas; las demás se arman de nuevo.
/// Con `Damage::Full` y un `GridCache` vacío, la foto se arma desde cero: tiene que dar lo mismo
/// (lo prueba `incremental_frame_matches_a_fresh_one`).
pub(crate) fn build_frame<T: EventListener>(
    term: &Term<T>,
    geometry: Geometry,
    damage: &Damage,
    cache: &mut GridCache,
) -> GridFrame {
    let start = Instant::now();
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
    let screen_lines = term.screen_lines();
    let offset = term.grid().display_offset() as i32;
    let selection = term.selection.as_ref().and_then(|s| s.to_range(term));
    let global = global_key(term, style_key);
    if global != cache.global || cache.rows.len() != screen_lines {
        cache.rows = vec![None; screen_lines];
        cache.global = global;
    }
    // Una selección nueva (o que cambió) solo cambia las filas que toca ella o tocaba la anterior.
    let old_selection = std::mem::replace(&mut cache.selection, selection);
    let selection_moved = |row: usize| {
        let line = Line(row as i32 - offset);
        old_selection != selection
            && [old_selection, selection]
                .iter()
                .flatten()
                .any(|s| (s.start.line..=s.end.line).contains(&line))
    };
    cache.rebuilt = 0;
    let mut rows = Vec::with_capacity(screen_lines);
    for row in 0..screen_lines {
        if hidden[row] {
            cache.rows[row] = None; // salida de un bloque colapsado: su daño no se guarda
            continue;
        }
        let kept = cache.rows[row]
            .as_ref()
            .filter(|_| !damage.row(row) && !selection_moved(row));
        let (key, cells) = match kept {
            Some((key, cells)) => (*key, Arc::clone(cells)),
            None => {
                cache.rebuilt += 1;
                let (key, cells) = build_row(term, row, selection.as_ref(), style_key);
                cache.rows[row] = Some((key, Arc::clone(&cells)));
                (key, cells)
            }
        };
        rows.push(RowView {
            top: tops[row],
            key,
            cells,
        });
    }
    cache.last_build = start.elapsed();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::term_size;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::grid::Scroll;
    use alacritty_terminal::index::Side;
    use alacritty_terminal::selection::{Selection, SelectionType};
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;
    use eframe::egui;

    /// Generador determinista: la misma secuencia en cada corrida, para poder repetir un fallo.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) as u32
        }

        fn below(&mut self, n: usize) -> usize {
            self.next() as usize % n.max(1)
        }

        fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
            items[self.below(items.len())]
        }
    }

    /// La foto de un `Term` con una geometría cualquiera: las alturas no importan aquí.
    fn frame(
        term: &Term<VoidListener>,
        hidden: &[bool],
        damage: &Damage,
        cache: &mut GridCache,
    ) -> GridFrame {
        let tops: Vec<f32> = (0..hidden.len()).map(|row| row as f32 * 10.0).collect();
        let geometry = Geometry {
            left: 0.0,
            cell: egui::vec2(8.0, 10.0),
            text_dy: 1.0,
            pixels_per_point: 2.0,
            font: egui::FontId::monospace(14.0),
            bold_font: egui::FontId::monospace(14.0),
            style_key: 7,
            clip: egui::Rect::EVERYTHING,
            tops: &tops,
            hidden,
        };
        build_frame(term, geometry, damage, cache)
    }

    /// Bytes al azar de lo que hace una shell o una TUI: texto (con anchos, bloques y cajas),
    /// colores, movimientos del cursor, borrados, regiones de scroll, inserción, la pantalla
    /// alternativa, cambios de paleta y reinicios.
    fn random_bytes(rng: &mut Lcg, cols: usize, rows: usize) -> String {
        const TEXT: &[&str] = &[
            "hola",
            "mundo ",
            "漢字",
            "😀",
            "─│┌┐",
            "▀▄█░▒▓",
            "e\u{301}",
            " ",
            "  x",
            "⏵",
            "\t",
        ];
        const SGR: &[&str] = &[
            "0",
            "1",
            "2",
            "3",
            "4",
            "4:3",
            "7",
            "8",
            "9",
            "21",
            "22",
            "23",
            "24",
            "27",
            "28",
            "29",
            "31",
            "92",
            "38;5;208",
            "48;5;24",
            "38;2;10;200;30",
            "48;2;50;50;50",
            "39",
            "49",
        ];
        let mut out = String::new();
        for _ in 0..1 + rng.below(4) {
            let n = 1 + rng.below(4);
            match rng.below(16) {
                0..=3 => {
                    for _ in 0..1 + rng.below(6) {
                        out.push_str(rng.pick(TEXT));
                    }
                }
                4 => out.push_str(&format!("\x1b[{}m", rng.pick(SGR))),
                5 => out.push_str(&format!(
                    "\x1b[{};{}H",
                    1 + rng.below(rows + 2),
                    1 + rng.below(cols + 2)
                )),
                6 => {
                    let moves = ["A", "B", "C", "D", "E", "F", "G", "d"];
                    out.push_str(&format!("\x1b[{n}{}", rng.pick(&moves)));
                }
                7 => {
                    out.push_str(rng.pick(&["\r", "\n", "\r\n", "\x08", "\x1bM", "\x1bE", "\x1bD"]))
                }
                8 => {
                    let erase = [
                        "J", "1J", "2J", "3J", "K", "1K", "2K", "X", "P", "@", "L", "M",
                    ];
                    let what = rng.pick(&erase);
                    let count = if what.len() == 1 && "XP@LM".contains(what) {
                        n.to_string()
                    } else {
                        String::new()
                    };
                    let what = what.trim_start_matches(char::is_numeric);
                    out.push_str(&format!("\x1b[{count}{what}"));
                }
                9 => {
                    let top = 1 + rng.below(rows);
                    let bottom = top + rng.below(rows);
                    out.push_str(&match rng.below(4) {
                        0 => format!("\x1b[{top};{bottom}r"),
                        1 => "\x1b[r".into(),
                        2 => format!("\x1b[{n}S"),
                        _ => format!("\x1b[{n}T"),
                    });
                }
                10 => out.push_str(rng.pick(&["\x1b[4h", "\x1b[4l", "\x1b[?7l", "\x1b[?7h"])),
                11 => out.push_str(rng.pick(&[
                    "\x1b[?1049h",
                    "\x1b[?1049l",
                    "\x1b[?47h",
                    "\x1b[?47l",
                ])),
                12 => out.push_str(rng.pick(&[
                    "\x1b]4;1;rgb:ff/80/00\x07",
                    "\x1b]104\x07",
                    "\x1b]10;rgb:12/34/56\x07",
                    "\x1b]110\x07",
                    "\x1b]11;rgb:01/02/03\x07",
                    "\x1b]111\x07",
                ])),
                13 => out.push_str(rng.pick(&["\x1b7", "\x1b8", "\x1b[s", "\x1b[u"])),
                14 => {
                    // Una línea más ancha que la pantalla: salta de línea y deja historial.
                    out.push_str(&"abc漢".repeat(cols / 3 + 1));
                    out.push_str("\r\n");
                }
                _ => out.push_str(rng.pick(&["\x1b#8", "\x1bc", "\x1b[3J", "\x1b[?25l"])),
            }
        }
        out
    }

    /// Un punto cualquiera de la grilla, a veces en el historial.
    fn random_point(rng: &mut Lcg, term: &Term<VoidListener>) -> Point {
        let history = term.grid().history_size() as i32;
        let rows = term.screen_lines() as i32;
        let line = rng.below((history + rows) as usize) as i32 - history;
        Point::new(Line(line), Column(rng.below(term.columns())))
    }

    /// Lo que hace la persona entre frames: seleccionar, mover el historial, redimensionar,
    /// colapsar un bloque (filas ocultas).
    fn random_action(rng: &mut Lcg, term: &mut Term<VoidListener>, hidden: &mut Vec<bool>) {
        match rng.below(8) {
            0 => {
                let types = [
                    SelectionType::Simple,
                    SelectionType::Block,
                    SelectionType::Semantic,
                    SelectionType::Lines,
                ];
                let ty = types[rng.below(types.len())];
                let side = |rng: &mut Lcg| {
                    if rng.below(2) == 0 {
                        Side::Left
                    } else {
                        Side::Right
                    }
                };
                let mut selection = Selection::new(ty, random_point(rng, term), side(rng));
                selection.update(random_point(rng, term), side(rng));
                term.selection = Some(selection);
            }
            1 => {
                let point = random_point(rng, term);
                if let Some(selection) = &mut term.selection {
                    selection.update(point, Side::Right);
                }
            }
            2 => term.selection = None,
            3 => term.scroll_display(Scroll::Delta(rng.below(9) as i32 - 4)),
            4 => term.scroll_display(if rng.below(2) == 0 {
                Scroll::Bottom
            } else {
                Scroll::Top
            }),
            5 => {
                let size = (6 + rng.below(14) as u16, 3 + rng.below(8) as u16);
                term.resize(term_size(size));
            }
            _ => {
                let rows = term.screen_lines();
                *hidden = vec![false; rows];
                if rng.below(2) == 0 {
                    let from = rng.below(rows);
                    let to = (from + rng.below(4)).min(rows - 1);
                    hidden[from..=to].fill(true);
                }
            }
        }
    }

    fn assert_same(incremental: &GridFrame, fresh: &GridFrame, context: &str) {
        assert_eq!(incremental.rows.len(), fresh.rows.len(), "{context}");
        for (i, (a, b)) in incremental.rows.iter().zip(&fresh.rows).enumerate() {
            assert_eq!(a.top, b.top, "{context}, fila {i}");
            assert_eq!(a.cells, b.cells, "{context}, fila {i}");
            assert_eq!(a.key, b.key, "{context}, fila {i}");
        }
    }

    /// Propiedad: la foto que reusa filas es idéntica a la armada desde cero, frame a frame, con
    /// cualquier cosa que haga la shell o la persona entre medio.
    #[test]
    fn incremental_frame_matches_a_fresh_one() {
        for seed in 0..40u64 {
            let mut rng = Lcg(0x0710_4ACE ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let size = (8 + rng.below(12) as u16, 3 + rng.below(7) as u16);
            let mut term = Term::new(Config::default(), &term_size(size), VoidListener);
            let mut parser: Processor = Processor::new();
            let mut cache = GridCache::default();
            let mut hidden = vec![false; term.screen_lines()];
            let mut reused = 0;
            for step in 0..400 {
                if rng.below(3) == 0 {
                    random_action(&mut rng, &mut term, &mut hidden);
                } else {
                    let bytes = random_bytes(&mut rng, term.columns(), term.screen_lines());
                    parser.advance(&mut term, bytes.as_bytes());
                    // ponytail: alacritty 0.26 suma al scroll del historial cuando una región de
                    // scroll que no empieza arriba (DECSTBM) sube mientras miras el historial, sin
                    // sumar historial: `display_offset` queda más allá del historial y leer la
                    // pantalla entra en pánico, aquí y en la app (`screen_row`, `display_iter`).
                    // No es de este test: se vuelve a acotar como lo haría el próximo scroll.
                    if term.grid().display_offset() > term.grid().history_size() {
                        term.scroll_display(Scroll::Delta(0));
                    }
                }
                hidden.resize(term.screen_lines(), false);
                // A veces dos frames seguidos sin cambios: el segundo tiene que reusar todo.
                for _ in 0..1 + rng.below(2) {
                    let damage = Damage::take(&mut term);
                    let incremental = frame(&term, &hidden, &damage, &mut cache);
                    let fresh = frame(&term, &hidden, &Damage::Full, &mut GridCache::default());
                    assert_same(
                        &incremental,
                        &fresh,
                        &format!("semilla {seed}, paso {step}"),
                    );
                    reused += incremental.rows.len() - cache.rebuilt;
                }
            }
            // Que la propiedad no se cumpla de casualidad, rehaciendo siempre todo.
            assert!(reused > 0, "semilla {seed}: nunca se reusó una fila");
        }
    }

    /// Lo que se gana: con la pantalla quieta se rehace solo la fila del cursor, y al escribir en
    /// una fila, esa y la del cursor.
    #[test]
    fn only_changed_rows_are_rebuilt() {
        let mut term = Term::new(Config::default(), &term_size((20, 8)), VoidListener);
        let mut parser: Processor = Processor::new();
        let hidden = vec![false; 8];
        let mut cache = GridCache::default();
        let draw = |term: &mut Term<VoidListener>, cache: &mut GridCache| {
            let damage = Damage::take(term);
            frame(term, &hidden, &damage, cache);
            cache.rebuilt
        };
        parser.advance(&mut term, b"uno\r\ndos\r\ntres\r\ncuatro\r\n$ ");
        assert_eq!(draw(&mut term, &mut cache), 8); // el primer frame arma todo
        assert_eq!(draw(&mut term, &mut cache), 1); // quieta: la fila del cursor
        parser.advance(&mut term, b"ls");
        assert_eq!(draw(&mut term, &mut cache), 1); // se escribe en la fila del cursor
        parser.advance(&mut term, b"\x1b7\x1b[2;4Hxx\x1b8");
        assert_eq!(draw(&mut term, &mut cache), 2); // la fila 1 y la del cursor
        // Seleccionar una palabra rehace solo su fila.
        let point = Point::new(Line(0), Column(1));
        term.selection = Some(Selection::new(SelectionType::Semantic, point, Side::Left));
        assert_eq!(draw(&mut term, &mut cache), 2);
        // El scroll de la shell lo mueve todo: se rehace todo.
        parser.advance(&mut term, b"\r\n\r\n\r\n\r\n");
        assert_eq!(draw(&mut term, &mut cache), 8);
    }
}
