//! Una fila de la grilla convertida en instancias: lo que la GPU dibuja, con la misma geometría
//! que sale de teselar las formas de `render::build_row`.
//!
//! "La misma geometría" es literal: para cada cosa se repite la cuenta que hace epaint, en el
//! mismo orden y con los mismos redondeos, porque un píxel de diferencia en un glifo ya se ve.
//!
//! - **Fondos y bloques**: `Shape::rect_filled` que el teselador redondea a píxeles enteros. Los
//!   bloques ya vienen redondeados en coordenadas de la fila (`build_row`), y se vuelven a
//!   redondear al moverlos a su lugar. Quedan rectángulos nítidos (el borde suavizado de egui cae
//!   justo entre píxeles), así que se dibujan sin suavizado. Los muy finos, que egui dibuja como
//!   línea, también terminan en los mismos píxeles enteros.
//! - **Glifos**: la fila es un solo galley. epaint suma el avance de cada glifo en píxeles y con
//!   esa posición elige el píxel y el subpixel bin (`SubpixelBin::new`, copiado abajo). La altura
//!   sale de las métricas del glifo y de la línea más alta de la fila. La esquina se redondea a
//!   píxeles (`tessellate_glyphs`) y el galley entero también (`tessellate_text`). La cursiva corre
//!   la arista de arriba un cuarto del alto del glifo.
//! - **Líneas**: subrayado y tachado se juntan en tramos de glifos seguidos con el mismo color y
//!   altura (`add_row_hline`). Cada tramo es un trazo abierto de 1 punto con suavizado de un
//!   píxel a los lados y en las puntas (`stroke_path`): eso se describe con dos rectángulos, el
//!   de opacidad plena y el exterior, y el shader hace la rampa lineal entre los dos.
//! - **Glifos sueltos** (`push_cell`: respaldo, emoji, CJK que no miden su hueco): cada uno en su
//!   propio galley, achicado o centrado, sin cursiva, después de las líneas.
//!
//! El orden de las instancias es el orden en que egui dibuja: por celda fondo y bloques, después
//! los glifos de la fila, el subrayado, el tachado y los sueltos. Una sola llamada de dibujo
//! respeta ese orden (la GPU mezcla las primitivas en el orden en que llegan).
//!
//! Las coordenadas van en píxeles y relativas a `origin`, la esquina entera de la fila: así la
//! misma fila sirve en otra altura (scroll) sin volver a armarla, siempre que la parte
//! fraccionaria de su esquina sea la misma (ver `pane`).

use super::super::grid_frame::{CellStyle, GridFrame, RowView};
use super::super::{block_rects, glyph_fit};
use super::glyphs::{AtlasFull, FontKey, Glyphs, Info};
use eframe::egui::emath::GuiRounding;
use eframe::egui::{self, Color32, Pos2, Rect};

/// Lo que la GPU dibuja: un rectángulo, liso o con un glifo.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Instance {
    /// x0, y0, x1, y1 en píxeles, relativos al origen de la fila. En un rectángulo es el borde
    /// exterior (donde la opacidad llega a cero).
    pub(super) rect: [f32; 4],
    /// Rectángulo: el borde interior (opacidad plena). Glifo: su lugar en el atlas, en texeles.
    pub(super) inner: [f32; 4],
    /// `Color32` premultiplicado en gamma, empaquetado como los vértices de egui.
    pub(super) color: u32,
    /// Qué es (`RECT`, `MASK`, `COLOR`), si va en cursiva (`ITALIC`) y, desde el bit 16, el número
    /// de la fila (su origen en la tabla de orígenes del panel).
    pub(super) kind: u32,
}

pub(super) const RECT: u32 = 0;
pub(super) const MASK: u32 = 1;
pub(super) const COLOR: u32 = 2;
pub(super) const ITALIC: u32 = 4;
pub(super) const SLOT_SHIFT: u32 = 16;

