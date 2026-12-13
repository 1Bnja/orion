//! La prueba de que la GPU dibuja lo mismo que egui: el mismo `GridFrame` por los dos caminos, a
//! una textura fuera de pantalla con el mismo `egui_wgpu::Renderer` (el de eframe), y píxel a
//! píxel.
//!
//! Los dos caminos pasan por el mismo frame de egui: el de egui pinta las formas de `build_row`;
//! el de la GPU, el callback de `gpu::paint`, que egui_wgpu prepara y dibuja como en la app.
//!
//! Tolerancia: los dos usan los mismos bitmaps, los mismos píxeles de destino, el mismo color, la
//! misma mezcla y el mismo dithering, así que casi todo da idéntico. Lo que puede variar es poco y
//! acotado:
//!
//! - El filtrado de la textura: egui normaliza las coordenadas con el tamaño de su atlas y
//!   nosotros con el del nuestro; la GPU filtra con 8 bits de fracción, así que un texel en el
//!   borde de un glifo inclinado puede salir un nivel corrido (y el dithering redondearlo al otro
//!   lado).
//! - Las puntas de subrayado y tachado: egui las suaviza con dos triángulos y nosotros con el
//!   producto de dos rampas; coinciden en el centro y difieren un poco en el píxel de la esquina.
//!
//! Por eso: todo píxel puede diferir en hasta `CLOSE` niveles por canal, y unos pocos (`FEW` del
//! total) pueden diferir más, siempre menos de `FAR` niveles. Un glifo corrido un píxel, otra
//! fuente, otro bin o un fondo que se come una columna rompen cualquiera de los tres límites.
//!
//! Si falla, deja la imagen de egui, la de la GPU y la diferencia (amplificada ×8) en
//! `target/gpu-diff/`.

use super::super::grid_frame::{CellStyle, CellView};
use super::headless::{self, Gpu, Target};
use crate::colors::{readable, theme};
use eframe::egui::{self, Color32};
use eframe::egui_wgpu::wgpu;

/// Diferencia por canal que se tolera en cualquier píxel.
const CLOSE: u8 = 3;
/// Fracción de píxeles que pueden diferir más que `CLOSE`.
const FEW: f64 = 0.0005;
/// Lo máximo que puede diferir un píxel.
const FAR: u8 = 64;

fn cell(c: char, fg: Color32, bg: Color32, style: CellStyle) -> CellView {
    CellView { c, fg, bg, style }
}

/// Texto con un estilo y colores, una celda por carácter (los anchos ocupan dos).
fn text(s: &str, fg: Color32, bg: Color32, style: CellStyle) -> Vec<CellView> {
    let mut out = Vec::new();
    for c in s.chars() {
        let wide = unicode_wide(c);
        if wide {
            out.push(cell(c, fg, bg, style | CellStyle::WIDE));
            out.push(cell(' ', fg, bg, style | CellStyle::SPACER));
        } else {
            out.push(cell(c, fg, bg, style));
        }
    }
    out
}

/// Lo justo para los fixtures: CJK y emoji ocupan dos columnas.
fn unicode_wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFF00..=0xFF60 | 0x1F300..=0x1FAFF)
}

/// Rellena la fila hasta `cols` con espacios de fondo por defecto.
fn pad(mut row: Vec<CellView>, cols: usize) -> Vec<CellView> {
    let t = theme();
    while row.len() < cols {
        row.push(cell(' ', t.fg, t.bg, CellStyle::empty()));
    }
    row.truncate(cols);
    row
}

