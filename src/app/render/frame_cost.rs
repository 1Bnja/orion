//! Cuánto le cuesta a la CPU un frame de la terminal, medido sin ventana.
//!
//! Es la línea base para decidir (y después demostrar) si un renderer propio en la GPU vale la
//! pena. Corre el mismo `Session::draw` que la app sobre un `egui::Context` sin ventana y separa
//! el frame en sus etapas de CPU:
//!
//! - **parser**: los bytes de la shell entrando al `Term` (`vte`).
//! - **armar**: todo `draw`: la foto de la grilla y las formas de egui.
//! - **foto**: la parte de "armar" que saca del `Term` la foto de la grilla (`grid_build`):
//!   recorrer las filas que cambiaron, resolver sus colores y calcular su clave. Es lo que el
//!   renderer de GPU también necesita; el resto de "armar" es propio del camino de egui.
//! - **teselar**: egui convierte todas las formas en triángulos. Pasa en *cada* frame, cambie o
//!   no la pantalla, y es lo que un renderer por instancias en la GPU se ahorra.
//! - **subida**: los bytes de vértices e índices que `egui_wgpu` copia a la GPU por frame.
//!
//! No mide la GPU ni el tiempo de presentar: eso lo agrega la comparación con el renderer nuevo.
//!
//! ```sh
//! cargo test --release frame_cost -- --ignored --nocapture --test-threads=1
//! ```
//!
//! Siempre en `--release`: en debug nuestro código va con `opt-level = 1` y los números no dicen nada.

use super::super::session::Session;
use crate::config::FontSettings;
use alacritty_terminal::vte::ansi::Processor;
use eframe::egui;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// Frames que no se miden: llenan el atlas de glifos y la caché de filas, como en la app ya abierta.
const WARMUP: usize = 30;
/// Frames medidos por escenario.
const FRAMES: usize = 300;

/// Una pantalla en puntos de egui y su escala, como la ve `Session::draw`.
struct Screen {
    name: &'static str,
    points: egui::Vec2,
    ppp: f32,
}

const SCREENS: [Screen; 3] = [
    Screen {
        name: "MacBook 14\" (1512×982 pt, 2x)",
        points: egui::vec2(1512.0, 982.0),
        ppp: 2.0,
    },
    Screen {
        name: "1440p (2560×1440, 1x)",
        points: egui::vec2(2560.0, 1440.0),
        ppp: 1.0,
    },
    Screen {
        name: "4K a 150 % (2560×1440 pt, 1.5x)",
        points: egui::vec2(2560.0, 1440.0),
        ppp: 1.5,
    },
];

/// Qué hace la shell entre un frame y el siguiente.
#[derive(Clone, Copy)]
enum Scenario {
    /// Pantalla llena y quieta: solo parpadea el cursor. El caso más común.
    Idle,
    /// Un agente o un `cargo build` escribiendo: unas líneas por frame y la pantalla sube.
    Streaming,
    /// Una TUI que repinta todo (btop, vim haciendo scroll, lazygit): cada celda cambia.
    FullRedraw,
}

impl Scenario {
    fn name(self) -> &'static str {
        match self {
            Scenario::Idle => "quieta",
            Scenario::Streaming => "salida continua",
            Scenario::FullRedraw => "TUI que repinta todo",
        }
    }
}

/// Generador determinista: las mismas pantallas en cada corrida, para comparar entre ramas.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }
}

/// Líneas de log con colores ANSI de 16, como las de un compilador o un agente.
fn log_lines(rng: &mut Lcg, cols: usize, count: usize) -> Vec<u8> {
    const WORDS: [&str; 8] = [
        "Compiling",
        "Checking",
        "warning:",
        "src/app/render.rs:42:5",
        "alacritty_terminal",
        "Finished",
        "→",
        "0.26.0",
    ];
    let mut out = String::new();
    for _ in 0..count {
        let mut line = String::new();
        let _ = write!(line, "\x1b[90m[{:05}]\x1b[0m ", rng.next() % 100_000);
        let mut visible = 8;
        while visible < cols.saturating_sub(12) {
            let word = WORDS[rng.next() as usize % WORDS.len()];
            let color = 31 + rng.next() % 7;
            let _ = write!(line, "\x1b[{color}m{word}\x1b[0m ");
            visible += word.chars().count() + 1;
        }
        out.push_str(&line);
        out.push_str("\r\n");
    }
    out.into_bytes()
}