/// Ancho de subrayado y tachado, en puntos (`build_row`).
const LINE_WIDTH: f32 = 1.0;

fn pack(color: Color32) -> u32 {
    u32::from_le_bytes(color.to_array())
}

/// Un glifo del galley de la fila (no los sueltos).
struct RowGlyph {
    c: char,
    font: FontKey,
    color: Color32,
    style: CellStyle,
}

/// Un glifo que va en su propio galley (`LooseGlyph` de `render`).
struct Loose {
    col: usize,
    c: char,
    font: FontKey,
    color: Color32,
    dx: f32,
    scaled: bool,
}

/// Lo que el subrayado o el tachado necesitan de un glifo de la fila.
struct LineGlyph {
    x: f32,
    max_x: f32,
    under_y: f32,
    strike_y: f32,
    color: Color32,
    style: CellStyle,
}

/// `SubpixelBin::new` de epaint (es privado): en qué píxel cae un glifo y con qué cuarto de
/// píxel de corrimiento (0..4).
fn subpixel_bin(pos: f32) -> (i32, u8) {
    let trunc = pos as i32;
    let fract = pos - trunc as f32;
    if pos.is_sign_negative() {
        if fract > -0.125 {
            (trunc, 0)
        } else if fract > -0.375 {
            (trunc - 1, 3)
        } else if fract > -0.625 {
            (trunc - 1, 2)
        } else if fract > -0.875 {
            (trunc - 1, 1)
        } else {
            (trunc - 1, 0)
        }
    } else if fract < 0.125 {
        (trunc, 0)
    } else if fract < 0.375 {
        (trunc, 1)
    } else if fract < 0.625 {
        (trunc, 2)
    } else if fract < 0.875 {
        (trunc, 3)
    } else {
        (trunc + 1, 0)
    }
}

/// `is_nearest_integer_odd` de epaint (privado).
fn is_nearest_integer_odd(x: f32) -> bool {
    (x * 0.5 + 0.25).fract() > 0.5
}

/// `Stroke::round_center_to_pixel` para un trazo de `width` puntos.
fn round_center_to_pixel(width: f32, ppp: f32, coord: f32) -> f32 {
    if width <= 1.0 / ppp || is_nearest_integer_odd(ppp * width) {
        coord.round_to_pixel_center(ppp)
    } else {
        coord.round_to_pixels(ppp)
    }
}

