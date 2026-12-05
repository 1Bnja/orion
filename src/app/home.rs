//! El inicio vacío: lo que se ve cuando no hay ninguna terminal abierta. Va al estilo de las
//! pantallas de inicio de Linear, Zed o Claude: el logo pequeño, el nombre, una tarjeta tenue con
//! las dos acciones que importan al empezar y, debajo, una pista para encontrar todo lo demás.
//! Sin bordes ni colores propios: todo sale del tema, así se ve igual de bien en claro y oscuro.

use super::chrome::{Icon, draw_icon_size, label, medium};
use super::overlay::mix;
use super::{Action, Orion};
use crate::colors::{surface, theme};
use crate::i18n::t;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, pos2,
    vec2,
};

/// Una acción de la tarjeta.
struct Shortcut {
    label: &'static str,
    icon: Icon,
    keys: &'static str,
    action: Action,
}

/// Solo lo que se hace al empezar. El resto (configuración, barra lateral…) está en la paleta,
/// y la pista de abajo dice cómo abrirla.
fn shortcuts() -> [Shortcut; 2] {
    [
        Shortcut {
            label: t("Nueva pestaña"),
            icon: Icon::Plus,
            keys: keys!("+Shift+T"),
            action: Action::NewTab(None),
        },
        Shortcut {
            label: t("Nuevo proyecto"),
            icon: Icon::Folder,
            keys: keys!("+Shift+O"),
            action: Action::NewProject,
        },
    ]
}

const PALETTE_KEYS: &str = keys!("+Shift+P");

/// Un atajo como texto corrido. En macOS, con los símbolos y en el orden de los menús del
/// sistema (⌃⌥⇧⌘ y la tecla al final, sin separadores): `Cmd+Shift+T` → `⇧⌘T`. En los demás
/// sistemas queda como está: `Ctrl+Shift+T`.
fn shortcut_text(keys: &str, mac: bool) -> String {
    if !mac {
        return keys.to_owned();
    }
    const ORDER: [(&str, &str); 5] = [
        ("Ctrl", "⌃"),
        ("Alt", "⌥"),
        ("Option", "⌥"),
        ("Shift", "⇧"),
        ("Cmd", "⌘"),
    ];
    let parts: Vec<&str> = keys.split('+').collect();
    let mut text: String = ORDER
        .iter()
        .filter(|(name, _)| parts.contains(name))
        .map(|(_, glyph)| *glyph)
        .collect();
    for part in parts {
        if !ORDER.iter().any(|(name, _)| *name == part) {
            text.push_str(part);
        }
    }
    text
}

fn shortcut(keys: &str) -> String {
    shortcut_text(keys, cfg!(target_os = "macos"))
}

/// El logo, sin cuadro detrás: una marca, no un ícono de app.
const MARK: f32 = 36.0;
const NAME_SIZE: f32 = 20.0;
/// Logo, nombre y el aire hasta la tarjeta.
const HERO_H: f32 = MARK + 14.0 + NAME_SIZE + 36.0;
const CARD_W: f32 = 340.0;
const CARD_PAD: f32 = 6.0;
const ROW_H: f32 = 40.0;
const ROW_GAP: f32 = 2.0;
/// De la tarjeta a la pista de abajo, y la pista misma.
const HINT_H: f32 = 24.0 + 16.0;

const LOGO_SVG: &[u8] = include_bytes!("../../assets/logo.svg");

/// The SVG drawn at exactly `side` × `side` pixels, in white so it can be tinted.
fn rasterize(svg: &[u8], side: u32) -> egui::ColorImage {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).expect("logo SVG");
    let mut pixels = tiny_skia::Pixmap::new(side, side).expect("logo size");
    let scale = side as f32 / tree.size().width();
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixels.as_mut());
    let size = [side as usize, side as usize];
    egui::ColorImage::from_rgba_premultiplied(size, pixels.data())
}

/// The logo for the current screen scale: rendered once per pixel size, so it is never stretched.
fn logo_texture(ctx: &egui::Context, side: u32) -> TextureHandle {
    let id = egui::Id::unique(("logo-svg", side));
    if let Some(handle) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return handle;
    }
    let image = rasterize(LOGO_SVG, side);
    let handle = ctx.load_texture("logo-svg", image, Default::default());
    ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
    handle
}

impl Orion {
    /// Full-pane home when every tab is closed.
    pub(super) fn draw_home(&mut self, ui: &mut egui::Ui, area: egui::Rect) -> Option<Action> {
        let frame = surface(theme().sidebar());
        ui.painter().rect_filled(area, 0.0, frame);
        // El mismo marco que los paneles de la terminal (`draw_panes`): junto a la barra lateral
        // no hay hueco a la izquierda, así el inicio y la terminal quedan en el mismo lugar.
        let left = if self.sidebar_hidden {
            super::PANE_GAP
        } else {
            0.0
        };
        let inner = egui::Rect::from_min_max(
            area.min + egui::vec2(left, 0.0),
            area.max - egui::Vec2::splat(super::PANE_GAP),
        );
        ui.painter()
            .rect_filled(inner, super::PANE_RADIUS, surface(theme().bg));
        ui.painter().rect_stroke(
            inner,
            super::PANE_RADIUS,
            Stroke::new(1.0, theme().line()),
            StrokeKind::Inside,
        );
        paint_home(ui, inner)
    }
}

/// Un paso del fondo hacia el color del texto: los rellenos tenues que reemplazan a los bordes.
fn tone(strength: f32) -> Color32 {
    mix(theme().bg, theme().fg, strength)
}

