//! Lo que comparten los tests de la GPU: un dispositivo de wgpu sin ventana, un `egui::Context`
//! con las fuentes de Orion, la grilla dibujada por el camino de egui (las formas de
//! `render::build_row`, armadas desde un `GridFrame`) y el dibujo de un frame de egui a una
//! textura fuera de pantalla, con el mismo `egui_wgpu::Renderer` que usa eframe.
//!
//! Sin GPU (la CI no tiene) los tests se saltan con un aviso, salvo con `ORION_REQUIRE_GPU=1`,
//! que los hace fallar: así no pasan en verde por no haber corrido.

use super::super::grid_frame::{CellStyle, CellView, GridFrame, RowView};
use super::super::{GlyphWidths, block_rects, push_cell, push_char};
use crate::config::FontSettings;
use crate::fonts::bold_family;
use eframe::egui::emath::GuiRounding;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, Color32, Shape};
use eframe::egui_wgpu::{self, wgpu};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// Un dispositivo de wgpu sin ventana.
pub(super) struct Gpu {
    pub(super) instance: wgpu::Instance,
    pub(super) adapter: wgpu::Adapter,
    pub(super) device: wgpu::Device,
    pub(super) queue: wgpu::Queue,
}

/// Espera un future de wgpu. En nativo ya vienen resueltos (o casi): alcanza con reintentar.
pub(super) fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// La GPU, o None (con un aviso) si no hay. Con `ORION_REQUIRE_GPU=1`, no tenerla es un error.
pub(super) fn gpu(test: &str) -> Option<Gpu> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }));
    let adapter = match adapter {
        Ok(adapter) => adapter,
        Err(error) => {
            if std::env::var("ORION_REQUIRE_GPU").as_deref() == Ok("1") {
                panic!("{test}: ORION_REQUIRE_GPU=1 y no hay GPU: {error}");
            }
            eprintln!(
                "{test}: se salta, no hay GPU ({error}). ORION_REQUIRE_GPU=1 lo hace fallar."
            );
            return None;
        }
    };
    // Las marcas de tiempo, si las hay, para medir la GPU en `gpu_frame_cost`.
    let features = adapter.features() & wgpu::Features::TIMESTAMP_QUERY;
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("orion_tests"),
        required_features: features,
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .expect("no se pudo abrir el dispositivo de wgpu");
    Some(Gpu {
        instance,
        adapter,
        device,
        queue,
    })
}

impl Gpu {
    /// Un `RenderState` como el que arma eframe, para `install`.
    pub(super) fn render_state(&self, format: wgpu::TextureFormat) -> egui_wgpu::RenderState {
        let renderer = egui_wgpu::Renderer::new(
            &self.device,
            format,
            egui_wgpu::RendererOptions {
                msaa_samples: 1,
                ..Default::default() // con dithering, como eframe
            },
        );
        egui_wgpu::RenderState {
            adapter: self.adapter.clone(),
            available_adapters: vec![self.adapter.clone()],
            instance: self.instance.clone(),
            device: self.device.clone(),
            queue: self.queue.clone(),
            target_format: format,
            renderer: Arc::new(egui::mutex::RwLock::new(renderer)),
        }
    }
}

/// Un contexto de egui con las fuentes de Orion y el buscador de fuentes del sistema, como la app.
pub(super) fn context() -> egui::Context {
    let ctx = egui::Context::default();
    let files = crate::fonts::find_font(crate::fonts::default_family());
    ctx.set_fonts(crate::fonts::font_definitions(files.as_ref()));
    ctx.add_font_provider(Arc::new(
        egui_system_font_provider::SystemFontProvider::new(),
    ));
    ctx
}

/// La entrada de un frame de `size_px` píxeles a escala `ppp`.
pub(super) fn input(size_px: [u32; 2], ppp: f32) -> egui::RawInput {
    let points = egui::vec2(size_px[0] as f32, size_px[1] as f32) / ppp;
    let mut raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, points)),
        ..Default::default()
    };
    raw.viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .native_pixels_per_point = Some(ppp);
    raw
}

/// Medida de celda, fuentes y alto del texto como los calcula `Session::draw`.
pub(super) struct Metrics {
    pub(super) cell: egui::Vec2,
    pub(super) text_dy: f32,
    pub(super) font: egui::FontId,
    pub(super) bold_font: egui::FontId,
}

