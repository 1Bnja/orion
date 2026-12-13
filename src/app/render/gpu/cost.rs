//! Cuánto cuesta un frame de la grilla en la GPU, con los mismos escenarios y pantallas que
//! `render::frame_cost` (la línea base del camino de egui), para ponerlos lado a lado.
//!
//! Mide, por frame:
//!
//! - **prepare**: el tiempo de CPU de `prepare` y `finish_prepare` del callback: armar las
//!   instancias de las filas nuevas, rasterizar los glifos que falten y entregarle a wgpu lo que
//!   hay que subir. Es lo que reemplaza a "armar + teselar" de egui.
//! - **subida**: los bytes que se le entregan a la GPU (instancias, tabla de orígenes, atlas).
//! - **GPU**: el tiempo del pase que dibuja la grilla en la GPU, con marcas de tiempo, si el
//!   adaptador las tiene (`TIMESTAMP_QUERY`).
//!
//! La grilla no sale de un `Term` (eso es de quien arma el `GridFrame`): se arma directo, con
//! contenido parecido al de `frame_cost` (líneas de log con colores de 16 y una pantalla de
//! truecolor que cambia entera), y el tamaño de grilla que tendría `Session::draw` en cada pantalla.
//!
//! ```sh
//! cargo test --release gpu_frame_cost -- --ignored --nocapture --test-threads=1
//! ```

use super::super::grid_frame::{CellStyle, CellView, GridFrame, RowView};
use super::glyphs::{self, FontSource};
use super::headless::{self, Gpu};
use super::{GridCallback, Options, Renderer};
use crate::colors::theme;
use eframe::egui::{self, Color32};
use eframe::egui_wgpu::wgpu;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

const WARMUP: usize = 30;
const FRAMES: usize = 300;

/// Lo mismo que `frame_cost::SCREENS`.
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

#[derive(Clone, Copy)]
enum Scenario {
    Idle,
    Streaming,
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

/// El mismo generador que `frame_cost`.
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

/// Una línea de log como las de `frame_cost::log_lines`: un número gris y palabras de colores.
fn log_line(rng: &mut Lcg, cols: usize) -> Vec<CellView> {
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
    let t = theme();
    let mut row = Vec::with_capacity(cols);
    let push = |s: &str, fg: Color32, row: &mut Vec<CellView>| {
        for c in s.chars() {
            row.push(CellView {
                c,
                fg,
                bg: t.bg,
                style: CellStyle::empty(),
            });
        }
    };
    push(
        &format!("[{:05}] ", rng.next() % 100_000),
        t.ansi[8],
        &mut row,
    );
    while row.len() < cols.saturating_sub(12) {
        let word = WORDS[rng.next() as usize % WORDS.len()];
        let color = t.ansi[1 + rng.next() as usize % 7];
        push(word, color, &mut row);
        push(" ", t.fg, &mut row);
    }
    push(&" ".repeat(cols), t.fg, &mut row);
    row.truncate(cols);
    row
}

/// Una fila de `frame_cost::full_screen`: caracteres al azar, frente truecolor cada 8 columnas y
/// fondo cada 24.
fn noise_line(rng: &mut Lcg, cols: usize) -> Vec<CellView> {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789#%&*+-=|";
    let (mut fg, mut bg) = (Color32::WHITE, Color32::BLACK);
    (0..cols)
        .map(|col| {
            if col % 8 == 0 {
                let (r, g, b) = (rng.next() % 256, rng.next() % 256, rng.next() % 256);
                fg = Color32::from_rgb(r as u8, g as u8, b as u8);
            }
            if col % 24 == 0 {
                let shade = (20 + rng.next() % 40) as u8;
                bg = Color32::from_rgb(shade, shade, shade);
            }
            CellView {
                c: CHARS[rng.next() as usize % CHARS.len()] as char,
                fg,
                bg,
                style: CellStyle::empty(),
            }
        })
        .collect()
}

/// Lo medido en un frame.
#[derive(Clone, Copy, Default)]
struct Frame {
    prepare: Duration,
    upload: usize,
    gpu: Option<Duration>,
}

fn percentile(sorted: &[Duration], p: usize) -> Duration {
    sorted[(sorted.len() - 1) * p / 100]
}

fn ms(d: Duration) -> String {
    format!("{:.3}", d.as_secs_f64() * 1000.0)
}

/// Marcas de tiempo al principio y al final del pase, si la GPU las tiene.
struct Timer {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    period: f32,
}

impl Timer {
    fn new(gpu: &Gpu) -> Option<Self> {
        if !gpu
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
        {
            return None;
        }
        let queries = gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("orion_tiempos"),
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        let buffer = |usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("orion_tiempos"),
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(Self {
            queries,
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            read: buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
            period: gpu.queue.get_timestamp_period(),
        })
    }

