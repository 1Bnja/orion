//! Los menús de Orion (clic derecho, «+», desplegables con acciones): una sola fila para todos,
//! con su ícono en una columna, el texto en otra y el atajo a la derecha. Lo que borra o descarta
//! va en rojo y al final. El marco (fondo, borde, sombra y esquinas) sale de `Theme::visuals` y la
//! entrada, de `motion`.
//!
//! No se usan los botones de egui: en un menú quedan pegados al borde, cada uno se ilumina solo a
//! lo ancho de su texto y los que llevan ícono no se alinean con los que no.

use super::chrome::{Icon, LOGO, draw_icon_size, draw_logo, label, medium};
use super::motion;
use super::overlay::mix;
use crate::colors::theme;
use crate::logo::Logo;
use eframe::egui::containers::menu::{MenuState, SubMenu};
use eframe::egui::{self, Color32, FontId, Rect, Response, Sense, Stroke, Ui, pos2, vec2};

/// El margen entre el borde del menú y sus filas.
pub(super) const MARGIN: i8 = 5;
/// Ningún menú es más angosto: con una o dos acciones cortas parecía un aviso.
const MIN_WIDTH: f32 = 196.0;
const ROW: f32 = 28.0;
/// Las esquinas de una fila siguen a las del menú (10, menos el margen).
const RADIUS: f32 = 6.0;
/// Dónde va el centro del ícono y dónde empieza el texto.
const ICON_X: f32 = 17.0;
const TEXT_X: f32 = 33.0;
const PAD: f32 = 10.0;

/// Lo que va delante del texto.
#[derive(Clone, Copy)]
enum Lead {
    Icon(Icon),
    Logo(Logo),
}

/// Una acción del menú.
#[must_use]
pub(super) struct Entry<'a> {
    lead: Lead,
    text: &'a str,
    hint: String,
    danger: bool,
    enabled: bool,
}

pub(super) fn entry(icon: Icon, text: &str) -> Entry<'_> {
    Entry {
        lead: Lead::Icon(icon),
        text,
        hint: String::new(),
        danger: false,
        enabled: true,
    }
}

/// La de un agente: con su logo.
pub(super) fn agent(logo: Logo, text: &str) -> Entry<'_> {
    Entry {
        lead: Lead::Logo(logo),
        ..entry(Icon::Robot, text)
    }
}

impl Entry<'_> {
    /// El atajo que hace lo mismo, como lo da `keys!` («Cmd+Shift+D»).
    pub(super) fn keys(mut self, keys: &str) -> Self {
        self.hint = super::home::shortcut(keys);
        self
    }

    /// Borra o descarta algo.
    pub(super) fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub(super) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Dibuja la fila. Al elegirla, el menú se cierra solo.
    pub(super) fn show(self, ui: &mut Ui) -> Response {
        let response = self.row(ui, false, false);
        if response.clicked() {
            ui.close();
        }
        response
    }

    /// `sub`: abre un submenú (lleva la flecha); `open`: está abierto, así que sigue encendida.
    fn row(self, ui: &mut Ui, sub: bool, open: bool) -> Response {
        prepare(ui);
        let font = FontId::proportional(13.0);
        let small = FontId::proportional(11.5);
        let measure = |text: &str, font: &FontId| {
            let galley = (ui.painter()).layout_no_wrap(text.into(), font.clone(), Color32::WHITE);
            galley.size().x
        };
        let side = if sub {
            14.0
        } else {
            measure(&self.hint, &small)
        };
        let gap = if side > 0.0 { 24.0 } else { 0.0 };
        let width = TEXT_X + measure(self.text, &font) + gap + side + PAD;
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        // El menú es justificado: la fila toma todo su ancho, no solo el de su texto.
        let (rect, response) = ui.allocate_at_least(vec2(width, ROW), sense);
        let text = self.text;
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, self.enabled, text));

        let on = self.enabled && (response.hovered() || response.has_focus() || open);
        let lit = motion::hover(ui.ctx(), response.id, on);
        let t = theme();
        let red = t.ansi[1];
        if lit > 0.0 {
            let fill = if self.danger {
                red.gamma_multiply(0.16)
            } else {
                t.fg.gamma_multiply(0.09)
            };
            let fill = fill.gamma_multiply(lit);
            ui.painter().rect_filled(rect, RADIUS, fill);
        }
        let (ink, icon) = match (self.enabled, self.danger) {
            (false, _) => (t.muted().gamma_multiply(0.7), t.muted().gamma_multiply(0.7)),
            (_, true) => (red, red),
            _ => (t.fg, mix(t.secondary(), t.fg, lit)),
        };
        let y = rect.center().y;
        match self.lead {
            Lead::Icon(name) => {
                draw_icon_size(ui, name, pos2(rect.min.x + ICON_X, y), icon, 15.0);
            }
            Lead::Logo(logo) => {
                draw_logo(ui, logo, pos2(rect.min.x + ICON_X - LOGO / 2.0, y), icon);
            }
        }
        let end = rect.max.x - PAD;
        let words = Rect::from_x_y_ranges(rect.min.x + TEXT_X..=end - side, rect.y_range());
        label(ui.painter(), words, self.text, font, ink);
        if sub {
            let at = pos2(end - 5.0, y);
            draw_icon_size(ui, Icon::ChevronRight, at, icon, 13.0);
        } else if !self.hint.is_empty() {
            let at = Rect::from_x_y_ranges(end - side..=end + 1.0, rect.y_range());
            label(ui.painter(), at, &self.hint, small, t.muted());
        }
        response
    }

    /// La fila abre otro menú al costado.
    pub(super) fn submenu(self, ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
        prepare(ui);
        // El id que va a tener la fila: hay que saber si su menú está abierto antes de dibujarla.
        let id = SubMenu::id_from_widget_id(ui.next_auto_id());
        let open = MenuState::from_ui(ui, |state, _| state.open_item == Some(id));
        let row = self.row(ui, true, open);
        SubMenu::new().show(ui, &row, content);
    }
}