pub(super) fn metrics(ctx: &egui::Context) -> Metrics {
    let settings = FontSettings::default();
    let font = egui::FontId::new(settings.size, egui::FontFamily::Monospace);
    let bold_font = egui::FontId::new(settings.size, bold_family());
    let (width, text_height) = ctx.fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
    let ppp = ctx.pixels_per_point();
    let to_pixels = |points: f32| (points * ppp).round() / ppp;
    let cell = egui::vec2(width, to_pixels(text_height * settings.line_height));
    let text_dy = to_pixels((cell.y - text_height) / 2.0);
    Metrics {
        cell,
        text_dy,
        font,
        bold_font,
    }
}

/// Una fila con su clave, como la arma quien lee el `Term`.
pub(super) fn row_view(cells: Vec<CellView>, top: f32, style_key: u64) -> RowView {
    let mut h = DefaultHasher::new();
    style_key.hash(&mut h);
    cells.hash(&mut h);
    RowView {
        top,
        key: h.finish(),
        cells: cells.into(),
    }
}

/// El `GridFrame` de unas filas, con la esquina en `origin` (puntos) y recortado a `clip`.
pub(super) fn grid_frame(
    ctx: &egui::Context,
    origin: egui::Pos2,
    rows: Vec<Vec<CellView>>,
    default_bg: Color32,
    clip: egui::Rect,
) -> GridFrame {
    let m = metrics(ctx);
    let ppp = ctx.pixels_per_point();
    let mut h = DefaultHasher::new();
    (m.cell.x.to_bits(), m.cell.y.to_bits(), m.text_dy.to_bits()).hash(&mut h);
    (ppp.to_bits(), m.font.size.to_bits(), default_bg).hash(&mut h);
    let style_key = h.finish();
    let rows = rows
        .into_iter()
        .enumerate()
        .map(|(i, cells)| row_view(cells, origin.y + i as f32 * m.cell.y, style_key))
        .collect();
    GridFrame {
        left: origin.x,
        cell: m.cell,
        text_dy: m.text_dy,
        pixels_per_point: ppp,
        font: m.font,
        bold_font: m.bold_font,
        default_bg,
        style_key,
        clip,
        rows,
    }
}

/// `render::build_row` sobre un `RowView`: las mismas formas, con las mismas funciones
/// (`push_cell`, `block_rects`, `push_char`). Si `build_row` cambia, esto tiene que cambiar con él
/// (o mejor, llamarlo directamente cuando lea un `RowView`).
pub(super) fn build_row(ctx: &egui::Context, frame: &GridFrame, cells: &[CellView]) -> Vec<Shape> {
    let ppp = ctx.pixels_per_point();
    let cell = frame.cell;
    let mut widths = GlyphWidths::new();
    let mut shapes = Vec::new();
    let mut text = LayoutJob::default();
    let mut loose = Vec::new();
    for (col, c) in cells.iter().enumerate() {
        let width = if c.style.contains(CellStyle::WIDE) {
            2
        } else {
            1
        };
        let min = egui::pos2(col as f32 * cell.x, 0.0);
        let slot = egui::Rect::from_min_size(min, egui::vec2(width as f32 * cell.x, cell.y));
        if c.bg != frame.default_bg {
            shapes.push(Shape::rect_filled(slot, 0.0, c.bg));
        }
        if c.style.contains(CellStyle::SPACER) {
            continue;
        }
        let line = |on: bool| {
            if on {
                egui::Stroke::new(1.0, c.fg)
            } else {
                egui::Stroke::NONE
            }
        };
        let format = TextFormat {
            font_id: if c.style.contains(CellStyle::BOLD) {
                frame.bold_font.clone()
            } else {
                frame.font.clone()
            },
            color: c.fg,
            italics: c.style.contains(CellStyle::ITALIC),
            underline: line(c.style.contains(CellStyle::UNDERLINE)),
            strikethrough: line(c.style.contains(CellStyle::STRIKE)),
            ..Default::default()
        };
        let blocks = block_rects(c.c, slot);
        if !blocks.is_empty() {
            for rect in blocks {
                shapes.push(Shape::rect_filled(rect.round_to_pixels(ppp), 0.0, c.fg));
            }
            for _ in 0..width {
                push_char(&mut text, ' ', format.clone());
            }
            continue;
        }
        let glyph = push_cell(ctx, &mut widths, &mut text, c.c, format, width, cell.x);
        loose.extend(glyph.map(|glyph| (col, glyph)));
    }
    let galley = ctx.fonts_mut(|f| f.layout_job(text));
    shapes.push(Shape::galley(
        egui::pos2(0.0, frame.text_dy),
        galley,
        Color32::WHITE,
    ));
    for (col, glyph) in loose {
        let galley = ctx.fonts_mut(|f| f.layout_no_wrap(glyph.c.into(), glyph.font, glyph.color));
        let dy = if glyph.scaled {
            ((cell.y - galley.size().y) / 2.0).round()
        } else {
            frame.text_dy
        };
        let pos = egui::pos2(col as f32 * cell.x + glyph.dx, dy);
        shapes.push(Shape::galley(pos, galley, glyph.color));
    }
    shapes
}

