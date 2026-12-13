//! La grilla de la terminal dibujada en la GPU, al estilo de Ghostty: una instancia por cosa que
//! se ve (fondo, bloque, glifo, línea) en un buffer persistente, un atlas de glifos propio y una o
//! dos llamadas de dibujo por panel. Solo se arman y suben las filas que cambiaron.
//!
//! Por qué: el camino de egui (`render::build_row`) arma formas que egui convierte en triángulos
//! en la CPU en cada frame, cambie o no la pantalla. Medido en un M5 a 1440p (`frame_cost`), una
//! TUI que repinta todo cuesta 7,2 ms de CPU por frame y sube 7,8 MB de vértices; con la pantalla
//! quieta, 3,3 ms y los mismos 7,8 MB. Acá la CPU solo arma las instancias de las filas nuevas y
//! la GPU hace el resto: en la misma máquina y pantalla (`gpu_frame_cost`), la TUI cuesta 0,6 ms
//! de CPU y sube 1,6 MB; la salida continua, 0,05 ms y 43 KB; la pantalla quieta, nada.
//!
//! Tiene que verse **igual** que egui: lee el mismo `GridFrame`, rasteriza con epaint mismo
//! (`glyphs`), repite su geometría y sus redondeos (`row`) y su mezcla y su color (`grid.wgsl`).
//! El test `compare` lo comprueba píxel a píxel contra `egui_wgpu`.
//!
//! Cómo se conecta (todavía no está conectado):
//!
//! 1. Al arrancar, con el `eframe::CreationContext`: si `cc.wgpu_render_state` es `Some` (con
//!    OpenGL es `None` y queda egui), `gpu::install(render_state, Options { dithering, system_fonts })`
//!    con los mismos valores que `NativeOptions` (`dithering` y `system_font_fallback`, los dos
//!    `true` por defecto). Guarda los recursos en `renderer.callback_resources`.
//! 2. En `Session::draw`, donde hoy se pintan las formas de cada fila: si `gpu::healthy()`,
//!    `gpu::paint(&painter, id_del_panel, &grid_frame)` con el painter ya recortado a la grilla;
//!    si no, el camino de egui. El cursor, el subrayado de links y los bloques siguen con egui,
//!    antes y después, igual que ahora.
//! 3. Si algo de wgpu falla (validación, memoria, dispositivo perdido), `healthy()` pasa a false
//!    para siempre y el panel vuelve a egui en el frame siguiente.
//!
//! Un `paint` por panel y por frame: el estado de cada panel (su buffer) se identifica con el
//! `egui::Id` que se pasa, y el de los paneles que dejan de dibujarse se libera solo.

mod atlas;
mod glyphs;
mod pane;
mod pipeline;
mod row;

#[cfg(test)]
mod compare;
#[cfg(test)]
mod cost;
#[cfg(test)]
mod headless;

use super::grid_frame::GridFrame;
use eframe::egui;
use eframe::egui::epaint::text::TextOptions;
use eframe::egui_wgpu::{self, wgpu};
use glyphs::{FontSource, Glyphs};
use pane::{Pane, PaneError};
use pipeline::Pipeline;
use std::sync::atomic::{AtomicBool, Ordering};

/// Lo que el renderer tiene que saber de cómo está configurado `egui_wgpu`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Options {
    /// `NativeOptions::dithering`: egui_wgpu agrega ruido al color; para coincidir hay que
    /// agregar el mismo.
    pub(crate) dithering: bool,
    /// `NativeOptions::system_font_fallback`: si egui busca en el sistema las fuentes que le
    /// faltan, el renderer también.
    pub(crate) system_fonts: bool,
}

/// ¿Se puede dibujar la grilla en la GPU? False hasta `install` y para siempre después de una
/// falla.
static HEALTHY: AtomicBool = AtomicBool::new(false);

pub(crate) fn healthy() -> bool {
    HEALTHY.load(Ordering::Relaxed)
}

/// Algo de wgpu falló: se avisa una vez y se vuelve a egui.
fn fail(why: impl std::fmt::Display) {
    if HEALTHY.swap(false, Ordering::Relaxed) {
        eprintln!("orion: la grilla en la GPU falló ({why}); se vuelve a dibujar con egui");
    }
}

/// Crea los recursos compartidos (pipeline, atlas, sampler) en los `callback_resources` de
/// egui_wgpu. Un error deja `healthy()` en false.
pub(crate) fn install(
    render_state: &egui_wgpu::RenderState,
    options: Options,
) -> Result<(), String> {
    let device = &render_state.device;
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let renderer = Renderer::new(device, render_state.target_format, options);
    if let Some(Some(error)) = poll_now(scope.pop()) {
        HEALTHY.store(false, Ordering::Relaxed);
        return Err(error.to_string());
    }
    device.set_device_lost_callback(|reason, message| fail(format!("{reason:?}: {message}")));
    render_state
        .renderer
        .write()
        .callback_resources
        .insert(renderer);
    HEALTHY.store(true, Ordering::Relaxed);
    Ok(())
}

