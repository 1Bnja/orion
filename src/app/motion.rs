//! El movimiento de la interfaz: una sola base para todo lo que se anima (la barra lateral, las
//! carpetas, los menús, el cambio de pestaña), así todo dura y frena igual.
//!
//! Tres reglas:
//! - **Nunca salta.** Un valor que cambia de destino a mitad de camino sigue desde donde se ve
//!   (`tween`). Las animaciones de egui con curva no lo hacen: su curva depende del sentido, y un
//!   segundo clic a mitad de la apertura daba un salto.
//! - **Nunca hace esperar.** Lo que se anima ya responde: un clic vale desde el primer frame, y el
//!   teclado va a la terminal aunque su panel esté entrando.
//! - **Se puede apagar.** Si el sistema pide menos movimiento, `animation_time` queda en 0 y todo
//!   llega a su lugar en el mismo frame, también lo que anima egui.
//!
//! Quieto no cuesta nada: solo se piden frames mientras algo se mueve.

use super::chrome::{Icon, paint_icon, paint_icon_turned};
use eframe::egui::emath::TSTransform;
use eframe::egui::layers::ShapeIdx;
use eframe::egui::{self, Color32, Id, LayerId, Pos2, Rect, Ui, pos2};
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

/// Lo que tarda en desplegarse una carpeta o una sección.
pub(super) const REVEAL: f32 = 0.20;
/// Lo que tarda el resaltado en ir de una fila a otra.
const GLIDE: f32 = 0.18;
/// Lo que tarda en aparecer el contenido de una pestaña o de una sección.
const ENTER: f32 = 0.16;
/// Un botón se enciende casi al instante y se apaga más lento: al pasar rápido no parpadea.
const HOVER_IN: f32 = 0.06;
const HOVER_OUT: f32 = 0.14;
/// Lo que tarda un menú en llegar a su tamaño, y desde qué escala parte.
const MENU: f32 = 0.14;
const MENU_SCALE: f32 = 0.965;
/// La duración general de egui (el deslizamiento de la barra lateral, el fundido de los menús).
const EGUI: f32 = 0.2;

/// Prepara el movimiento: la entrada de los menús y lo que pide el sistema.
pub(super) fn install(ctx: &egui::Context) {
    ctx.add_plugin(MenuEntrance::default());
    ctx.all_styles_mut(|style| {
        style.spacing.menu_margin = egui::Margin::same(super::popmenu::MARGIN);
    });
    follow_system(ctx);
}

/// Aplica «Reducir movimiento» del sistema. Se vuelve a mirar cada vez que Orion gana el foco:
/// es cuando pudo cambiar.
pub(super) fn follow_system(ctx: &egui::Context) {
    let seconds = if system_reduces_motion() { 0.0 } else { EGUI };
    if ctx.global_style().animation_time != seconds {
        ctx.all_styles_mut(|style| style.animation_time = seconds);
    }
}

#[cfg(target_os = "macos")]
fn system_reduces_motion() -> bool {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    // SAFETY: `sharedWorkspace` devuelve el objeto compartido de AppKit, que nunca se libera, y
    // `accessibilityDisplayShouldReduceMotion` es una propiedad BOOL sin argumentos (macOS 10.12+).
    unsafe {
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        !workspace.is_null() && msg_send![workspace, accessibilityDisplayShouldReduceMotion]
    }
}

#[cfg(windows)]
fn system_reduces_motion() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            action: u32,
            param: u32,
            value: *mut std::ffi::c_void,
            flags: u32,
        ) -> i32;
    }
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    let mut animate: i32 = 1;
    // SAFETY: esa consulta escribe un BOOL (4 bytes) en `value`, que apunta a uno nuestro.
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animate).cast(), 0)
    };
    ok != 0 && animate == 0
}

/// ponytail: en Linux cada escritorio lo guarda en otro lado (GNOME, por el portal); por ahora
/// siempre se anima.
#[cfg(not(any(target_os = "macos", windows)))]
fn system_reduces_motion() -> bool {
    false
}

