//! La base común de las ventanas flotantes (paleta, nuevo proyecto, ver cambios y los diálogos
//! del Grafo): el fondo atenuado, el panel con su sombra y su entrada animada, el
//! encabezado y el cuerpo con scroll que comparten todas, y las piezas con sus estados (botones,
//! chips, teclas, campos). Lo que se repite entre ventanas vive acá, así se ven iguales y ninguna
//! se corta al achicar la ventana de Orion.

use super::chrome::{Icon, draw_icon_size, label, medium};
use super::motion::{ease_out, own_entrance};
use crate::colors::theme;
use eframe::egui::emath::TSTransform;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};

const OPEN_SECONDS: f32 = 0.11;
const CLOSE_SECONDS: f32 = 0.07;
/// Lo que tarda un botón en encenderse bajo el mouse.
const HOVER_SECONDS: f32 = 0.06;
pub(super) const PANEL_RADIUS: u8 = 14;
/// El margen de los lados de todas las ventanas: el encabezado, el cuerpo y el pie lo comparten,
/// así los textos de las tres partes empiezan en la misma columna.
pub(super) const PAD: i8 = 20;

/// Dónde empiezan las ventanas con encabezado, cuerpo y pie (nuevo proyecto, ver cambios), como
/// fracción del alto: todas a la misma altura. La paleta va más abajo: es una búsqueda, no una hoja.
pub(super) const SHEET_TOP: f32 = 0.06;

/// Lo que separa el panel del borde de arriba de la ventana, y también del de abajo.
fn edge_margin(screen: Rect, top: f32) -> f32 {
    (screen.height() * top).max(24.0)
}

/// `a` llevado hacia `b` en una fracción `t`.
pub(super) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}

/// El fondo del panel: un escalón sobre el de la terminal, siempre opaco.
pub(super) fn panel_fill() -> Color32 {
    let t = theme();
    if t.is_light() {
        t.bg
    } else {
        mix(t.bg, t.fg, 0.035)
    }
}

/// Un gris sobre el panel: `strength` = cuánto se acerca al color del texto.
pub(super) fn tint(strength: f32) -> Color32 {
    mix(panel_fill(), theme().fg, strength)
}

pub(super) fn border() -> Color32 {
    tint(0.11)
}

/// Texto de apoyo (descripciones): legible, pero claramente por debajo del principal.
pub(super) fn dim_text() -> Color32 {
    mix(
        theme().fg,
        panel_fill(),
        if theme().is_light() { 0.22 } else { 0.32 },
    )
}

/// Texto casi decorativo: títulos de grupo, pistas.
pub(super) fn faint_text() -> Color32 {
    mix(
        theme().fg,
        panel_fill(),
        if theme().is_light() { 0.34 } else { 0.46 },
    )
}

/// El avance de la entrada (0 = cerrado, 1 = abierto).
fn progress(ctx: &egui::Context, id: egui::Id, open: bool) -> f32 {
    let seconds = if ctx.global_style().animation_time == 0.0 {
        0.0 // el sistema pide menos movimiento (ver `motion`)
    } else if open {
        OPEN_SECONDS
    } else {
        CLOSE_SECONDS
    };
    ctx.animate_bool_with_time(id.with("visible"), open, seconds)
}

/// Si hay que dibujar el panel: abierto, o todavía saliendo. Hay que preguntarlo en cada frame:
/// así la primera entrada también se anima.
pub(super) fn visible(ctx: &egui::Context, id: &str, open: bool) -> bool {
    progress(ctx, egui::Id::unique(id), open) > 0.0 || open
}

pub(super) struct Shown {
    /// Se hizo clic en el fondo atenuado.
    pub(super) clicked_outside: bool,
}