/// Dibuja la grilla de un panel. `pane` identifica su estado en la GPU entre frames.
pub(crate) fn paint(painter: &egui::Painter, pane: egui::Id, frame: &GridFrame) {
    let ctx = painter.ctx();
    let callback = GridCallback {
        pane,
        frame: frame.clone(),
        fonts: font_source(ctx),
        text_options: ctx.global_style().visuals.text_options,
        pass: ctx.cumulative_pass_nr(),
    };
    painter.add(egui_wgpu::Callback::new_paint_callback(
        frame.clip, callback,
    ));
}

/// Las fuentes del contexto. Clonar las `FontDefinitions` en cada frame sería barato pero
/// innecesario: se guardan en la memoria de egui y se reusan mientras su huella no cambie.
fn font_source(ctx: &egui::Context) -> FontSource {
    let id = egui::Id::unique("orion_grilla_gpu_fuentes");
    let cached: Option<FontSource> = ctx.data(|d| d.get_temp(id));
    let source = ctx.fonts(|fonts| {
        let fingerprint = glyphs::fingerprint(fonts.definitions());
        match cached {
            Some(source) if source.fingerprint == fingerprint => source,
            _ => FontSource {
                definitions: std::sync::Arc::new(fonts.definitions().clone()),
                fingerprint,
            },
        }
    });
    ctx.data_mut(|d| d.insert_temp(id, source.clone()));
    source
}

/// Un mapa con un hash rápido (FxHash): las claves son números y caracteres, y SipHash se nota
/// cuando son decenas de miles de búsquedas por frame.
type FastMap<K, V> = std::collections::HashMap<K, V, std::hash::BuildHasherDefault<FxHasher>>;

#[derive(Default)]
struct FxHasher(u64);

impl std::hash::Hasher for FxHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }

    fn write_u8(&mut self, n: u8) {
        self.write_u64(n as u64);
    }

    fn write_u16(&mut self, n: u16) {
        self.write_u64(n as u64);
    }

    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64);
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

/// Lo que egui_wgpu guarda en `callback_resources`: todo el estado de la GPU de la grilla.
pub(super) struct Renderer {
    pipeline: Pipeline,
    glyphs: Glyphs,
    panes: FastMap<egui::Id, Pane>,
    /// Bytes subidos a la GPU desde la última vez que se leyó (`take_uploaded`).
    uploaded: usize,
}