/// Si la interfaz se anima (ver `follow_system`).
fn enabled(ctx: &egui::Context) -> bool {
    ctx.global_style().animation_time > 0.0
}

/// Sale rápido y frena de a poco: lo que se mueve ya casi llegó cuando lo miras.
pub(super) fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Cuánto avanzó (0 a 1, sin curva) algo que empezó en `start` y dura `seconds`. Mientras no
/// termine, pide el próximo frame.
fn progress(ctx: &egui::Context, start: f64, seconds: f32) -> f32 {
    if !enabled(ctx) {
        return 1.0;
    }
    // Lo que se dibuja ahora se ve en el próximo refresco: sin sumarlo, el primer frame no se movía.
    let age = ctx.input(|i| (i.time - start) as f32 + i.predicted_dt);
    let t = (age / seconds).clamp(0.0, 1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    t
}

#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    start: f64,
}

/// Un valor que va hasta `to` frenando. La primera vez ya está ahí; si `to` cambia a mitad de
/// camino, sigue desde donde se ve.
pub(super) fn tween(ctx: &egui::Context, id: Id, to: f32, seconds: f32) -> f32 {
    let key = id.with("tween");
    let Some(mut tween) = ctx.data(|d| d.get_temp::<Tween>(key)) else {
        let start = f64::NEG_INFINITY;
        ctx.data_mut(|d| {
            d.insert_temp(
                key,
                Tween {
                    from: to,
                    to,
                    start,
                },
            )
        });
        return to;
    };
    // Lo quieto no pasa por `progress`: hay uno por fila y casi ninguno se mueve.
    if tween.to == to && tween.from == to {
        return to;
    }
    let at = |tween: Tween| {
        let t = progress(ctx, tween.start, seconds);
        if t >= 1.0 {
            tween.to
        } else {
            egui::lerp(tween.from..=tween.to, ease_out(t))
        }
    };
    let mut value = at(tween);
    if tween.to != to {
        let start = ctx.input(|i| i.time);
        tween = Tween {
            from: value,
            to,
            start,
        };
        value = at(tween);
    }
    if value == to {
        tween.from = to;
    }
    ctx.data_mut(|d| d.insert_temp(key, tween));
    value
}

/// Cuán encendido está algo bajo el mouse, de 0 a 1.
pub(super) fn hover(ctx: &egui::Context, id: Id, hovered: bool) -> f32 {
    let seconds = if hovered { HOVER_IN } else { HOVER_OUT };
    tween(ctx, id.with("hover"), f32::from(hovered), seconds)
}

/// Cuán desplegado está algo, de 0 (cerrado) a 1 (abierto).
pub(super) fn openness(ctx: &egui::Context, id: Id, open: bool) -> f32 {
    tween(ctx, id.with("abierto"), f32::from(open), REVEAL)
}

#[derive(Clone, Copy)]
struct Seen {
    since: f64,
    frame: u64,
}