/// Dibuja un panel flotante centrado. Hay que llamarla en cada frame, también cerrada: así la
/// entrada y la salida se animan. `top` es la distancia al borde de arriba, como fracción del alto.
pub(super) fn show<R>(
    ctx: &egui::Context,
    id: &str,
    open: bool,
    width: f32,
    top: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<Shown> {
    let id = egui::Id::unique(id);
    let t = progress(ctx, id, open);
    if !open && t <= 0.0 {
        return None;
    }
    let eased = ease_out(t);
    let screen = ctx.content_rect();
    let width = width.min(screen.width() - 32.0);

    let scrim = egui::Area::new(id.with("scrim"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .fade_in(false)
        .interactable(open)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            let strength = if theme().is_light() { 60.0 } else { 130.0 };
            let alpha = (strength * eased) as u8;
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(alpha));
            response.clicked()
        });

    let y = screen.min.y + edge_margin(screen, top);
    let left = pos2(screen.center().x - width / 2.0, y);
    let panel = egui::Area::new(id.with("panel"))
        .order(egui::Order::Foreground)
        .fixed_pos(left.round())
        .constrain(false)
        .fade_in(false)
        // Inmóvil: así el Area detecta clics y bloquea al scrim. Si se pudiera arrastrar, egui le
        // da solo `Sense::DRAG` y los clics en textos, márgenes y huecos llegarían al fondo y
        // cerrarían la ventana.
        .movable(false)
        .interactable(open)
        .show(ctx, |ui| {
            ui.set_opacity(eased);
            let shadow = egui::epaint::Shadow {
                offset: [0, 18],
                blur: 60,
                spread: 4,
                color: Color32::from_black_alpha(if theme().is_light() { 50 } else { 120 }),
            };
            egui::Frame::new()
                .fill(panel_fill())
                .stroke(Stroke::new(1.0, border()))
                .corner_radius(PANEL_RADIUS)
                .shadow(shadow)
                .show(ui, |ui| {
                    ui.set_width(width - 2.0);
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                    content(ui)
                })
                .inner
        });

    // El fondo recién abierto va arriba de todo, y el panel siempre encima de su fondo. Solo mientras
    // entra: después los menús del panel tienen que poder quedar por encima.
    ctx.set_sublayer(scrim.response.layer_id, panel.response.layer_id);
    own_entrance(ctx, scrim.response.layer_id);
    own_entrance(ctx, panel.response.layer_id);
    if open && t < 1.0 {
        ctx.move_to_top(scrim.response.layer_id);
    }
    // Entra creciendo un poco desde arriba.
    let scale = 0.98 + 0.02 * eased;
    let pivot = pos2(screen.center().x, y);
    let shift = pivot.to_vec2() * (1.0 - scale) + vec2(0.0, -6.0 * (1.0 - eased));
    let transform = if t >= 1.0 {
        TSTransform::IDENTITY
    } else {
        TSTransform::new(shift, scale)
    };
    ctx.set_transform_layer(panel.response.layer_id, transform);

    let panel_rect = panel.response.rect;
    Some(Shown {
        clicked_outside: open && scrim.inner && !press_started_inside(ctx, id, panel_rect),
    })
}

/// Si el clic en curso empezó dentro del panel. En el frame del clic egui ya olvidó dónde se apretó,
/// así que se guarda mientras el botón está apretado y se lee al soltar: así un clic que empezó
/// adentro no cuenta como "afuera" aunque el panel se haya achicado o movido entre apretar y soltar.
fn press_started_inside(ctx: &egui::Context, id: egui::Id, panel: Rect) -> bool {
    let key = id.with("press_inside");
    if let Some(origin) = ctx.input(|i| i.pointer.press_origin()) {
        let inside = panel.contains(origin);
        ctx.data_mut(|d| d.insert_temp(key, inside));
        inside
    } else {
        let inside = ctx.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
        // Ya se soltó: el próximo clic vuelve a decidirse por dónde empieza, no por este.
        if ctx.input(|i| i.pointer.any_released()) {
            ctx.data_mut(|d| d.remove_temp::<bool>(key));
        }
        inside
    }
}

/// Lo que se tocó en el encabezado.
pub(super) struct Header {
    pub(super) close: bool,
    /// La línea de abajo del título, para colgarle un tooltip (la ruta entera, por ejemplo).
    pub(super) subtitle: Response,
}