/// La grilla por el camino de egui: cada fila armada y movida a su lugar, como `Session::draw`.
pub(super) fn paint_egui(painter: &egui::Painter, frame: &GridFrame) {
    let painter = painter.with_clip_rect(frame.clip);
    for row in &frame.rows {
        let shapes = build_row(painter.ctx(), frame, &row.cells);
        let shift = egui::vec2(frame.left, row.top);
        painter.extend(shapes.into_iter().map(|mut shape| {
            shape.translate(shift);
            shape
        }));
    }
}

/// Una textura fuera de pantalla donde dibujar y de donde leer.
pub(super) struct Target {
    pub(super) texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
    pub(super) size: [u32; 2],
}

impl Target {
    pub(super) fn new(device: &wgpu::Device, size: [u32; 2], format: wgpu::TextureFormat) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("orion_tests_destino"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            texture,
            view,
            size,
        }
    }

    /// Los píxeles, RGBA de 8 bits, fila tras fila.
    pub(super) fn read(&self, gpu: &Gpu) -> Vec<u8> {
        let [w, h] = self.size;
        let stride = (w * 4).div_ceil(256) * 256;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("orion_tests_lectura"),
            size: (stride * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("la GPU no terminó");
        let data = slice
            .get_mapped_range()
            .expect("no se pudo leer la textura");
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let start = (y * stride) as usize;
            out.extend_from_slice(&data[start..start + (w * 4) as usize]);
        }
        out
    }
}

/// Dibuja un frame de egui (formas y callbacks) en `target`, sobre `clear`, con el renderer de
/// egui_wgpu como lo hace eframe: texturas, buffers (y `prepare` de los callbacks), y el pase.
pub(super) fn render(
    gpu: &Gpu,
    state: &egui_wgpu::RenderState,
    ctx: &egui::Context,
    mut output: egui::FullOutput,
    target: &Target,
    clear: Color32,
) {
    let ppp = output.pixels_per_point;
    let primitives = ctx.tessellate(output.shapes, ppp);
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: target.size,
        pixels_per_point: ppp,
    };
    let mut renderer = state.renderer.write();
    for (id, deltas) in &output.textures_delta.set {
        for delta in deltas {
            renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
        }
    }
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut commands =
        renderer.update_buffers(&gpu.device, &gpu.queue, &mut encoder, &primitives, &screen);
    {
        let [r, g, b, a] = clear.to_normalized_gamma_f32().map(f64::from);
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("orion_tests"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime();
        renderer.render(&mut pass, &primitives, &screen);
    }
    commands.push(encoder.finish());
    gpu.queue.submit(commands);
    for id in &output.textures_delta.free {
        renderer.free_texture(id);
    }
    // Ya se aplicaron (epaint revisa en debug que nadie las tire sin usarlas).
    output.textures_delta.clear();
}

/// Corre un frame de egui del que solo interesa lo que hace `ui`, no lo que dibuja.
pub(super) fn run_discarding(
    ctx: &egui::Context,
    raw: egui::RawInput,
    ui: impl FnMut(&mut egui::Ui),
) {
    ctx.run_ui(raw, ui).textures_delta.clear();
}