/// La entrada de algo que recién aparece, de 0 a 1: empieza de nuevo cada vez que se deja de
/// dibujar y vuelve.
pub(super) fn entrance(ctx: &egui::Context, id: Id) -> f32 {
    let key = id.with("entrada");
    let (now, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
    let seen = ctx.data(|d| d.get_temp::<Seen>(key));
    let since = match seen {
        Some(seen) if seen.frame + 1 >= frame => seen.since,
        _ => now,
    };
    ctx.data_mut(|d| d.insert_temp(key, Seen { since, frame }));
    ease_out(progress(ctx, since, ENTER))
}

/// Lo de adentro de una carpeta o sección, desplegado en `open` (de `openness`): se descubre de
/// arriba hacia abajo y lo que sigue baja con él. Cerrado del todo no se dibuja.
///
/// Va justo debajo de su encabezado: el espacio entre los dos también se abre de a poco.
pub(super) fn reveal<R>(
    ui: &mut Ui,
    id: Id,
    open: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    if open <= 0.0 {
        // Los mismos que gasta abierto: así lo que sigue no cambia de id (ni pierde su hover).
        ui.skip_ahead_auto_ids(2);
        return None;
    }
    let room = ui.available_rect_before_wrap();
    let gap = ui.spacing().item_spacing.y;
    let top = room.min.y - gap;
    let key = id.with("alto");
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(room));
    if open < 1.0 {
        // Se recorta con el alto del frame anterior: el de este se sabe recién después de
        // dibujar. La primera vez no hay, y ese frame va vacío.
        let height = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(0.0);
        let clip = ui.clip_rect();
        let bottom = top + (height + gap) * open;
        child.set_clip_rect(clip.with_max_y(clip.max.y.min(bottom)));
        child.multiply_opacity(open);
    }
    let result = content(&mut child);
    let used = child.min_rect();
    ui.data_mut(|d| d.insert_temp(key, used.height()));
    let bottom = top + (used.height() + gap) * open;
    ui.advance_cursor_after_rect(Rect::from_min_max(
        pos2(room.min.x, top),
        pos2(used.max.x, bottom),
    ));
    Some(result)
}

/// La flecha de una carpeta: apunta a la derecha cerrada y gira hacia abajo al abrirse.
pub(super) fn chevron(ui: &Ui, center: Pos2, color: Color32, size: f32, open: f32) {
    let painter = ui.painter();
    if open <= 0.0 {
        paint_icon(painter, Icon::ChevronRight, center, color, size);
    } else {
        let angle = -FRAC_PI_2 * (1.0 - open);
        paint_icon_turned(painter, Icon::Chevron, center, color, size, angle);
    }
}

#[derive(Clone, Copy)]
struct Glide {
    owner: u64,
    /// Dónde se dibujó, medido desde el origen de la lista (así el scroll no lo mueve).
    drawn: Rect,
    /// Lo que le faltaba a cada esquina al cambiar de fila.
    lag: [egui::Vec2; 2],
    start: f64,
    frame: u64,
}

/// El fondo de la fila elegida de una lista, que se desliza hasta la nueva al cambiar. Se pide el
/// lugar antes de dibujar las filas (`new`), para que quede debajo, y se pinta después (`paint`),
/// cuando ya se sabe dónde quedó.
pub(super) struct Highlight {
    id: Id,
    painter: egui::Painter,
    slot: ShapeIdx,
    origin: egui::Vec2,
}

impl Highlight {
    pub(super) fn new(ui: &Ui, id: Id) -> Self {
        let painter = ui.painter().clone();
        let slot = painter.add(egui::Shape::Noop);
        Self {
            id: id.with("resaltado"),
            painter,
            slot,
            origin: ui.max_rect().min.to_vec2(),
        }
    }