/// El encabezado de todas las ventanas: el título, una línea tenue que dice de qué se trata y la
/// × para cerrar. Sin ícono ni cajas: el título ya dice dónde estás. Sin `subtitle`, el título
/// va solo y el encabezado es más bajo.
pub(super) fn header(ui: &mut Ui, title: &str, subtitle: &str, close_tip: &str) -> Header {
    let height = if subtitle.is_empty() { 52.0 } else { 60.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let line = |y: f32| {
        Rect::from_min_max(
            pos2(rect.min.x + PAD as f32, y - 9.0),
            pos2(rect.max.x - 56.0, y + 9.0),
        )
    };
    let painter = ui.painter();
    let top = line(rect.center().y - if subtitle.is_empty() { 0.0 } else { 9.0 });
    label(painter, top, title, medium(15.0), theme().fg);
    let bottom = line(rect.center().y + 11.0);
    label(
        painter,
        bottom,
        subtitle,
        FontId::proportional(12.0),
        dim_text(),
    );
    let subtitle = ui.interact(bottom, ui.scope_id().with("subtitulo"), Sense::hover());

    let close = Rect::from_center_size(pos2(rect.max.x - 30.0, rect.center().y), vec2(28.0, 28.0));
    let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(close));
    let close = icon_button(&mut corner, Icon::Close, close_tip).clicked();
    Header { close, subtitle }
}

/// El cuerpo y el pie de una ventana. El cuerpo usa el alto que queda hasta el borde de abajo
/// (con el mismo margen que arriba, `top` como en `show`) menos el pie, que nunca se va de la
/// pantalla: si la ventana de Orion se achica, el cuerpo pasa a tener scroll en vez de cortarse.
/// El alto del pie es el del frame anterior; el primero usa uno aproximado. `state` es lo que
/// el cuerpo y el pie comparten (los dos pueden cambiarlo, uno después del otro).
pub(super) fn body_and_footer<S>(
    ui: &mut Ui,
    id: egui::Id,
    top: f32,
    state: &mut S,
    body: impl FnOnce(&mut Ui, &mut S),
    footer: impl FnOnce(&mut Ui, &mut S),
) {
    let room = body_room(ui, id, top);
    let footer_id = id.with("alto del pie");
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(room)
        .show(ui, |ui| {
            egui::Frame::new().inner_margin(PAD).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                body(ui, state);
            });
        });

    let before = ui.cursor().min.y;
    divider(ui);
    footer(ui, state);
    let height = ui.min_rect().max.y - before;
    ui.ctx().data_mut(|d| d.insert_temp(footer_id, height));
}

/// El alto que `body_and_footer` le daría al cuerpo desde donde está el cursor, con sus márgenes
/// incluidos: para un cuerpo que reparte ese alto entre sus propias áreas con scroll.
pub(super) fn body_room(ui: &Ui, id: egui::Id, top: f32) -> f32 {
    let screen = ui.ctx().content_rect();
    let footer_height = (ui.ctx())
        .data(|d| d.get_temp::<f32>(id.with("alto del pie")))
        .unwrap_or(72.0);
    let bottom = screen.max.y - edge_margin(screen, top);
    (bottom - footer_height - ui.cursor().min.y).max(80.0)
}

/// Un campo de texto con el aspecto de las ventanas: relleno tenue y un borde que se aclara con
/// el foco. `id` es el del campo, para saber si tiene el foco.
pub(super) fn field(ui: &mut Ui, id: egui::Id, edit: egui::TextEdit<'_>) -> Response {
    let focused = ui.memory(|m| m.has_focus(id));
    let focus = ui
        .ctx()
        .animate_bool_with_time(id.with("foco"), focused, 0.08);
    egui::Frame::new()
        .fill(tint(0.028))
        .stroke(Stroke::new(1.0, tint(0.14 + 0.22 * focus)))
        .corner_radius(9.0)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.add(
                edit.id(id)
                    .font(FontId::proportional(13.5))
                    .frame(egui::Frame::NONE)
                    .desired_width(f32::INFINITY),
            )
        })
        .inner
}

/// El nombre de un campo, encima de él.
pub(super) fn field_label(ui: &mut Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(medium(12.5))
            .color(theme().fg),
    );
}

/// Texto de varias líneas en el color de apoyo.
pub(super) fn paragraph(ui: &mut Ui, text: &str, color: Color32) {
    let text = egui::RichText::new(text)
        .font(FontId::proportional(12.5))
        .color(color);
    ui.add(egui::Label::new(text).wrap());
}

/// Una línea separadora de lado a lado.
pub(super) fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, border());
}

const KEY_HEIGHT: f32 = 19.0;