/// Arma las instancias de una fila. `origin` es la esquina de la fila en píxeles enteros (todo
/// se escribe relativo a ella) y `slot`, su número en la tabla de orígenes.
pub(super) fn build(
    glyphs: &mut Glyphs,
    frame: &GridFrame,
    row: &RowView,
    origin: [f32; 2],
    slot: u32,
    out: &mut Vec<Instance>,
) -> Result<(), AtlasFull> {
    let ppp = frame.pixels_per_point;
    let cell = frame.cell;
    let shift = egui::vec2(frame.left, row.top);
    let tag = slot << SLOT_SHIFT;
    let regular = glyphs.font(&frame.font);
    let bold = glyphs.font(&frame.bold_font);

    // Un rectángulo en puntos de pantalla (ya redondeado), como instancia lisa y nítida.
    let solid = |r: Rect, color: Color32| {
        let px = [
            (r.min.x * ppp).round() - origin[0],
            (r.min.y * ppp).round() - origin[1],
            (r.max.x * ppp).round() - origin[0],
            (r.max.y * ppp).round() - origin[1],
        ];
        Instance {
            rect: px,
            inner: px,
            color: pack(color),
            kind: RECT | tag,
        }
    };

    // --- Fondos y bloques, celda por celda; de paso, qué va en el galley y qué suelto ---
    let mut text: Vec<RowGlyph> = Vec::with_capacity(row.cells.len());
    let mut loose = Vec::new();
    for (col, c) in row.cells.iter().enumerate() {
        let width = if c.style.contains(CellStyle::WIDE) {
            2
        } else {
            1
        };
        let min = egui::pos2(col as f32 * cell.x, 0.0);
        let slot_rect = Rect::from_min_size(min, egui::vec2(width as f32 * cell.x, cell.y));
        if c.bg != frame.default_bg {
            let r = slot_rect.translate(shift).round_to_pixels(ppp);
            if r.width() > 0.0 && r.height() > 0.0 {
                out.push(solid(r, c.bg));
            }
        }
        if c.style.contains(CellStyle::SPACER) {
            continue;
        }
        let font = if c.style.contains(CellStyle::BOLD) {
            bold
        } else {
            regular
        };
        let glyph = |c2: char| RowGlyph {
            c: c2,
            font,
            color: c.fg,
            style: c.style,
        };
        let blocks = block_rects(c.c, slot_rect);
        if !blocks.is_empty() {
            for rect in blocks {
                let r = rect
                    .round_to_pixels(ppp)
                    .translate(shift)
                    .round_to_pixels(ppp);
                if r.width() > 0.0 && r.height() > 0.0 {
                    out.push(solid(r, c.fg));
                }
            }
            text.extend((0..width).map(|_| glyph(' ')));
            continue;
        }
        // `push_cell`: el ASCII va siempre en la fila; lo demás, si no mide su hueco, suelto.
        let fit = if c.c.is_ascii() {
            None
        } else {
            let advance = glyphs.info(font, c.c)?.width_pt;
            glyph_fit(advance, width as f32 * cell.x)
        };
        match fit {
            None => text.push(glyph(c.c)),
            Some((scale, dx)) => {
                let font_id = if font == bold {
                    &frame.bold_font
                } else {
                    &frame.font
                };
                let mut scaled_font = font_id.clone();
                scaled_font.size *= scale;
                loose.push(Loose {
                    col,
                    c: c.c,
                    font: glyphs.font(&scaled_font),
                    color: c.fg,
                    dx,
                    scaled: scale < 1.0,
                });
                text.extend((0..width).map(|_| glyph(' ')));
            }
        }
    }

    // --- El galley de la fila ---
    let galley = (egui::pos2(0.0, frame.text_dy) + shift).round_to_pixels(ppp);
    let gx = (galley.x * ppp).round() - origin[0];
    let gy = (galley.y * ppp).round() - origin[1];
    let mut infos = Vec::with_capacity(text.len());
    let mut row_height = 0.0f32;
    for g in &text {
        let info = glyphs.info(g.font, g.c)?;
        if !info.empty {
            row_height = row_height.max(info.line_height);
        }
        infos.push(info);
    }
    let row_height = row_height.round_to_pixels(ppp);
    let mut lines = Vec::with_capacity(text.len());
    let mut cursor_px = 0.0f32;
    for (g, info) in text.iter().zip(&infos) {
        if info.empty {
            continue;
        }
        let (x_px, bin) = if info.binning {
            subpixel_bin(cursor_px)
        } else {
            (cursor_px.round() as i32, 0)
        };
        cursor_px += info.advance_px;
        let x = x_px as f32 / ppp;
        let y = glyph_y(info, row_height).round_to_pixels(ppp);
        if let Some(b) = glyphs.bitmap(g.font, g.c, bin)? {
            let lx = ((x + b.offset.x).round_to_pixels(ppp) * ppp).round();
            let ly = ((y + b.offset.y).round_to_pixels(ppp) * ppp).round();
            out.push(glyph_instance(
                b,
                [gx + lx, gy + ly],
                g.color,
                g.style.contains(CellStyle::ITALIC),
                tag,
            ));
        }
        // `Glyph::logical_rect`: desde `pos.y - font_ascent`, de alto `line_height`.
        let top = y - info.font_ascent;
        lines.push(LineGlyph {
            x,
            max_x: x + info.advance_pt,
            under_y: top + info.line_height,
            strike_y: top + info.line_height / 2.0,
            color: g.color,
            style: g.style,
        });
    }
    for (flag, strike) in [(CellStyle::UNDERLINE, false), (CellStyle::STRIKE, true)] {
        hlines(&lines, flag, strike, ppp, [gx, gy], tag, out);
    }

    // --- Los glifos sueltos, cada uno en su galley ---
    for g in loose {
        let info = glyphs.info(g.font, g.c)?;
        if info.empty {
            continue;
        }
        // El achicado se centra en la fila; el resto va a la altura del texto.
        let dy = if g.scaled {
            ((cell.y - info.galley_height) / 2.0).round()
        } else {
            frame.text_dy
        };
        let pos = (egui::pos2(g.col as f32 * cell.x + g.dx, dy) + shift).round_to_pixels(ppp);
        let (px, py) = ((pos.x * ppp).round(), (pos.y * ppp).round());
        if let Some(b) = glyphs.bitmap(g.font, g.c, 0)? {
            let lx = (b.offset.x.round_to_pixels(ppp) * ppp).round();
            let ly = ((info.single_y + b.offset.y).round_to_pixels(ppp) * ppp).round();
            out.push(glyph_instance(
                b,
                [px - origin[0] + lx, py - origin[1] + ly],
                g.color,
                false,
                tag,
            ));
        }
    }
    Ok(())
}