    /// `target` = de quién es la fila elegida y dónde está (None: ninguna de esta lista).
    /// Si la fila se mueve sin cambiar de dueño, el fondo va pegado a ella.
    pub(super) fn paint(
        self,
        target: Option<(u64, Rect)>,
        shape: impl FnOnce(Rect) -> egui::Shape,
    ) {
        let Some((owner, rect)) = target else {
            return;
        };
        let ctx = self.painter.ctx();
        let rect = rect.translate(-self.origin);
        let (now, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
        let last = ctx
            .data(|d| d.get_temp::<Glide>(self.id))
            .filter(|last| last.frame + 1 >= frame);
        let mut glide = match last {
            Some(last) if last.owner == owner => last,
            Some(last) => Glide {
                owner,
                lag: [last.drawn.min - rect.min, last.drawn.max - rect.max],
                start: now,
                ..last
            },
            None => Glide {
                owner,
                drawn: rect,
                lag: [egui::Vec2::ZERO; 2],
                start: f64::NEG_INFINITY,
                frame,
            },
        };
        let left = 1.0 - ease_out(progress(ctx, glide.start, GLIDE));
        let [min, max] = glide.lag;
        glide.drawn = Rect::from_min_max(rect.min + min * left, rect.max + max * left);
        glide.frame = frame;
        ctx.data_mut(|d| d.insert_temp(self.id, glide));
        self.painter
            .set(self.slot, shape(glide.drawn.translate(self.origin)));
    }
}

/// Una ventana flotante que ya anima su propia entrada: los menús no la tocan.
pub(super) fn own_entrance(ctx: &egui::Context, layer: LayerId) {
    ctx.data_mut(|d| d.insert_temp(layer.id.with("entrada-propia"), true));
}

/// Un menú que está entrando: desde cuándo y dónde estaba el mouse al abrirse.
struct Entering {
    start: f64,
    pointer: Option<Pos2>,
}

/// Todos los menús, submenús y desplegables crecen un poco desde donde hiciste clic, además del
/// fundido de egui. Va como plugin, sobre lo ya dibujado: así vale para todos sin tocar cada uno,
/// y los clics caen en su lugar definitivo desde el primer frame.
#[derive(Default)]
struct MenuEntrance {
    menus: HashMap<(egui::ViewportId, LayerId), Entering>,
}

impl egui::Plugin for MenuEntrance {
    fn debug_name(&self) -> &'static str {
        "orion-menus"
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let viewport = ctx.viewport_id();
        let visible: Vec<LayerId> = ctx.memory(|m| {
            (m.areas().visible_layer_ids().into_iter())
                .filter(|layer| layer.order == egui::Order::Foreground)
                .collect()
        });
        self.menus
            .retain(|(v, layer), _| *v != viewport || visible.contains(layer));
        for layer in visible {
            let own = layer.id.with("entrada-propia");
            if ctx.data(|d| d.get_temp::<bool>(own)).is_some() {
                continue;
            }
            let menu = self
                .menus
                .entry((viewport, layer))
                .or_insert_with(|| Entering {
                    start: ctx.input(|i| i.time),
                    pointer: ctx.pointer_latest_pos(),
                });
            let t = progress(&ctx, menu.start, MENU);
            let Some(rect) = ctx.memory(|m| m.area_rect(layer.id)).filter(|_| t < 1.0) else {
                continue;
            };
            let pivot = menu.pointer.map_or(rect.center_top(), |at| rect.clamp(at));
            let scale = egui::lerp(MENU_SCALE..=1.0, ease_out(t));
            let shift = pivot.to_vec2() * (1.0 - scale);
            ctx.transform_layer_shapes_after_rounding(layer, TSTransform::new(shift, scale));
        }
    }
}

/// El velo de un panel que recién aparece: su propio fondo encima, que se va. Es un velo y no
/// opacidad porque la grilla puede dibujarse en la GPU, fuera de la opacidad de egui.
pub(super) fn veil(ui: &Ui, id: Id, rect: Rect, radius: f32, color: Color32) {
    let left = 1.0 - entrance(ui.ctx(), id);
    if left > 0.0 {
        ui.painter()
            .rect_filled(rect, radius, color.gamma_multiply(0.7 * left));
    }
}