fn key_galleys(ui: &Ui, keys: &str, color: Color32) -> Vec<std::sync::Arc<egui::Galley>> {
    keys.split('+')
        .filter(|k| !k.is_empty())
        .map(|k| {
            ui.painter()
                .layout_no_wrap(k.to_string(), medium(11.0), color)
        })
        .collect()
}

/// El ancho que ocupa un atajo dibujado como teclas.
pub(super) fn keys_width(ui: &Ui, keys: &str) -> f32 {
    let galleys = key_galleys(ui, keys, theme().fg);
    let caps: f32 = galleys
        .iter()
        .map(|g| (g.size().x + 10.0).max(KEY_HEIGHT))
        .sum();
    caps + 3.0 * galleys.len().saturating_sub(1) as f32
}

/// Dibuja "Ctrl+Shift+T" como teclas sueltas, alineadas a la derecha de `right`.
pub(super) fn keys_at(ui: &Ui, right: Pos2, keys: &str, color: Color32) {
    let mut x = right.x - keys_width(ui, keys);
    for galley in key_galleys(ui, keys, color) {
        let width = (galley.size().x + 10.0).max(KEY_HEIGHT);
        let cap = Rect::from_min_size(pos2(x, right.y - KEY_HEIGHT / 2.0), vec2(width, KEY_HEIGHT));
        ui.painter().rect(
            cap,
            5.0,
            tint(0.055),
            Stroke::new(1.0, tint(0.13)),
            StrokeKind::Inside,
        );
        let pos = cap.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, color);
        x += width + 3.0;
    }
}

/// Teclas como un widget más, para filas con `ui.horizontal`.
pub(super) fn keys(ui: &mut Ui, text: &str) {
    let size = vec2(keys_width(ui, text), KEY_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    keys_at(ui, rect.right_center(), text, dim_text());
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    /// La acción principal: relleno con el color del texto.
    Primary,
    Secondary,
    /// Sin fondo hasta que el mouse lo toca.
    Ghost,
    /// Como `Ghost`, pero se pone rojo: borra u olvida algo.
    Danger,
}

/// Un botón con sus estados: normal, bajo el mouse, apretado, con foco y desactivado.
pub(super) struct Button<'a> {
    text: &'a str,
    kind: Kind,
    icon: Option<Icon>,
    keys: &'a str,
    enabled: bool,
    small: bool,
}

impl<'a> Button<'a> {
    pub(super) fn new(text: &'a str, kind: Kind) -> Self {
        Self {
            text,
            kind,
            icon: None,
            keys: "",
            enabled: true,
            small: false,
        }
    }

    pub(super) fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub(super) fn keys(mut self, keys: &'a str) -> Self {
        self.keys = keys;
        self
    }

    pub(super) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub(super) fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub(super) fn show(self, ui: &mut Ui) -> Response {
        let (height, pad, size) = if self.small {
            (26.0, 10.0, 12.0)
        } else {
            (34.0, 14.0, 13.0)
        };
        let galley = ui
            .painter()
            .layout_no_wrap(self.text.to_string(), medium(size), theme().fg);
        let icon = if self.icon.is_some() { 21.0 } else { 0.0 };
        // En el botón principal las teclas van como texto: las cajitas no se leen sobre el relleno.
        let hint =
            ui.painter()
                .layout_no_wrap(self.keys.replace('+', " "), medium(11.0), theme().fg);
        let hint_width = if self.keys.is_empty() {
            0.0
        } else {
            hint.size().x + 10.0
        };
        let width = pad * 2.0 + icon + galley.size().x + hint_width;
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);

