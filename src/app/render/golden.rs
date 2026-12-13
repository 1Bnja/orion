//! La red de seguridad del dibujo con egui: los triángulos exactos de unas pantallas fijas.
//!
//! Corre el mismo `Session::draw` que la app sobre un `egui::Context` sin ventana (como
//! `frame_cost`), tesela lo que dibujó y resume los vértices e índices en un hash. Los hashes
//! guardados abajo salieron del código de antes de separar la foto de la grilla (`GridFrame`) de su
//! dibujo: mientras den lo mismo, el camino de egui no cambió ni un píxel.
//!
//! Las pantallas cubren lo que la grilla sabe dibujar: colores de 16, 256 y truecolor, inverso,
//! tenue, oculto, negrita, cursiva, subrayado, tachado, caracteres anchos (CJK y emoji), elementos
//! de bloque, cajas, selección, bloques de comandos (uno colapsado), el historial y la pantalla
//! alternativa. Cada paso cambia algo y vuelve a dibujar, así que también cubre las filas que se
//! reusan de un frame al siguiente.
//!
//! Usa las fuentes que trae egui y no las del sistema: así el resultado no depende de qué fuentes
//! tenga instalada la máquina. ponytail: los hashes se tomaron en macOS (Apple M5); en Windows y
//! Linux el test queda ignorado porque no se pudo comprobar que la rasterización dé los mismos bits
//! ahí. Si alguna vez se comprueba, basta con quitar el `cfg_attr`.
//!
//! Si un cambio *quiere* cambiar el dibujo, el test imprime los hashes nuevos para copiarlos.

use super::super::session::Session;
use crate::blocks::{MarkScanner, Piece};
use crate::config::FontSettings;
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::vte::ansi::Processor;
use eframe::egui;
use std::time::Duration;

/// FNV-1a de 64 bits: estable entre versiones de Rust y plataformas, a diferencia de
/// `DefaultHasher`, que no promete nada entre versiones.
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }

    fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }
}

/// El hash de lo que egui le mandaría a la GPU: cada malla con su recorte, su textura, sus
/// vértices (posición, coordenadas de textura y color, bit a bit) y sus índices.
fn hash_primitives(primitives: &[egui::ClippedPrimitive]) -> u64 {
    let mut h = Fnv::new();
    for p in primitives {
        let clip = p.clip_rect;
        for v in [clip.min.x, clip.min.y, clip.max.x, clip.max.y] {
            h.f32(v);
        }
        match &p.primitive {
            egui::epaint::Primitive::Mesh(mesh) => {
                match mesh.texture_id {
                    egui::TextureId::Managed(id) => h.bytes(&[0, id as u8]),
                    egui::TextureId::User(id) => h.bytes(&[1, id as u8]),
                }
                h.u32(mesh.vertices.len() as u32);
                for v in &mesh.vertices {
                    h.f32(v.pos.x);
                    h.f32(v.pos.y);
                    h.f32(v.uv.x);
                    h.f32(v.uv.y);
                    h.bytes(&v.color.to_array());
                }
                h.u32(mesh.indices.len() as u32);
                for &i in &mesh.indices {
                    h.u32(i);
                }
            }
            egui::epaint::Primitive::Callback(_) => h.bytes(&[2]),
        }
    }
    h.0
}

/// Las fuentes que trae egui, con las familias que Orion espera (negrita y la de su interfaz).
fn egui_fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let mono = fonts.families[&egui::FontFamily::Monospace].clone();
    let proportional = fonts.families[&egui::FontFamily::Proportional].clone();
    fonts.families.insert(crate::fonts::bold_family(), mono);
    fonts
        .families
        .insert(crate::fonts::medium_family(), proportional);
    fonts
}

/// Una sesión sin ventana y su forma de dibujarla: cada `frame` dibuja, tesela y devuelve el hash.
struct Bench {
    ctx: egui::Context,
    settings: FontSettings,
    session: Session,
    parser: Processor,
    marks: MarkScanner,
    screen: egui::Vec2,
    ppp: f32,
}

impl Bench {
    fn new(screen: egui::Vec2, ppp: f32) -> Self {
        let ctx = egui::Context::default();
        ctx.set_fonts(egui_fonts());
        let settings = FontSettings::default();
        // La shell existe (como en la app) pero su salida no se lee: los bytes los pone el test.
        let session = Session::new_in(&ctx, (80, 24), crate::pty::usable_shell(0), None)
            .expect("no se pudo abrir una shell");
        let mut bench = Self {
            ctx,
            settings,
            session,
            parser: Processor::new(),
            marks: MarkScanner::default(),
            screen,
            ppp,
        };
        // El primer frame fija el tamaño de la grilla: lo que se escriba después ya no se reacomoda.
        bench.frame();
        bench
    }