    /// Lee las marcas del último pase. Se resuelven en otro envío, después de que el pase
    /// terminó: con Metal, resolverlas en el mismo envío trae la marca del final del pase
    /// anterior.
    fn read(&self, gpu: &Gpu) -> Duration {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.resolve_query_set(&self.queries, 0..2, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.read, 0, 16);
        gpu.queue.submit([encoder.finish()]);
        let slice = self.read.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("la GPU no terminó");
        let ticks = {
            let data = slice.get_mapped_range().expect("marcas de tiempo");
            let t: &[u64] = bytemuck::cast_slice(&data);
            t[1].saturating_sub(t[0])
        };
        self.read.unmap();
        Duration::from_nanos((ticks as f64 * self.period as f64) as u64)
    }
}

/// Corre un escenario en una pantalla.
/// Lo que tarda la GPU en un pase que solo limpia la pantalla: el piso de "pase en la GPU", que
/// también limpia. Lo que sobra es la grilla.
fn clear_only(gpu: &Gpu, target: &headless::Target, timer: &Timer) -> Duration {
    let mut times: Vec<Duration> = (0..50)
        .map(|_| {
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("orion_solo_limpiar"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                    query_set: &timer.queries,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
                ..Default::default()
            }));
            gpu.queue.submit([encoder.finish()]);
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            timer.read(gpu)
        })
        .collect();
    times.sort();
    percentile(&times, 50)
}

fn run(
    gpu: &Gpu,
    screen: &Screen,
    scenario: Scenario,
) -> (Vec<Frame>, (usize, usize), Option<Duration>) {
    let size_px = [
        (screen.points.x * screen.ppp) as u32,
        (screen.points.y * screen.ppp) as u32,
    ];
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let ctx = headless::context();
    // Una pasada para que egui sepa la escala y cargue las fuentes.
    let mut m = None;
    headless::run_discarding(&ctx, headless::input(size_px, screen.ppp), |ui| {
        m = Some(headless::metrics(ui.ctx()));
    });
    let m = m.expect("métricas");
    let fonts = ctx.fonts(|f| FontSource {
        definitions: Arc::new(f.definitions().clone()),
        fingerprint: glyphs::fingerprint(f.definitions()),
    });
    let text_options = ctx.global_style().visuals.text_options;

    // Como `Session::draw`: el marco del panel (8 pt), el margen de la izquierda (16 + 10) y
    // 10 arriba y abajo.
    let area = egui::Rect::from_min_max(
        egui::pos2(8.0, 8.0),
        (screen.points - egui::vec2(8.0, 8.0)).to_pos2(),
    );
    let text = egui::Rect::from_min_max(
        area.min + egui::vec2(16.0, 10.0),
        area.max - egui::vec2(10.0, 10.0),
    );
    let (cols, rows) = crate::grid::grid_size(text.size(), m.cell);
    let (cols, rows) = (cols as usize, rows as usize);
    let clip = egui::Rect::from_x_y_ranges(area.x_range(), text.y_range());
    let mut h = DefaultHasher::new();
    (m.cell.x.to_bits(), m.cell.y.to_bits(), screen.ppp.to_bits()).hash(&mut h);
    let style_key = h.finish();

    let mut renderer = Renderer::new(
        &gpu.device,
        format,
        Options {
            dithering: true,
            system_fonts: false,
        },
    );
    let target = headless::Target::new(&gpu.device, size_px, format);
    let timer = Timer::new(gpu);
    let clear = timer.as_ref().map(|t| clear_only(gpu, &target, t));
    let pane = egui::Id::unique("panel");
    let mut rng = Lcg(0x0710_4ACE);

    let mut screen_rows: Vec<RowView> = Vec::new();
    let row = |cells: Vec<CellView>| headless::row_view(cells, 0.0, style_key);
    // La pantalla llena, como después del primer frame de `frame_cost`.
    for _ in 0..rows {
        screen_rows.push(match scenario {
            Scenario::FullRedraw => row(noise_line(&mut rng, cols)),
            _ => row(log_line(&mut rng, cols)),
        });
    }

    let mut frame = |pass: u64, screen_rows: &mut Vec<RowView>, rng: &mut Lcg| {
        match scenario {
            Scenario::Idle => {}
            Scenario::Streaming => {
                screen_rows.drain(..4);
                for _ in 0..4 {
                    screen_rows.push(row(log_line(rng, cols)));
                }
            }
            Scenario::FullRedraw => {
                for r in screen_rows.iter_mut() {
                    *r = row(noise_line(rng, cols));
                }
            }
        }
        let grid = GridFrame {
            left: text.min.x,
            cell: m.cell,
            text_dy: m.text_dy,
            pixels_per_point: screen.ppp,
            font: m.font.clone(),
            bold_font: m.bold_font.clone(),
            default_bg: theme().bg,
            style_key,
            clip,
            rows: screen_rows
                .iter()
                .enumerate()
                .map(|(i, r)| RowView {
                    top: text.min.y + i as f32 * m.cell.y,
                    ..r.clone()
                })
                .collect(),
        };

        let job = GridCallback {
            pane,
            frame: grid,
            fonts: fonts.clone(),
            text_options,
            pass,
        };
        let t = Instant::now();
        renderer
            .prepare(&gpu.device, &gpu.queue, size_px, &job)
            .expect("prepare");
        renderer
            .finish(&gpu.device, &gpu.queue, pass)
            .expect("finish");
        let prepare = t.elapsed();
        let upload = renderer.take_uploaded();

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut rp = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("orion_grilla_medida"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target.view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    timestamp_writes: timer.as_ref().map(|t| wgpu::RenderPassTimestampWrites {
                        query_set: &t.queries,
                        beginning_of_pass_write_index: Some(0),
                        end_of_pass_write_index: Some(1),
                    }),
                    ..Default::default()
                })
                .forget_lifetime();
            let info = egui::PaintCallbackInfo {
                viewport: clip,
                clip_rect: clip,
                pixels_per_point: screen.ppp,
                screen_size_px: size_px,
            };
            renderer.paint(pane, &info, clip, &mut rp);
        }
        gpu.queue.submit([encoder.finish()]);
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let gpu_time = timer.as_ref().map(|t| t.read(gpu));
        Frame {
            prepare,
            upload,
            gpu: gpu_time,
        }
    };

    for pass in 0..WARMUP as u64 {
        frame(pass, &mut screen_rows, &mut rng);
    }
    let frames = (0..FRAMES as u64)
        .map(|i| frame(WARMUP as u64 + i, &mut screen_rows, &mut rng))
        .collect();
    (frames, (cols, rows), clear)
}