        let hovered = self.enabled && response.hovered();
        let down = self.enabled && response.is_pointer_button_down_on();
        let hover =
            ui.ctx()
                .animate_bool_with_time(response.id.with("hover"), hovered, HOVER_SECONDS);
        let t = theme();
        let danger = t.ansi[1];
        let (mut fill, mut stroke, mut text) = match self.kind {
            Kind::Primary => (
                mix(t.fg, panel_fill(), 0.08 * (1.0 - hover)),
                Color32::TRANSPARENT,
                panel_fill(),
            ),
            Kind::Secondary => (tint(0.07 + 0.05 * hover), tint(0.14 + 0.08 * hover), t.fg),
            Kind::Ghost => (
                tint(0.08).gamma_multiply(hover),
                Color32::TRANSPARENT,
                mix(dim_text(), t.fg, hover),
            ),
            Kind::Danger => (
                mix(panel_fill(), danger, 0.16).gamma_multiply(hover),
                Color32::TRANSPARENT,
                mix(dim_text(), danger, hover),
            ),
        };
        if down {
            fill = mix(fill, panel_fill(), 0.18);
        }
        if !self.enabled {
            fill = tint(0.04);
            stroke = tint(0.08);
            text = mix(t.fg, panel_fill(), 0.65);
        }
        let body = if down { rect.shrink(1.0) } else { rect };
        let radius = if self.small { 7.0 } else { 9.0 };
        ui.painter().rect(
            body,
            radius,
            fill,
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
        if response.has_focus() {
            ui.painter().rect_stroke(
                body.expand(2.0),
                radius + 2.0,
                Stroke::new(1.5, tint(0.55)),
                StrokeKind::Outside,
            );
        }
        let mut x = body.center().x - (width - pad * 2.0) / 2.0;
        if let Some(i) = self.icon {
            draw_icon_size(ui, i, pos2(x + 7.0, body.center().y), text, 14.0);
            x += icon;
        }
        let text_width = galley.size().x;
        ui.painter().galley_with_override_text_color(
            pos2(x, body.center().y - galley.size().y / 2.0),
            galley,
            text,
        );
        if !self.keys.is_empty() {
            let pos = pos2(x + text_width + 10.0, body.center().y - hint.size().y / 2.0);
            ui.painter()
                .galley_with_override_text_color(pos, hint, text.gamma_multiply(0.6));
        }
        response.on_hover_cursor(if self.enabled {
            CursorIcon::PointingHand
        } else {
            CursorIcon::NotAllowed
        })
    }
}

/// Un botón cuadrado de solo un ícono.
pub(super) fn icon_button(ui: &mut Ui, icon: Icon, tip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        response.hovered(),
        HOVER_SECONDS,
    );
    ui.painter()
        .rect_filled(rect, 7.0, tint(0.09).gamma_multiply(hover));
    let color = mix(dim_text(), theme().fg, hover);
    draw_icon_size(ui, icon, rect.center(), color, 15.0);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
}

/// Una pastilla que se puede elegir: filtros, ejecutores, planificador.
pub(super) fn chip(ui: &mut Ui, text: &str, on: bool, enabled: bool, check: bool) -> Response {
    chip_sized(ui, text, on, enabled, check, None)
}

/// El ancho que ocupa `chip` con ese texto: para darles a varias el mismo ancho.
pub(super) fn chip_width(ui: &Ui, text: &str, check: bool) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), medium(12.0), theme().fg);
    galley.size().x + 20.0 + if check { 16.0 } else { 0.0 }
}

/// `chip` con un ancho fijo (si `width` lo pide): así una fila de chips queda en columnas. El
/// texto va centrado, o después de la marca si la tiene.
pub(super) fn chip_sized(
    ui: &mut Ui,
    text: &str,
    on: bool,
    enabled: bool,
    check: bool,
    width: Option<f32>,
) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), medium(12.0), theme().fg);
    let mark = if check { 16.0 } else { 0.0 };
    let natural = galley.size().x + 20.0 + mark;
    let size = vec2(width.map_or(natural, |w| w.max(natural)), 26.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && response.hovered();
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), hovered, HOVER_SECONDS);
    let selected = ui
        .ctx()
        .animate_bool_with_time(response.id.with("on"), on, HOVER_SECONDS);
    let fill = tint(0.12 * selected + 0.06 * hover);
    let stroke = tint(0.11 + 0.13 * selected + 0.06 * hover);
    let color = if !enabled {
        mix(theme().fg, panel_fill(), 0.68)
    } else {
        mix(dim_text(), theme().fg, selected.max(hover))
    };
    ui.painter().rect(
        rect,
        13.0,
        fill,
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    if check {
        let c = pos2(rect.min.x + 15.0, rect.center().y);
        if on {
            draw_icon_size(ui, Icon::Check, c, theme().fg, 13.0);
        } else {
            ui.painter().circle_stroke(c, 4.0, Stroke::new(1.0, color));
        }
    }
    let x = if check {
        rect.min.x + 10.0 + mark
    } else {
        rect.center().x - galley.size().x / 2.0
    };
    let pos = pos2(x, rect.center().y - galley.size().y / 2.0);
    ui.painter()
        .galley_with_override_text_color(pos, galley, color);
    response.on_hover_cursor(if enabled {
        CursorIcon::PointingHand
    } else {
        CursorIcon::NotAllowed
    })
}