/// `Glyph::pos.y` dentro de la fila (`galley_from_rows`, con `valign` abajo), sin redondear.
fn glyph_y(info: &Info, row_height: f32) -> f32 {
    info.face_ascent
        + 1.0 * (row_height - info.line_height)
        + 0.5 * (info.line_height - info.font_height)
        + 0.5 * (info.font_height - info.face_height)
}

fn glyph_instance(
    b: super::glyphs::Bitmap,
    at: [f32; 2],
    color: Color32,
    italic: bool,
    tag: u32,
) -> Instance {
    let [tx, ty, w, h] = b.texel.map(|v| v as f32);
    let (kind, color) = if b.color {
        // Un emoji conserva sus colores; del texto solo toma la transparencia.
        (COLOR, Color32::from_white_alpha(color.a()))
    } else {
        (MASK, color)
    };
    Instance {
        rect: [at[0], at[1], at[0] + w, at[1] + h],
        inner: [tx, ty, tx + w, ty + h],
        color: pack(color),
        kind: kind | if italic { ITALIC } else { 0 } | tag,
    }
}

/// Subrayado o tachado de la fila (`add_row_hline`): tramos de glifos seguidos con la misma línea.
fn hlines(
    lines: &[LineGlyph],
    flag: CellStyle,
    strike: bool,
    ppp: f32,
    galley: [f32; 2],
    tag: u32,
    out: &mut Vec<Instance>,
) {
    // (color, y, x donde empieza) del tramo abierto.
    let mut run: Option<(Color32, f32, f32)> = None;
    let mut last_max_x = f32::NAN;
    let end = |run: Option<(Color32, f32, f32)>, stop: f32, out: &mut Vec<Instance>| {
        if let Some((color, y, start)) = run {
            out.push(stroke_open([start, stop], y, color, ppp, galley, tag));
        }
    };
    for g in lines {
        let y = if strike { g.strike_y } else { g.under_y };
        let y = round_center_to_pixel(LINE_WIDTH, ppp, y);
        if !g.style.contains(flag) {
            end(run.take(), last_max_x, out);
        } else if let Some((color, run_y, _)) = run {
            if color != g.color || run_y != y {
                end(run.take(), last_max_x, out);
                run = Some((g.color, y, g.x));
            }
        } else {
            run = Some((g.color, y, g.x));
        }
        last_max_x = g.max_x;
    }
    end(run.take(), last_max_x, out);
}