fn report(
    screen: &Screen,
    scenario: Scenario,
    frames: &[Frame],
    grid: (usize, usize),
    clear: Option<Duration>,
) -> String {
    let mut prepare: Vec<Duration> = frames.iter().map(|f| f.prepare).collect();
    prepare.sort();
    let mut gpu: Vec<Duration> = frames.iter().filter_map(|f| f.gpu).collect();
    gpu.sort();
    let upload = frames.iter().map(|f| f.upload).sum::<usize>() / frames.len();
    let max_upload = frames.iter().map(|f| f.upload).max().unwrap_or(0);
    let p95 = percentile(&prepare, 95).as_secs_f64() * 1000.0;
    let budget = |hz: f64| format!("{:>4.0} %", p95 / (1000.0 / hz) * 100.0);
    let gpu_line = if gpu.is_empty() {
        "  GPU: sin marcas de tiempo en este adaptador\n".to_string()
    } else {
        format!(
            "  pase en la GPU {:>7}  {:>7}  {:>7}   (solo limpiar la pantalla: {} ms)\n",
            ms(percentile(&gpu, 50)),
            ms(percentile(&gpu, 95)),
            ms(*gpu.last().unwrap()),
            clear.map(ms).unwrap_or_default(),
        )
    };
    format!(
        "{} · {} · grilla {}×{} ({} celdas)\n\
         \x20 etapa            p50 ms   p95 ms   máx ms\n\
         \x20 prepare (CPU) {:>7}  {:>7}  {:>7}\n\
         {}\
         \x20 subida a la GPU por frame: {:.1} KB en promedio, {:.1} KB como máximo ({:.2} MB/s a 144 Hz)\n\
         \x20 presupuesto de CPU usado (p95): 60 Hz {} · 144 Hz {} · 240 Hz {}\n",
        screen.name,
        scenario.name(),
        grid.0,
        grid.1,
        grid.0 * grid.1,
        ms(percentile(&prepare, 50)),
        ms(percentile(&prepare, 95)),
        ms(*prepare.last().unwrap()),
        gpu_line,
        upload as f64 / 1024.0,
        max_upload as f64 / 1024.0,
        upload as f64 * 144.0 / (1024.0 * 1024.0),
        budget(60.0),
        budget(144.0),
        budget(240.0),
    )
}

#[test]
#[ignore = "medición: cargo test --release gpu_frame_cost -- --ignored --nocapture --test-threads=1"]
fn gpu_frame_cost() {
    if cfg!(debug_assertions) {
        eprintln!("ojo: compilado en debug, los números no sirven. Usa --release.");
    }
    let Some(gpu) = headless::gpu("gpu_frame_cost") else {
        return;
    };
    let info = gpu.adapter.get_info();
    println!("GPU: {} ({:?})\n", info.name, info.backend);
    for screen in &SCREENS {
        for scenario in [Scenario::Idle, Scenario::Streaming, Scenario::FullRedraw] {
            let (frames, grid, clear) = run(&gpu, screen, scenario);
            println!("{}", report(screen, scenario, &frames, grid, clear));
        }
    }
}