/// Una etiqueta chica que no se puede tocar: un estado, una rama.
pub(super) fn badge(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), medium(11.0), color);
    let size = vec2(galley.size().x + 14.0, 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, 6.0, mix(panel_fill(), color, 0.14));
    let pos = rect.center() - galley.size() / 2.0;
    ui.painter().galley(pos, galley, color);
    response
}

/// Texto de una línea centrado en vertical, que termina en "…" si no entra.
pub(super) fn line_at(painter: &Painter, rect: Rect, text: &str, font: FontId, color: Color32) {
    label(painter, rect, text, font, color);
}

/// Texto centrado en `center`.
pub(super) fn centered(painter: &Painter, center: Pos2, text: &str, font: FontId, color: Color32) {
    painter.text(center, Align2::CENTER_CENTER, text, font, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(time: f64, events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))),
            time: Some(time),
            events,
            ..Default::default()
        }
    }

    fn press(p: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Dónde empezó el clic se recuerda hasta que se suelta: al soltar, egui ya olvidó el origen.
    #[test]
    fn where_a_click_started_survives_until_release() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("prueba");
        let panel = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 200.0));
        let (inside, outside) = (pos2(150.0, 150.0), pos2(50.0, 50.0));
        let frame = |time: f64, events: Vec<egui::Event>| {
            let mut out = ctx.run_ui(input(time, events), |_| {});
            out.textures_delta.clear();
        };

        frame(0.0, vec![egui::Event::PointerMoved(inside)]);
        frame(0.1, vec![press(inside, true)]);
        assert!(press_started_inside(&ctx, id, panel));
        // Se suelta afuera: sigue contando como un clic que empezó adentro.
        frame(0.2, vec![press(outside, false)]);
        assert!(press_started_inside(&ctx, id, panel));

        // El próximo clic afuera sí es afuera, y no arrastra el anterior.
        frame(0.3, vec![egui::Event::PointerMoved(outside)]);
        frame(0.4, vec![press(outside, true)]);
        assert!(!press_started_inside(&ctx, id, panel));
        frame(0.5, vec![press(outside, false)]);
        assert!(!press_started_inside(&ctx, id, panel));
    }

    /// Con mucho contenido y una ventana baja, el cuerpo pasa a tener scroll y el pie queda
    /// adentro de la pantalla, con el mismo margen abajo que arriba.
    #[test]
    fn un_cuerpo_alto_no_saca_el_pie_de_la_pantalla() {
        let ctx = egui::Context::default();
        let mut footer_bottom = 0.0;
        // El pie se mide en un frame y se usa en el siguiente.
        for frame in 0..3 {
            let mut out = ctx.run_ui(input(frame as f64, vec![]), |ui| {
                show(ui.ctx(), "prueba", true, 400.0, SHEET_TOP, |ui| {
                    header(ui, "Título", "Detalle", "Cerrar");
                    let id = egui::Id::unique("prueba: cuerpo");
                    let body = |ui: &mut Ui, _: &mut ()| {
                        ui.allocate_exact_size(vec2(100.0, 2000.0), Sense::hover());
                    };
                    let foot = |ui: &mut Ui, _: &mut ()| {
                        let (rect, _) = ui.allocate_exact_size(vec2(100.0, 50.0), Sense::hover());
                        footer_bottom = rect.max.y;
                    };
                    body_and_footer(ui, id, SHEET_TOP, &mut (), body, foot);
                });
            });
            out.textures_delta.clear();
        }
        let screen = 700.0;
        assert!(
            footer_bottom
                <= screen
                    - edge_margin(
                        Rect::from_min_size(Pos2::ZERO, vec2(900.0, screen)),
                        SHEET_TOP
                    )
                    + 1.0,
            "el pie termina en {footer_bottom}"
        );
        assert!(footer_bottom > 300.0, "el cuerpo usa el alto que hay");
    }
}