/// El logo en píxeles enteros, un texel por píxel, para que los bordes queden nítidos.
fn paint_mark(ui: &egui::Ui, painter: &egui::Painter, center: Pos2) {
    let scale = ui.ctx().pixels_per_point();
    let side = (MARK * scale).round();
    let texture = logo_texture(ui.ctx(), side as u32);
    let corner = center - vec2(side, side) / (2.0 * scale);
    let corner = pos2(
        (corner.x * scale).round() / scale,
        (corner.y * scale).round() / scale,
    );
    let mark = Rect::from_min_size(corner, vec2(side, side) / scale);
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    painter.image(texture.id(), mark, uv, theme().secondary());
}

fn paint_home(ui: &mut egui::Ui, rect: Rect) -> Option<Action> {
    let list = shortcuts();
    let card_h = CARD_PAD * 2.0 + list.len() as f32 * (ROW_H + ROW_GAP) - ROW_GAP;
    // En un panel bajo, las acciones importan más que el logo.
    let hero = rect.height() >= HERO_H + card_h + HINT_H + 64.0;
    let block_h = card_h + HINT_H + if hero { HERO_H } else { 0.0 };
    // Un poco por encima del centro: el centro óptico, como en casi todas las pantallas vacías.
    let center_y = rect.center().y - rect.height() * 0.04;
    let mut y = (center_y - block_h / 2.0).max(rect.min.y + 12.0);
    let cx = rect.center().x;
    let painter = ui.painter().with_clip_rect(rect);

    if hero {
        paint_mark(ui, &painter, pos2(cx, y + MARK / 2.0));
        painter.text(
            pos2(cx, y + MARK + 14.0 + NAME_SIZE / 2.0),
            egui::Align2::CENTER_CENTER,
            "Orion",
            medium(NAME_SIZE),
            theme().fg,
        );
        y += HERO_H;
    }

    let width = CARD_W.min(rect.width() - 48.0);
    let card = Rect::from_min_size(pos2(cx - width / 2.0, y), vec2(width, card_h));
    painter.rect_filled(card, 12.0, tone(0.035));

    let mut action = None;
    let mut row_y = card.min.y + CARD_PAD;
    for item in list {
        let row = Rect::from_min_size(
            pos2(card.min.x + CARD_PAD, row_y),
            vec2(card.width() - CARD_PAD * 2.0, ROW_H),
        );
        let id = ui.scope_id().with(("home", item.label));
        let response = ui.interact(row, id, Sense::click());
        let hover = ui
            .ctx()
            .animate_bool_with_time(id.with("hover"), response.hovered(), 0.08);
        let down = if response.is_pointer_button_down_on() {
            0.02
        } else {
            0.0
        };
        // Sin mouse encima, la fila es del mismo color que la tarjeta: no hay cajas dentro de cajas.
        painter.rect_filled(row, 8.0, tone(0.035 + 0.035 * hover + down));

        let ink = mix(theme().muted(), theme().fg, hover);
        draw_icon_size(
            ui,
            item.icon,
            pos2(row.min.x + 20.0, row.center().y),
            ink,
            16.0,
        );

        let keys = painter.layout_no_wrap(
            shortcut(item.keys),
            FontId::proportional(12.5),
            theme().muted(),
        );
        let keys_x = row.max.x - 14.0 - keys.size().x;
        painter.galley(
            pos2(keys_x, row.center().y - keys.size().y / 2.0),
            keys,
            theme().muted(),
        );

        let text = Rect::from_min_max(
            pos2(row.min.x + 40.0, row.min.y),
            pos2(keys_x - 12.0, row.max.y),
        );
        label(&painter, text, item.label, medium(14.0), theme().fg);

        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            action = Some(item.action);
        }
        row_y += ROW_H + ROW_GAP;
    }

    // La pista: texto y nada más, para que la tarjeta siga siendo lo único que se toca.
    let mut job = LayoutJob::default();
    let format = |font: FontId, color: Color32| TextFormat {
        font_id: font,
        color,
        ..Default::default()
    };
    job.append(
        &shortcut(PALETTE_KEYS),
        0.0,
        format(medium(12.5), theme().secondary()),
    );
    job.append(
        t("  para buscar cualquier acción"),
        0.0,
        format(FontId::proportional(12.5), theme().muted()),
    );
    let hint = painter.layout_job(job);
    painter.galley(
        pos2(cx - hint.size().x / 2.0, card.max.y + HINT_H - 16.0),
        hint,
        theme().muted(),
    );
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_atajos_en_mac_van_con_simbolos_y_en_orden() {
        assert_eq!(shortcut_text("Cmd+Shift+T", true), "⇧⌘T");
        assert_eq!(shortcut_text("Shift+Cmd+P", true), "⇧⌘P");
        assert_eq!(shortcut_text("Cmd+,", true), "⌘,");
        assert_eq!(shortcut_text("Ctrl+Alt+Cmd+K", true), "⌃⌥⌘K");
    }

    #[test]
    fn fuera_de_mac_los_atajos_quedan_como_estan() {
        assert_eq!(shortcut_text("Ctrl+Shift+T", false), "Ctrl+Shift+T");
    }

    #[test]
    fn the_logo_svg_has_a_face_with_cut_out_eyes() {
        let side = 168; // dos píxeles por unidad del diseño
        let image = rasterize(LOGO_SVG, side);
        // Un punto en las unidades del viewBox ("18 16 84 84").
        let alpha = |x: usize, y: usize| image.pixels[(y - 16) * 2 * 168 + (x - 18) * 2].a();
        assert_eq!(alpha(60, 80), 255, "la cara está pintada");
        assert_eq!(alpha(60, 20), 0, "entre las orejas no hay nada");
        assert_eq!(alpha(74, 56), 0, "el ojo cerrado es un recorte");
        assert_eq!(alpha(49, 59), 0, "el ojo de prompt es un recorte");
    }
}