/// La pantalla entera reescrita desde arriba, con truecolor que cambia cada pocas celdas.
fn full_screen(rng: &mut Lcg, cols: usize, rows: usize) -> Vec<u8> {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789#%&*+-=|";
    let mut out = String::from("\x1b[H");
    for row in 0..rows {
        let _ = write!(out, "\x1b[{};1H", row + 1);
        for col in 0..cols {
            if col % 8 == 0 {
                let (r, g, b) = (rng.next() % 256, rng.next() % 256, rng.next() % 256);
                let _ = write!(out, "\x1b[38;2;{r};{g};{b}m");
            }
            if col % 24 == 0 {
                let shade = 20 + rng.next() % 40;
                let _ = write!(out, "\x1b[48;2;{shade};{shade};{shade}m");
            }
            out.push(CHARS[rng.next() as usize % CHARS.len()] as char);
        }
        out.push_str("\x1b[0m");
    }
    out.into_bytes()
}

/// Lo medido en un frame.
#[derive(Default, Clone, Copy)]
struct Frame {
    parse: Duration,
    build: Duration,
    grid: Duration,
    tessellate: Duration,
    upload_bytes: usize,
}

impl Frame {
    fn cpu(&self) -> Duration {
        self.parse + self.build + self.tessellate
    }
}

/// El percentil `p` (0..=100) de una lista ya ordenada.
fn percentile(sorted: &[Duration], p: usize) -> Duration {
    sorted[(sorted.len() - 1) * p / 100]
}

fn ms(d: Duration) -> String {
    format!("{:.2}", d.as_secs_f64() * 1000.0)
}

/// Corre un escenario en una pantalla y devuelve los frames medidos y el tamaño de la grilla.
fn run(screen: &Screen, scenario: Scenario) -> (Vec<Frame>, (u16, u16)) {
    let ctx = egui::Context::default();
    let settings = FontSettings::default();
    crate::fonts::apply_font(&ctx, &settings.family);

    let input = || {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen.points)),
            ..Default::default()
        };
        raw.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(screen.ppp);
        raw
    };

    // Una shell de verdad, como la app, aunque su salida no se lee: los bytes los ponemos nosotros.
    let mut session = Session::new_in(&ctx, (80, 24), crate::pty::usable_shell(0), None)
        .expect("no se pudo abrir una shell");
    let mut parser = Processor::new();
    let mut rng = Lcg(0x0710_4ACE);

    let frame = |session: &mut Session, parser: &mut Processor, rng: &mut Lcg, first: bool| {
        let (cols, rows) = (session.grid.0 as usize, session.grid.1 as usize);
        let bytes = match (scenario, first) {
            (_, true) | (Scenario::FullRedraw, false) => full_screen(rng, cols, rows),
            (Scenario::Streaming, false) => log_lines(rng, cols, 4),
            (Scenario::Idle, false) => Vec::new(),
        };
        let t = Instant::now();
        parser.advance(&mut session.term, &bytes);
        let parse = t.elapsed();

        let t = Instant::now();
        let mut out = ctx.run_ui(input(), |ui| {
            session.draw(ui, &settings, false, true);
        });
        let build = t.elapsed();
        let grid = session.grid_cache.last_build;

        let t = Instant::now();
        let primitives = ctx.tessellate(std::mem::take(&mut out.shapes), out.pixels_per_point);
        let tessellate = t.elapsed();
        out.textures_delta.clear(); // sin ventana nadie sube las texturas

        let upload_bytes = primitives
            .iter()
            .filter_map(|p| match &p.primitive {
                egui::epaint::Primitive::Mesh(mesh) => Some(
                    mesh.vertices.len() * std::mem::size_of::<egui::epaint::Vertex>()
                        + mesh.indices.len() * std::mem::size_of::<u32>(),
                ),
                egui::epaint::Primitive::Callback(_) => None,
            })
            .sum();
        Frame {
            parse,
            build,
            grid,
            tessellate,
            upload_bytes,
        }
    };

    // El primer frame fija el tamaño de la grilla; el segundo ya llena la pantalla entera.
    frame(&mut session, &mut parser, &mut rng, true);
    frame(&mut session, &mut parser, &mut rng, true);
    for _ in 0..WARMUP {
        frame(&mut session, &mut parser, &mut rng, false);
    }
    let frames = (0..FRAMES)
        .map(|_| frame(&mut session, &mut parser, &mut rng, false))
        .collect();
    let grid = session.grid;
    let _ = session.shell.child.kill();
    (frames, grid)
}