    /// Bytes de la shell, con sus marcas OSC 133 (como `Session::process_output`).
    fn feed(&mut self, bytes: &[u8]) {
        for piece in self.marks.feed(bytes) {
            match piece {
                Piece::Data(data) => self.parser.advance(&mut self.session.term, &data),
                Piece::Mark(mark) => self.session.blocks.on_mark(mark, &self.session.term),
            }
        }
        self.session.blocks.after_output(&self.session.term);
        // Lo que tardó cada comando sale en su etiqueta: fijo, para que el dibujo no dependa del reloj.
        for (i, block) in self.session.blocks.list.iter_mut().enumerate() {
            if block.duration.is_some() {
                block.duration = Some(Duration::from_millis(120 + 1000 * i as u64));
            }
        }
    }

    fn frame(&mut self) -> u64 {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.screen)),
            ..Default::default()
        };
        raw.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(self.ppp);
        let session = &mut self.session;
        let settings = &self.settings;
        // `active = false`: cursor hueco y sin parpadeo, que si no depende del reloj.
        let mut out = self.ctx.run_ui(raw, |ui| {
            session.draw(ui, settings, false, false);
        });
        let primitives = self
            .ctx
            .tessellate(std::mem::take(&mut out.shapes), out.pixels_per_point);
        out.textures_delta.clear(); // sin ventana no hay dónde subir las letras
        hash_primitives(&primitives)
    }

    fn select(&mut self, from: (i32, usize), to: (i32, usize), ty: SelectionType) {
        let point = |(line, col): (i32, usize)| Point::new(Line(line), Column(col));
        let mut selection = Selection::new(ty, point(from), Side::Left);
        selection.update(point(to), Side::Right);
        self.session.term.selection = Some(selection);
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = self.session.shell.child.kill();
    }
}

/// Un comando con su prompt y sus marcas, como los manda la integración de la shell.
fn command(cmd: &str, output: &str, code: i32) -> String {
    format!(
        "\x1b]133;A\x07\x1b[32m~/orion\x1b[0m $ \x1b]133;B\x07{cmd}\r\n\x1b]133;C\x07{output}\x1b]133;D;{code}\x07"
    )
}

/// Una línea con cada estilo y cada clase de color que la grilla sabe dibujar.
fn styles() -> String {
    [
        "\x1b[31mrojo\x1b[0m \x1b[92mverde claro\x1b[0m \x1b[44;37m azul \x1b[0m ",
        "\x1b[38;5;208mnaranja256\x1b[0m \x1b[48;5;24m fondo256 \x1b[0m \x1b[38;5;244mgris\x1b[0m ",
        "\x1b[38;2;255;100;0mtrue\x1b[48;2;10;20;30mcolor\x1b[0m ",
        // Poco contraste: el texto se aclara solo sobre fondos de color.
        "\x1b[38;2;40;40;40;48;2;50;50;50mcasi igual\x1b[0m\r\n",
        "\x1b[7minverso\x1b[27m \x1b[2mtenue\x1b[22m \x1b[8moculto\x1b[28m ",
        "\x1b[1mnegrita\x1b[0m \x1b[3mcursiva\x1b[0m \x1b[1;3mlas dos\x1b[0m ",
        "\x1b[4msubrayado\x1b[0m \x1b[4:3mondulado\x1b[0m \x1b[9mtachado\x1b[0m ",
        "\x1b[1;4;9;35mtodo junto\x1b[0m\r\n",
        "漢字テスト 😀🚀 ⏵ é ñ → λ\r\n",
        "▀▄█░▒▓▌▐▖▗▘▙▚▛▜▝▞▟ \x1b[33m▁▂▃▄▅▆▇█\x1b[0m \x1b[46;31m▀▄\x1b[0m\r\n",
        "┌──┬──┐ ╭─╮ ═║╔╗\r\n│ab│cd│ ╰─╯\r\n├──┼──┤\r\n└──┴──┘\r\n",
    ]
    .concat()
}

/// Muchas líneas numeradas: llenan la pantalla y dejan historial para hacer scroll.
fn log(lines: usize) -> String {
    (0..lines)
        .map(|i| {
            format!(
                "\x1b[90m[{i:03}]\x1b[0m \x1b[3{}mlínea de salida {i}\x1b[0m\r\n",
                i % 7 + 1
            )
        })
        .collect()
}

/// Una TUI de pantalla completa (pantalla alternativa) con cajas, colores y fondos.
fn tui(cols: usize, rows: usize) -> String {
    let mut out = String::from("\x1b[?1049h\x1b[H\x1b[2J");
    for row in 0..rows {
        out.push_str(&format!("\x1b[{};1H", row + 1));
        for col in 0..cols {
            let edge_row = row == 0 || row + 1 == rows;
            let edge_col = col == 0 || col + 1 == cols;
            let c = match (edge_row, edge_col) {
                (true, true) => '+',
                (true, false) => '─',
                (false, true) => '│',
                _ if (row * 7 + col * 3) % 11 == 0 => '█',
                _ if (row + col) % 5 == 0 => '░',
                _ => char::from(b'a' + ((row * 13 + col) % 26) as u8),
            };
            if col % 6 == 0 {
                out.push_str(&format!(
                    "\x1b[38;2;{};{};{}m\x1b[48;5;{}m",
                    (row * 9) % 256,
                    (col * 5) % 256,
                    200,
                    232 + (row + col) % 24
                ));
            }
            out.push(c);
        }
        out.push_str("\x1b[0m");
    }
    out
}