/// Las filas de prueba: todo lo que el contrato dice que hay que dibujar.
fn fixture_rows(cols: usize) -> Vec<Vec<CellView>> {
    let t = theme();
    let (fg, bg) = (t.fg, t.bg);
    let none = CellStyle::empty();
    let mut rows = Vec::new();

    // 16 colores, de frente y de fondo.
    let mut row = Vec::new();
    for (i, &color) in t.ansi.iter().enumerate() {
        row.extend(text(&format!("c{i:<2}"), color, bg, none));
    }
    rows.push(row);
    let mut row = Vec::new();
    for (i, &color) in t.ansi.iter().enumerate() {
        row.extend(text(&format!("b{i:<2}"), readable(fg, color), color, none));
    }
    rows.push(row);

    // 256 colores (el cubo) y truecolor: un degradé de fondo con texto encima.
    let mut row = Vec::new();
    for i in 0..cols {
        let n = 16 + (i * 7) % 216;
        let level = |v: usize| if v == 0 { 0 } else { (55 + v * 40) as u8 };
        let color = Color32::from_rgb(level(n / 36 % 6), level(n / 6 % 6), level(n % 6));
        row.push(cell(
            ['#', 'x', '@', '%'][i % 4],
            readable(fg, color),
            color,
            none,
        ));
    }
    rows.push(row);
    let mut row = Vec::new();
    for i in 0..cols {
        let x = (i * 255 / cols.max(1)) as u8;
        let back = Color32::from_rgb(x, 64, 255 - x);
        let front = Color32::from_rgb(255 - x, 255, x);
        let c = "truecolor·".chars().nth(i % 10).unwrap_or(' ');
        row.push(cell(c, front, back, none));
    }
    rows.push(row);

    // Negrita, cursiva, subrayado, tachado y sus mezclas; el subrayado cambia de color a mitad.
    let mut row = text("normal ", fg, bg, none);
    row.extend(text("negrita ", fg, bg, CellStyle::BOLD));
    row.extend(text("cursiva ", t.ansi[3], bg, CellStyle::ITALIC));
    row.extend(text(
        "ambas ",
        t.ansi[5],
        bg,
        CellStyle::BOLD | CellStyle::ITALIC,
    ));
    row.extend(text("subrayado", t.ansi[2], bg, CellStyle::UNDERLINE));
    row.extend(text("verde", t.ansi[4], bg, CellStyle::UNDERLINE));
    row.extend(text(" tachado ", fg, bg, CellStyle::STRIKE));
    row.extend(text(
        "todo",
        t.ansi[1],
        t.ansi[0],
        CellStyle::BOLD | CellStyle::ITALIC | CellStyle::UNDERLINE | CellStyle::STRIKE,
    ));
    rows.push(row);

    // Anchos y de respaldo: CJK, emoji, símbolos que no tiene la fuente.
    let mut row = text("漢字かな ", fg, bg, none);
    row.extend(text("😀🦀 ", fg, bg, none));
    row.extend(text("⏵→✓✗★ ", t.ansi[6], bg, none));
    row.extend(text("ünïcödé ", fg, bg, CellStyle::ITALIC));
    row.extend(text("漢", t.ansi[1], t.ansi[8], CellStyle::UNDERLINE));
    rows.push(row);

    // Elementos de bloque: rectángulos, no glifos.
    rows.push(text(
        "▀▄█▌▐▁▂▃▅▆▇▉▊▋▍▎▏▔▕▖▗▘▙▚▛▜▝▞▟ ░▒▓",
        t.ansi[2],
        bg,
        none,
    ));
    rows.push(text("████▀▀▀▀▄▄▄▄", t.ansi[4], t.ansi[3], none));

    // Cajas: la fuente las dibuja (no son bloques).
    rows.push(text("┌──┬──┐ ╔══╗ ╭──╮ ┏━━┓", fg, bg, none));
    rows.push(text("│  ┼  │ ║  ║ ╰──╯ ┗━━┛", fg, bg, none));
    rows.push(text("└──┴──┘ ╚══╝ ├─┤ ▲▼◀▶", fg, bg, none));

    // Selección: el fondo de la selección y el frente legible, ya aplicados.
    let mut row = text("antes ", fg, bg, none);
    let sel = t.selection;
    row.extend(text("seleccionado 漢 ok", readable(fg, sel), sel, none));
    row.extend(text(" después", fg, bg, none));
    rows.push(row);

    // Fondo por defecto (no se pinta) contra fondo propio igual de oscuro.
    let mut row = text("por defecto ", fg, bg, none);
    let own = Color32::from_rgb(bg.r().wrapping_add(1), bg.g(), bg.b());
    row.extend(text("fondo propio", fg, own, none));
    rows.push(row);

    // Texto común de terminal, para que haya volumen.
    rows.push(text(
        "$ cargo build --release && ./target/release/orion -- --help | less",
        fg,
        bg,
        none,
    ));
    rows.push(text(
        "warning: unused variable `x` → src/app/render.rs:42:5 (0.26.0)",
        t.ansi[3],
        bg,
        CellStyle::BOLD,
    ));

    rows.into_iter().map(|row| pad(row, cols)).collect()
}

/// Lo que dio una comparación.
struct Diff {
    max: u8,
    far: usize,
    total: usize,
}

fn compare(a: &[u8], b: &[u8]) -> (Diff, Vec<u8>) {
    let mut diff = Diff {
        max: 0,
        far: 0,
        total: a.len() / 4,
    };
    let mut image = Vec::with_capacity(a.len());
    for (pa, pb) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        let d = (0..4).map(|i| pa[i].abs_diff(pb[i])).max().unwrap_or(0);
        diff.max = diff.max.max(d);
        diff.far += usize::from(d > CLOSE);
        let v = d.saturating_mul(8);
        image.extend_from_slice(&[v, v, v, 255]);
    }
    (diff, image)
}