/// El ancho mínimo y las filas pegadas: el aire lo pone cada una adentro, así no hay huecos en
/// los que el mouse no esté sobre ninguna.
fn prepare(ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.set_min_width(MIN_WIDTH);
}

/// Un rótulo tenue sobre un grupo de acciones.
pub(super) fn title(ui: &mut Ui, text: &str) {
    prepare(ui);
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), medium(11.0), theme().muted());
    let size = vec2(galley.size().x + 2.0 * PAD, 24.0);
    let (rect, _) = ui.allocate_at_least(size, Sense::hover());
    let at = rect.shrink2(vec2(PAD, 0.0));
    label(ui.painter(), at, text, medium(11.0), theme().muted());
}

/// Un texto de apoyo, en gris, que ocupa las líneas que necesite.
pub(super) fn note(ui: &mut Ui, text: &str) {
    prepare(ui);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(PAD as i8, 5))
        .show(ui, |ui| {
            ui.set_max_width(260.0);
            let text = egui::RichText::new(text).size(12.0).color(theme().muted());
            ui.add(egui::Label::new(text).wrap());
        });
}

/// La línea entre dos grupos, de borde a borde del menú.
pub(super) fn separator(ui: &mut Ui) {
    prepare(ui);
    let (rect, _) = ui.allocate_at_least(vec2(0.0, 9.0), Sense::hover());
    let line = ui.visuals().window_stroke;
    let across = rect.x_range().expand(f32::from(MARGIN));
    ui.painter().hline(across, rect.center().y, line);
}

/// Una fila de colores para elegir uno: cada muestra con su nombre al pasar el mouse y un anillo
/// en la elegida. La primera, vacía, es «sin color». Devuelve lo que se eligió.
pub(super) fn swatches<T: Copy + PartialEq>(
    ui: &mut Ui,
    none: &str,
    colors: &[(T, &str, Color32)],
    chosen: Option<T>,
) -> Option<Option<T>> {
    const STEP: f32 = 23.0;
    prepare(ui);
    let width = (colors.len() + 1) as f32 * STEP + PAD;
    let (rect, row) = ui.allocate_at_least(vec2(width, 30.0), Sense::hover());
    let none = (None, none, Color32::TRANSPARENT);
    let all =
        std::iter::once(none).chain(colors.iter().map(|&(c, name, ink)| (Some(c), name, ink)));
    let mut picked = None;
    for (i, (value, name, ink)) in all.enumerate() {
        let center = pos2(rect.min.x + ICON_X + i as f32 * STEP, rect.center().y);
        let at = Rect::from_center_size(center, vec2(STEP, rect.height()));
        let dot = ui.interact(at, row.id.with(i), Sense::click());
        let lit = motion::hover(ui.ctx(), dot.id, dot.hovered() || dot.has_focus());
        let radius = 6.0 + lit;
        let painter = ui.painter();
        if value.is_some() {
            painter.circle_filled(center, radius, ink);
        } else {
            let line = Stroke::new(1.3, theme().muted());
            painter.circle_stroke(center, radius - 0.5, line);
            let d = vec2(0.7, -0.7) * (radius - 0.5);
            painter.line_segment([center - d, center + d], line);
        }
        if value == chosen {
            painter.circle_stroke(center, 9.5, Stroke::new(1.5, theme().fg));
        }
        dot.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, value == chosen, name)
        });
        if dot.on_hover_text(name).clicked() {
            picked = Some(value);
            ui.close();
        }
    }
    picked
}