impl Renderer {
    fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat, options: Options) -> Self {
        let max_side = device.limits().max_texture_dimension_2d.min(8192);
        Self {
            pipeline: Pipeline::new(device, target_format, options.dithering),
            glyphs: Glyphs::new(max_side, options.system_fonts),
            panes: FastMap::default(),
            uploaded: 0,
        }
    }

    /// Arma y sube lo que cambió en un panel. Si el atlas se llena, lo vacía y vuelve a armar.
    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen_px: [u32; 2],
        job: &GridCallback,
    ) -> Result<(), String> {
        let GridCallback {
            pane: pane_id,
            frame,
            fonts,
            text_options,
            pass,
        } = job;
        let (pane_id, pass) = (*pane_id, *pass);
        self.glyphs
            .sync(fonts, *text_options, frame.pixels_per_point);
        self.uploaded += self.pipeline.set_screen(queue, screen_px);
        let layout = &self.pipeline.pane_layout;
        let pane = self
            .panes
            .entry(pane_id)
            .or_insert_with(|| Pane::new(device, layout));
        pane.last_pass = pass;
        pane.last_frame = Some(frame.clone());
        let bytes = match pane.prepare(device, queue, &mut self.glyphs, frame) {
            Err(PaneError::AtlasFull) => {
                // Los glifos de esta pantalla no entraban junto con los viejos: se tiran todos
                // y se arma de nuevo. Si ni así entran, no hay atlas que alcance.
                self.glyphs.forget();
                pane.prepare(device, queue, &mut self.glyphs, frame)
                    .map_err(|e| format!("{e:?}"))?
            }
            other => other.map_err(|e| format!("{e:?}"))?,
        };
        self.uploaded += bytes;
        self.upload_atlases(device, queue);
        Ok(())
    }

    fn upload_atlases(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let (mask, new_mask) = self.glyphs.mask.upload(device, queue);
        let (color, new_color) = self.glyphs.color.upload(device, queue);
        self.uploaded += mask + color;
        if (new_mask || new_color || !self.pipeline.has_atlases())
            && let (Some(mask), Some(color)) = (self.glyphs.mask.view(), self.glyphs.color.view())
        {
            self.pipeline.bind_atlases(device, mask, color);
        }
    }

    /// Después de preparar todos los paneles del frame: si el atlas se vació a mitad de camino,
    /// los paneles preparados antes apuntan a glifos que ya no están y se vuelven a preparar. Y
    /// los que no se dibujaron en este pase se liberan.
    fn finish(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pass: u64,
    ) -> Result<(), String> {
        self.panes.retain(|_, pane| pane.last_pass >= pass);
        let generation = self.glyphs.generation;
        for pane in self.panes.values_mut() {
            if pane.generation() == generation {
                continue;
            }
            if let Some(frame) = pane.last_frame.clone() {
                self.uploaded += pane
                    .prepare(device, queue, &mut self.glyphs, &frame)
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
        self.upload_atlases(device, queue);
        Ok(())
    }

    /// Dibuja un panel ya preparado.
    fn paint(
        &self,
        pane_id: egui::Id,
        info: &egui::PaintCallbackInfo,
        clip: egui::Rect,
        pass: &mut wgpu::RenderPass<'static>,
    ) {
        let Some(pane) = self.panes.get(&pane_id) else {
            return;
        };
        let Some(buffer) = pane.buffer() else {
            return;
        };
        if pane.draws.is_empty() {
            return;
        }
        let [w, h] = info.screen_size_px;
        // Todo en píxeles del destino: el viewport es la pantalla entera (egui lo había puesto en
        // el rectángulo del callback) y el recorte, el de la grilla.
        pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
        let scissor = info.clip_rect_in_pixels();
        let grid =
            egui::epaint::ViewportInPixels::from_points(&clip, info.pixels_per_point, [w, h]);
        let x0 = scissor.left_px.max(grid.left_px);
        let y0 = scissor.top_px.max(grid.top_px);
        let x1 = (scissor.left_px + scissor.width_px).min(grid.left_px + grid.width_px);
        let y1 = (scissor.top_px + scissor.height_px).min(grid.top_px + grid.height_px);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        pass.set_scissor_rect(x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32);
        if !self.pipeline.bind(pass) {
            return;
        }
        pass.set_bind_group(1, &pane.bind_group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        for range in &pane.draws {
            pass.draw(0..4, range.clone());
        }
    }

    /// Los bytes subidos desde la última llamada (los lee la medición, `cost`).
    #[cfg(test)]
    fn take_uploaded(&mut self) -> usize {
        std::mem::take(&mut self.uploaded)
    }
}

/// Un frame de la grilla de un panel, de camino a la GPU.
struct GridCallback {
    pane: egui::Id,
    frame: GridFrame,
    fonts: FontSource,
    text_options: TextOptions,
    /// `Context::cumulative_pass_nr`: qué paneles se dibujaron en este frame.
    pass: u64,
}

/// Corre `f` capturando los errores de validación y de memoria de wgpu. Sin esto, wgpu entrega
/// el error a su manejador por defecto, que hace pánico.
fn guarded(device: &wgpu::Device, f: impl FnOnce() -> Result<(), String>) {
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let result = f();
    let memory = poll_now(memory.pop()).flatten();
    let validation = poll_now(validation.pop()).flatten();
    if let Err(error) = result {
        fail(error);
    } else if let Some(error) = memory.or(validation) {
        fail(error);
    }
}

impl egui_wgpu::CallbackTrait for GridCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if !healthy() {
            return Vec::new();
        }
        let Some(renderer) = resources.get_mut::<Renderer>() else {
            return Vec::new();
        };
        guarded(device, || {
            renderer.prepare(device, queue, screen.size_in_pixels, self)
        });
        Vec::new()
    }

    fn finish_prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if healthy()
            && let Some(renderer) = resources.get_mut::<Renderer>()
        {
            guarded(device, || renderer.finish(device, queue, self.pass));
        }
        Vec::new()
    }

    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if !healthy() {
            return;
        }
        if let Some(renderer) = resources.get::<Renderer>() {
            renderer.paint(self.pane, &info, self.frame.clip, pass);
        }
    }
}

/// Lo que ya está listo de un future, sin esperar: wgpu nativo resuelve los scopes de error al
/// instante (su validación es sincrónica), así que no hace falta un ejecutor.
fn poll_now<F: std::future::Future>(future: F) -> Option<F::Output> {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    match future.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(value) => Some(value),
        std::task::Poll::Pending => None,
    }
}