fn save(name: &str, size: [u32; 2], egui: &[u8], gpu: &[u8], diff: &[u8]) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/gpu-diff");
    let _ = std::fs::create_dir_all(&dir);
    for (suffix, data) in [("egui", egui), ("gpu", gpu), ("diff", diff)] {
        let path = dir.join(format!("{name}-{suffix}.png"));
        let _ = image::save_buffer(
            &path,
            data,
            size[0],
            size[1],
            image::ExtendedColorType::Rgba8,
        );
    }
    dir
}

/// Dibuja el fixture a escala `ppp` por los dos caminos y devuelve las dos imágenes.
fn draw_both(
    gpu: &Gpu,
    ppp: f32,
    light: bool,
    format: wgpu::TextureFormat,
) -> ([u32; 2], Vec<u8>, Vec<u8>) {
    let ctx = headless::context();
    if light {
        ctx.set_visuals(egui::Visuals::light());
    }
    let state = gpu.render_state(format);
    super::install(
        &state,
        super::Options {
            dithering: true,
            system_fonts: true,
        },
    )
    .expect("install");
    // Una pantalla chica: unas 100 columnas por 18 filas, y la grilla corrida a un lugar
    // cualquiera (como el margen de un panel), recortada justo antes del borde.
    let size = [(1000.0 * ppp) as u32, (360.0 * ppp) as u32];
    let origin = egui::pos2(26.0, 10.0);
    let clip = egui::Rect::from_min_max(egui::pos2(0.0, 10.0), egui::pos2(990.0, 350.0));
    let bg = theme().bg;
    let mut images = Vec::new();
    for gpu_path in [false, true] {
        let target = Target::new(&gpu.device, size, format);
        // Dos pasadas: la primera le da a egui la escala; la segunda es la que se mide.
        for _ in 0..2 {
            let output = ctx.run_ui(headless::input(size, ppp), |ui| {
                let cols =
                    ((clip.width() - origin.x) / headless::metrics(ui.ctx()).cell.x) as usize;
                let f = headless::grid_frame(ui.ctx(), origin, fixture_rows(cols), bg, clip);
                if gpu_path {
                    super::paint(ui.painter(), egui::Id::unique("panel"), &f);
                } else {
                    headless::paint_egui(ui.painter(), &f);
                }
            });
            headless::render(gpu, &state, &ctx, output, &target, bg);
        }
        assert!(super::healthy(), "la GPU falló dibujando");
        images.push(target.read(gpu));
    }
    let gpu_image = images.pop().unwrap();
    let egui_image = images.pop().unwrap();
    (size, egui_image, gpu_image)
}