/// Un trazo horizontal abierto de `LINE_WIDTH` puntos entre `xs` (en puntos del galley), como lo
/// tesela `stroke_path`: opacidad plena en el centro y una rampa de un píxel (el suavizado) hacia
/// afuera, a los lados y más allá de cada punta.
fn stroke_open(
    xs: [f32; 2],
    y: f32,
    color: Color32,
    ppp: f32,
    galley: [f32; 2],
    tag: u32,
) -> Instance {
    let x0 = galley[0] + xs[0] * ppp;
    let x1 = galley[0] + xs[1] * ppp;
    let c = galley[1] + y * ppp;
    let w = LINE_WIDTH * ppp;
    let feather = 1.0;
    let (rect, inner, color) = if w <= 0.9 * feather {
        // Más fino que un píxel: una cresta de dos píxeles con menos opacidad y sin puntas.
        (
            [x0, c - feather, x1, c + feather],
            [x0, c, x1, c],
            color.gamma_multiply(w / feather),
        )
    } else {
        let inner_rad = 0.5 * (w - feather);
        let outer_rad = 0.5 * (w + feather);
        (
            [x0 - feather, c - outer_rad, x1 + feather, c + outer_rad],
            [x0, c - inner_rad, x1, c + inner_rad],
            color,
        )
    };
    Instance {
        rect,
        inner,
        color: pack(color),
        kind: RECT | tag,
    }
}

/// La esquina de una fila en el píxel entero más cercano, y cuánto se corre de él, en
/// milésimas de píxel (más o menos: 1/1024).
///
/// Las instancias de una fila solo sirven en otra posición si los redondeos dan igual allí, y eso
/// depende de la parte fraccionaria. Pero comparar sus bits no sirve: a 1,5x, `top` sale de sumar
/// altos de celda que no son exactos en f32, y la misma fila, al subir, cae en 1508,9999 o en
/// 1509,0001: el mismo píxel, otros bits, y se volvería a armar en cada frame de salida continua.
///
/// ponytail: dos posiciones a menos de 1/1024 de píxel comparten instancias. Solo cambia algo si
/// un borde queda justo a esa distancia de la mitad de un píxel, donde egui mismo decide por ruido
/// de redondeo.
pub(super) fn origin(frame: &GridFrame, row: &RowView) -> ([f32; 2], [i32; 2]) {
    let at = Pos2::new(frame.left, row.top) * frame.pixels_per_point;
    let int = [at.x.round(), at.y.round()];
    let frac = |v: f32, i: f32| ((v - i) * 1024.0).round() as i32;
    (int, [frac(at.x, int[0]), frac(at.y, int[1])])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subpixel_bins_match_epaint() {
        // Los mismos casos que el test de epaint (`SubpixelBin::new`).
        assert_eq!(subpixel_bin(0.0), (0, 0));
        assert_eq!(subpixel_bin(0.1), (0, 0));
        assert_eq!(subpixel_bin(0.2), (0, 1));
        assert_eq!(subpixel_bin(0.5), (0, 2));
        assert_eq!(subpixel_bin(0.75), (0, 3));
        assert_eq!(subpixel_bin(0.9), (1, 0));
        assert_eq!(subpixel_bin(10.3), (10, 1));
        assert_eq!(subpixel_bin(-0.3), (-1, 3));
    }

    #[test]
    fn line_centers_follow_the_stroke_width() {
        // 1 punto a 1x: un píxel, centrado en un píxel.
        assert_eq!(round_center_to_pixel(1.0, 1.0, 10.2), 10.5);
        // A 2x son dos píxeles: el centro va entre dos píxeles.
        assert_eq!(round_center_to_pixel(1.0, 2.0, 10.2), 10.0);
        // A 1,5x (1,5 píxeles, "casi par"): también entre píxeles.
        assert_eq!(round_center_to_pixel(1.0, 1.5, 10.0), 10.0);
    }
}