/// Entra con un fundido y subiendo apenas a su lugar: para el contenido de una sección.
pub(super) fn enter(ui: &mut Ui, id: Id) {
    let shown = entrance(ui.ctx(), id);
    ui.multiply_opacity(shown);
    // Cero cuando ya entró: `add_space` no gasta ids, así que nada cambia al terminar.
    ui.add_space(6.0 * (1.0 - shown));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    /// Corre un frame en el segundo `time`, sin ventana.
    fn frame(ctx: &egui::Context, time: f64, mut run: impl FnMut(&mut Ui)) {
        let input = egui::RawInput {
            time: Some(time),
            predicted_dt: 0.0,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(300.0, 400.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| run(ui));
        output.textures_delta.clear(); // no hay ventana que las suba
    }

    #[test]
    fn a_tween_turns_back_from_where_it_is() {
        let ctx = egui::Context::default();
        let id = Id::unique("prueba");
        let at = |time, to| {
            let mut value = 0.0;
            frame(&ctx, time, |ui| value = tween(ui.ctx(), id, to, 0.2));
            value
        };
        assert_eq!(at(0.0, 0.0), 0.0);
        at(1.0, 1.0);
        let half = at(1.1, 1.0);
        assert!(half > 0.5 && half < 1.0, "{half}");
        // Se arrepiente a mitad de camino: el frame del cambio no salta.
        assert!((at(1.1, 0.0) - half).abs() < 0.001);
        let back = at(1.12, 0.0);
        assert!(back < half && back > 0.0, "{back}");
        assert_eq!(at(2.0, 0.0), 0.0);
    }

    #[test]
    fn with_less_motion_everything_arrives_at_once() {
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let id = Id::unique("prueba");
        frame(&ctx, 0.0, |ui| {
            tween(ui.ctx(), id, 0.0, 0.2);
        });
        frame(&ctx, 1.0, |ui| {
            assert_eq!(tween(ui.ctx(), id, 1.0, 0.2), 1.0);
            assert_eq!(entrance(ui.ctx(), id), 1.0);
        });
    }

    #[test]
    fn an_entrance_starts_again_after_a_break() {
        let ctx = egui::Context::default();
        let id = Id::unique("prueba");
        let shown = |time| {
            let mut value = 0.0;
            frame(&ctx, time, |ui| value = entrance(ui.ctx(), id));
            value
        };
        assert_eq!(shown(0.0), 0.0);
        assert_eq!(shown(1.0), 1.0);
        frame(&ctx, 2.0, |_| {});
        assert_eq!(shown(3.0), 0.0);
    }

    #[test]
    fn a_section_opens_without_jumps_and_ends_where_it_would_be() {
        let ctx = egui::Context::default();
        let id = Id::unique("prueba");
        // Dónde queda lo que va debajo de la sección, desplegada en `open`.
        let below = |time, open| {
            let mut y = 0.0;
            frame(&ctx, time, |ui| {
                ui.allocate_space(vec2(100.0, 20.0));
                reveal(ui, id, open, |ui| ui.allocate_space(vec2(100.0, 60.0)));
                y = ui.allocate_space(vec2(100.0, 20.0)).1.min.y;
            });
            y
        };
        let mut plain = [0.0; 2];
        frame(&ctx, 0.0, |ui| {
            ui.allocate_space(vec2(100.0, 20.0));
            plain[0] = ui.cursor().min.y;
            ui.allocate_space(vec2(100.0, 60.0));
            plain[1] = ui.cursor().min.y;
        });
        assert_eq!(below(1.0, 0.0), plain[0]);
        assert!((below(2.0, 0.001) - plain[0]).abs() < 0.2);
        let half = below(3.0, 0.5);
        assert!((half - (plain[0] + plain[1]) / 2.0).abs() < 0.1, "{half}");
        assert_eq!(below(4.0, 1.0), plain[1]);
    }

    #[test]
    fn the_highlight_slides_to_another_row_but_sticks_to_its_own() {
        let ctx = egui::Context::default();
        let id = Id::unique("prueba");
        let drawn = |time, owner, y| {
            let mut rect = Rect::NOTHING;
            frame(&ctx, time, |ui| {
                let row = Rect::from_min_size(pos2(0.0, y), vec2(100.0, 30.0));
                Highlight::new(ui, id).paint(Some((owner, row)), |at| {
                    rect = at;
                    egui::Shape::Noop
                });
            });
            rect.min.y
        };
        assert_eq!(drawn(0.0, 1, 0.0), 0.0);
        // Otra fila: parte de donde estaba.
        assert!(drawn(1.0, 2, 90.0).abs() < 0.01);
        let middle = drawn(1.05, 2, 90.0);
        assert!(middle > 0.0 && middle < 90.0, "{middle}");
        assert_eq!(drawn(2.0, 2, 90.0), 90.0);
        // La misma fila, más abajo porque se abrió algo arriba: va pegado.
        assert_eq!(drawn(3.0, 2, 150.0), 150.0);
    }
}