#[test]
fn gpu_grid_matches_egui() {
    let Some(gpu) = headless::gpu("gpu_grid_matches_egui") else {
        return;
    };
    let mut failures = Vec::new();
    let cases = [
        ("1x", 1.0, false, wgpu::TextureFormat::Rgba8Unorm),
        ("1.5x", 1.5, false, wgpu::TextureFormat::Rgba8Unorm),
        ("2x", 2.0, false, wgpu::TextureFormat::Rgba8Unorm),
        // El tema claro cambia la curva de cobertura de los glifos.
        ("2x-claro", 2.0, true, wgpu::TextureFormat::Rgba8Unorm),
        // Un destino sRGB usa la otra salida del shader (la de eframe en algunas GPU).
        ("1x-srgb", 1.0, false, wgpu::TextureFormat::Rgba8UnormSrgb),
    ];
    for (name, ppp, light, format) in cases {
        let (size, egui, gpu_image) = draw_both(&gpu, ppp, light, format);
        let (diff, diff_image) = compare(&egui, &gpu_image);
        let few = (diff.total as f64 * FEW).ceil() as usize;
        println!(
            "{name}: {}×{} px, diferencia máxima {} niveles, {} píxeles a más de {CLOSE} (se toleran {few})",
            size[0], size[1], diff.max, diff.far
        );
        if diff.far > few || diff.max >= FAR {
            let dir = save(name, size, &egui, &gpu_image, &diff_image);
            failures.push(format!(
                "{name}: máx {} niveles, {} píxeles lejos (imágenes en {})",
                diff.max,
                diff.far,
                dir.display()
            ));
        } else if std::env::var("ORION_GPU_DIFF").is_ok() {
            // Para mirarlas aunque pase.
            save(name, size, &egui, &gpu_image, &diff_image);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Los glifos de egui: los cuadriláteros con textura de un frame teselado, en píxeles
/// (x0, y0, ancho, alto, color). La esquina de abajo a la izquierda no la mueve la cursiva.
fn egui_glyphs(primitives: &[egui::ClippedPrimitive], ppp: f32) -> Vec<[i32; 5]> {
    let mut out = Vec::new();
    for p in primitives {
        let egui::epaint::Primitive::Mesh(mesh) = &p.primitive else {
            continue;
        };
        let v = &mesh.vertices;
        let mut i = 0;
        while i + 4 <= v.len() {
            let quad = &v[i..i + 4];
            if quad.iter().all(|v| v.uv != egui::epaint::WHITE_UV) {
                let px = |x: f32| (x * ppp).round() as i32;
                let (x0, y0) = (px(quad[2].pos.x), px(quad[0].pos.y));
                let (x1, y1) = (px(quad[3].pos.x), px(quad[2].pos.y));
                let color = u32::from_le_bytes(quad[0].color.to_array()) as i32;
                out.push([x0, y0, x1 - x0, y1 - y0, color]);
                i += 4;
            } else {
                i += 1;
            }
        }
    }
    out.sort_unstable();
    out
}

/// Sin GPU (corre en CI): cada glifo de la GPU cae en el mismo píxel, con el mismo tamaño y color,
/// que el de egui. Es la parte de la comparación que más se rompe (bins, redondeos, alturas), y no
/// necesita dibujar nada: alcanza con comparar las instancias con los vértices de epaint.
#[test]
fn glyphs_land_where_egui_puts_them() {
    use super::glyphs::{self, FontSource, Glyphs};
    use super::row::{self, COLOR, MASK};
    for ppp in [1.0, 1.5, 2.0] {
        let ctx = headless::context();
        let size = [(1000.0 * ppp) as u32, (360.0 * ppp) as u32];
        let origin = egui::pos2(26.0, 10.0);
        let clip = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1000.0, 360.0));
        let mut frame = None;
        let mut output = None;
        for _ in 0..2 {
            if let Some(old) = output.as_mut() {
                let old: &mut egui::FullOutput = old;
                old.textures_delta.clear();
            }
            output = Some(ctx.run_ui(headless::input(size, ppp), |ui| {
                let cols =
                    ((clip.width() - origin.x) / headless::metrics(ui.ctx()).cell.x) as usize;
                let f =
                    headless::grid_frame(ui.ctx(), origin, fixture_rows(cols), theme().bg, clip);
                headless::paint_egui(ui.painter(), &f);
                frame = Some(f);
            }));
        }
        let (frame, mut output) = (frame.unwrap(), output.unwrap());
        output.textures_delta.clear();
        let expected = egui_glyphs(&ctx.tessellate(output.shapes, ppp), ppp);

        let source = ctx.fonts(|f| FontSource {
            definitions: std::sync::Arc::new(f.definitions().clone()),
            fingerprint: glyphs::fingerprint(f.definitions()),
        });
        let mut glyphs = Glyphs::new(4096, true);
        glyphs.sync(&source, ctx.global_style().visuals.text_options, ppp);
        let mut got = Vec::new();
        for r in &frame.rows {
            let (at, _) = row::origin(&frame, r);
            let mut instances = Vec::new();
            row::build(&mut glyphs, &frame, r, at, 0, &mut instances).expect("atlas");
            for i in instances {
                if i.kind & (MASK | COLOR) == 0 {
                    continue;
                }
                let [x0, y0, x1, y1] = i.rect;
                let (x0, y0) = ((x0 + at[0]) as i32, (y0 + at[1]) as i32);
                let (w, h) = ((x1 - i.rect[0]) as i32, (y1 - i.rect[1]) as i32);
                got.push([x0, y0, w, h, i.color as i32]);
            }
        }
        got.sort_unstable();
        assert!(
            expected.len() > 500,
            "{ppp}x: egui dibujó solo {} glifos",
            expected.len()
        );
        if got != expected {
            let only_egui: Vec<_> = expected
                .iter()
                .filter(|g| !got.contains(g))
                .take(8)
                .collect();
            let only_gpu: Vec<_> = got
                .iter()
                .filter(|g| !expected.contains(g))
                .take(8)
                .collect();
            panic!(
                "{ppp}x: {} glifos en egui y {} en la GPU.\nsolo en egui: {only_egui:?}\nsolo en la GPU: {only_gpu:?}",
                expected.len(),
                got.len()
            );
        }
    }
}