/// Los pasos: qué se hace antes de cada frame. El hash de cada frame va en el mismo orden.
fn run(screen: egui::Vec2, ppp: f32) -> Vec<u64> {
    let mut b = Bench::new(screen, ppp);
    let mut hashes = Vec::new();
    let (cols, rows) = (b.session.grid.0 as usize, b.session.grid.1 as usize);

    // 1. Un comando con mucha salida (deja historial), otro con los estilos y uno que falla.
    b.feed(command("cargo build", &log(rows + 10), 0).as_bytes());
    b.feed(command("cat estilos.txt", &styles(), 0).as_bytes());
    b.feed(command("false", "\x1b[31merror: algo salió mal\x1b[0m\r\n", 1).as_bytes());
    b.feed(b"\x1b]133;A\x07\x1b[32m~/orion\x1b[0m $ \x1b]133;B\x07ls");
    hashes.push(b.frame());
    // 2. Sin cambios: las filas salen de lo guardado.
    hashes.push(b.frame());
    // 3. Una selección de varias líneas, desde la mitad de una fila.
    let bottom = rows as i32 - 1;
    b.select((bottom - 8, 5), (bottom - 4, 12), SelectionType::Simple);
    hashes.push(b.frame());
    // 4. Se colapsa el bloque de los estilos (y se quita la selección).
    b.session.term.selection = None;
    let styled = b.session.blocks.list.len() - 3;
    b.session.blocks.list[styled].collapsed = true;
    hashes.push(b.frame());
    // 5. Se escribe en la línea del prompt: cambia una fila.
    b.feed(b" -la");
    hashes.push(b.frame());
    // 6. Scroll hacia atrás en el historial, con una selección por líneas.
    b.session.term.scroll_display(Scroll::Delta(6));
    b.select((-3, 0), (-1, 0), SelectionType::Lines);
    hashes.push(b.frame());
    // 7. De vuelta abajo y se expande el bloque.
    b.session.term.selection = None;
    b.session.term.scroll_display(Scroll::Bottom);
    b.session.blocks.list[styled].collapsed = false;
    hashes.push(b.frame());
    // 8. Una TUI que ocupa toda la pantalla alternativa.
    b.feed(tui(cols, rows).as_bytes());
    hashes.push(b.frame());
    // 9. La TUI cambia una sola celda (el reloj de btop, un spinner).
    b.feed(b"\x1b[3;5H\x1b[1;33m*\x1b[0m");
    hashes.push(b.frame());
    // 10. Se va de la pantalla alternativa: vuelve la shell tal como estaba.
    b.feed(b"\x1b[?1049l");
    hashes.push(b.frame());
    // 11. Un carácter ancho que no cabe al final de la fila salta a la siguiente.
    b.feed(format!("\r\n{}漢字", "x".repeat(cols - 1)).as_bytes());
    hashes.push(b.frame());
    hashes
}

/// MacBook (2x) y una pantalla a 125 %, donde el redondeo a píxeles no es exacto.
const GOLDEN_2X: [u64; 11] = [
    0xee4751c89bffd413,
    0xee4751c89bffd413,
    0x232307542480fdcb,
    0x585083e91e7866a4,
    0x66379ef6858968dd,
    0xa4877135f099718f,
    0x4e632939327a965a,
    0x07f4fa90bf91406e,
    0xe95830f96196100c,
    0x186581f98955a512,
    0xc519a58569b3f5b9,
];
const GOLDEN_125: [u64; 11] = [
    0x661800a0b256c08b,
    0x661800a0b256c08b,
    0x6622039372b2ce5b,
    0x9362c09e6c993708,
    0x305fa8c65adae6f4,
    0xaaa5cacdf41e842f,
    0x0ea45ad71021d41a,
    0x844a39ccd6bf0d64,
    0x5626b96ba3f913d8,
    0x0ea45ad71021d41a,
    0x7159fe34dad75d51,
];

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "los hashes se tomaron en macOS: ver el encabezado"
)]
fn egui_draws_the_same_triangles() {
    let screens = [
        (egui::vec2(900.0, 560.0), 2.0, &GOLDEN_2X),
        (egui::vec2(1100.0, 640.0), 1.25, &GOLDEN_125),
    ];
    for (screen, ppp, golden) in screens {
        let hashes = run(screen, ppp);
        assert_eq!(
            hashes,
            golden.to_vec(),
            "el dibujo con egui cambió a {ppp}x; si es a propósito, los nuevos son:\n{hashes:#018x?}"
        );
    }
}