/// La tabla de un escenario: percentiles por etapa y cuánto del presupuesto de cada frecuencia usa.
fn report(screen: &Screen, scenario: Scenario, frames: &[Frame], grid: (u16, u16)) -> String {
    let sorted = |f: fn(&Frame) -> Duration| {
        let mut v: Vec<Duration> = frames.iter().map(f).collect();
        v.sort();
        v
    };
    let parse = sorted(|f| f.parse);
    let build = sorted(|f| f.build);
    let photo = sorted(|f| f.grid);
    let tess = sorted(|f| f.tessellate);
    let cpu = sorted(Frame::cpu);
    let upload = frames.iter().map(|f| f.upload_bytes).sum::<usize>() / frames.len();
    let p95 = percentile(&cpu, 95).as_secs_f64() * 1000.0;
    let budget = |hz: f64| format!("{:>4.0} %", p95 / (1000.0 / hz) * 100.0);
    format!(
        "{} · {} · grilla {}×{} ({} celdas)\n\
         \x20 etapa       p50 ms   p95 ms   máx ms\n\
         \x20 parser     {:>7}  {:>7}  {:>7}\n\
         \x20 armar      {:>7}  {:>7}  {:>7}\n\
         \x20  └ foto    {:>7}  {:>7}  {:>7}\n\
         \x20 teselar    {:>7}  {:>7}  {:>7}\n\
         \x20 total CPU  {:>7}  {:>7}  {:>7}\n\
         \x20 subida a la GPU por frame: {:.0} KB ({:.1} MB/s a 144 Hz)\n\
         \x20 presupuesto usado (p95): 60 Hz {} · 144 Hz {} · 240 Hz {}\n",
        screen.name,
        scenario.name(),
        grid.0,
        grid.1,
        grid.0 as usize * grid.1 as usize,
        ms(percentile(&parse, 50)),
        ms(percentile(&parse, 95)),
        ms(*parse.last().unwrap()),
        ms(percentile(&build, 50)),
        ms(percentile(&build, 95)),
        ms(*build.last().unwrap()),
        ms(percentile(&photo, 50)),
        ms(percentile(&photo, 95)),
        ms(*photo.last().unwrap()),
        ms(percentile(&tess, 50)),
        ms(percentile(&tess, 95)),
        ms(*tess.last().unwrap()),
        ms(percentile(&cpu, 50)),
        ms(percentile(&cpu, 95)),
        ms(*cpu.last().unwrap()),
        upload as f64 / 1024.0,
        upload as f64 * 144.0 / (1024.0 * 1024.0),
        budget(60.0),
        budget(144.0),
        budget(240.0),
    )
}

/// La línea base: cada escenario en cada pantalla. Imprime la tabla; no falla por lento, porque
/// los números dependen de la máquina. Se compara contra sí misma en otra rama o en otro equipo.
#[test]
#[ignore = "medición: cargo test --release frame_cost -- --ignored --nocapture --test-threads=1"]
fn frame_cost() {
    if cfg!(debug_assertions) {
        eprintln!("ojo: compilado en debug, los números no sirven. Usa --release.");
    }
    for screen in &SCREENS {
        for scenario in [Scenario::Idle, Scenario::Streaming, Scenario::FullRedraw] {
            let (frames, grid) = run(screen, scenario);
            println!("{}", report(screen, scenario, &frames, grid));
        }
    }
}
