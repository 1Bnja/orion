//! Small pieces shared by Orion's own UI (the title bar and the sidebar): icons and text.
//! Icons are Tabler outline PNGs (MIT), tinted to the theme color.

use super::motion;
use super::overlay::mix;
use crate::colors::theme;
use crate::fonts::medium_family;
use crate::i18n::tf;
use crate::logo::Logo;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, Sense, TextureHandle, pos2, vec2};

/// Corner radius of rows and buttons.
pub(super) const RADIUS: f32 = 7.0;

/// The UI font with a bit more weight.
pub(super) fn medium(size: f32) -> FontId {
    FontId::new(size, medium_family())
}

#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub(super) enum Icon {
    Gear = 0,
    /// Command palette (prompt).
    Palette = 1,
    Sidebar = 2,
    Split = 3,
    Theme = 4,
    Plus = 5,
    Chevron = 6,
    Close = 7,
    Search = 8,
    Appearance = 9,
    Colors = 10,
    Font = 11,
    Terminal = 12,
    Advanced = 13,
    ChevronRight = 15,
    GitBranch = 16,
    GitCommit = 17,
    GitMerge = 18,
    GitPullRequest = 19,
    GitCherryPick = 20,
    /// Traer commits (pull).
    ArrowBarToDown = 21,
    /// Subir commits (push).
    ArrowBarUp = 22,
    /// Volver a leer el repo (fetch).
    Refresh = 23,
    /// Guardar cambios aparte (stash).
    Archive = 24,
    /// Recuperar un stash (pop).
    PackageExport = 25,
    Tag = 26,
    Folder = 27,
    Cloud = 28,
    Check = 29,
    Copy = 30,
    Trash = 31,
    AlertTriangle = 32,
    /// Deshacer un commit (revert).
    ArrowBackUp = 33,
    FilePlus = 34,
    FileMinus = 35,
    FileDiff = 36,
    ExternalLink = 37,
    ChartBar = 39,
    /// Orquestar: una tarea que se reparte en subtareas.
    Sitemap = 40,
    /// Los agentes de código.
    Robot = 42,
    /// El asistente: lo que sugiere un modelo.
    Sparkles = 43,
    /// El grafo de dependencias (mapa de archivos): tres nodos unidos. No es de Tabler: está
    /// dibujado para Orion con sus mismas reglas (ver `assets/icons/README.md`).
    GraphNodes = 44,
    /// Los adjuntos de la tarea del orquestador: una imagen, un archivo de código, un documento y
    /// un enlace.
    Photo = 45,
    FileCode = 46,
    FileText = 47,
    Link = 48,
    /// Enviar (crear el plan).
    ArrowUp = 49,
}

impl Icon {
    fn png(self) -> &'static [u8] {
        match self {
            Icon::Gear => include_bytes!("../../assets/icons/settings.png"),
            Icon::Palette => include_bytes!("../../assets/icons/terminal-2.png"),
            Icon::Sidebar => include_bytes!("../../assets/icons/layout-sidebar.png"),
            Icon::Split => include_bytes!("../../assets/icons/columns-2.png"),
            Icon::Theme => include_bytes!("../../assets/icons/moon.png"),
            Icon::Plus => include_bytes!("../../assets/icons/plus.png"),
            Icon::Chevron => include_bytes!("../../assets/icons/chevron-down.png"),
            Icon::Close => include_bytes!("../../assets/icons/x.png"),
            Icon::Search => include_bytes!("../../assets/icons/search.png"),
            Icon::Appearance => include_bytes!("../../assets/icons/sun.png"),
            Icon::Colors => include_bytes!("../../assets/icons/palette.png"),
            Icon::Font => include_bytes!("../../assets/icons/typography.png"),
            Icon::Terminal => include_bytes!("../../assets/icons/terminal-2.png"),
            Icon::Advanced => include_bytes!("../../assets/icons/adjustments.png"),
            Icon::ChevronRight => include_bytes!("../../assets/icons/chevron-right.png"),
            Icon::GitBranch => include_bytes!("../../assets/icons/git-branch.png"),
            Icon::GitCommit => include_bytes!("../../assets/icons/git-commit.png"),
            Icon::GitMerge => include_bytes!("../../assets/icons/git-merge.png"),
            Icon::GitPullRequest => include_bytes!("../../assets/icons/git-pull-request.png"),
            Icon::GitCherryPick => include_bytes!("../../assets/icons/git-cherry-pick.png"),
            Icon::ArrowBarToDown => include_bytes!("../../assets/icons/arrow-bar-to-down.png"),
            Icon::ArrowBarUp => include_bytes!("../../assets/icons/arrow-bar-up.png"),
            Icon::Refresh => include_bytes!("../../assets/icons/refresh.png"),
            Icon::Archive => include_bytes!("../../assets/icons/archive.png"),
            Icon::PackageExport => include_bytes!("../../assets/icons/package-export.png"),
            Icon::Tag => include_bytes!("../../assets/icons/tag.png"),
            Icon::Folder => include_bytes!("../../assets/icons/folder.png"),
            Icon::Cloud => include_bytes!("../../assets/icons/cloud.png"),
            Icon::Check => include_bytes!("../../assets/icons/check.png"),
            Icon::Copy => include_bytes!("../../assets/icons/copy.png"),
            Icon::Trash => include_bytes!("../../assets/icons/trash.png"),
            Icon::AlertTriangle => include_bytes!("../../assets/icons/alert-triangle.png"),
            Icon::ArrowBackUp => include_bytes!("../../assets/icons/arrow-back-up.png"),
            Icon::FilePlus => include_bytes!("../../assets/icons/file-plus.png"),
            Icon::FileMinus => include_bytes!("../../assets/icons/file-minus.png"),
            Icon::FileDiff => include_bytes!("../../assets/icons/file-diff.png"),
            Icon::ExternalLink => include_bytes!("../../assets/icons/external-link.png"),
            Icon::ChartBar => include_bytes!("../../assets/icons/chart-bar.png"),
            Icon::Sitemap => include_bytes!("../../assets/icons/sitemap.png"),
            Icon::Robot => include_bytes!("../../assets/icons/robot.png"),
            Icon::Sparkles => include_bytes!("../../assets/icons/sparkles.png"),
            Icon::GraphNodes => include_bytes!("../../assets/icons/graph-nodes.png"),
            Icon::Photo => include_bytes!("../../assets/icons/photo.png"),
            Icon::FileCode => include_bytes!("../../assets/icons/file-code.png"),
            Icon::FileText => include_bytes!("../../assets/icons/file-text.png"),
            Icon::Link => include_bytes!("../../assets/icons/link.png"),
            Icon::ArrowUp => include_bytes!("../../assets/icons/arrow-up.png"),
        }
    }
}

/// Loads a Tabler icon once per egui context (white PNG, tinted when drawn).
fn texture(ctx: &egui::Context, icon: Icon) -> TextureHandle {
    let id = egui::Id::unique(("tabler", icon as u8));
    if let Some(handle) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return handle;
    }
    let image = image::load_from_memory(icon.png()).expect("Tabler PNG");
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
    let handle = ctx.load_texture(format!("tabler-{icon:?}"), color, Default::default());
    ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
    handle
}

/// Un ícono Tabler como imagen para los botones de egui.
pub(super) fn icon_image(ui: &egui::Ui, icon: Icon) -> egui::Image<'static> {
    let tex = texture(ui.ctx(), icon);
    egui::Image::new(egui::load::SizedTexture::new(tex.id(), vec2(16.0, 16.0))).tint(theme().fg)
}

/// Reserva el espacio de la barra para que el último valor nunca quede debajo del pulgar.
pub(super) fn inset_scrollbar(ui: &mut egui::Ui) {
    let scroll = &mut ui.spacing_mut().scroll;
    scroll.floating = false;
    scroll.bar_width = 5.0;
    scroll.bar_inner_margin = 12.0;
    scroll.bar_outer_margin = 0.0;
}

/// Draws a Tabler icon centered on `c`, tinted with `color`.
pub(super) fn draw_icon(ui: &egui::Ui, icon: Icon, c: Pos2, color: Color32) {
    draw_icon_size(ui, icon, c, color, 16.0);
}

/// Same as `draw_icon`, with an explicit side length in points.
pub(super) fn draw_icon_size(ui: &egui::Ui, icon: Icon, c: Pos2, color: Color32, size: f32) {
    paint_icon(ui.painter(), icon, c, color, size);
}

/// Same as `draw_icon_size`, with a painter (so it follows the painter's clip and opacity).
pub(super) fn paint_icon(painter: &Painter, icon: Icon, c: Pos2, color: Color32, size: f32) {
    let tex = texture(painter.ctx(), icon);
    let rect = Rect::from_center_size(c, vec2(size, size));
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(tex.id(), rect, uv, color);
}

/// Same as `paint_icon`, turned `angle` radians clockwise around its center.
pub(super) fn paint_icon_turned(
    painter: &Painter,
    icon: Icon,
    c: Pos2,
    color: Color32,
    size: f32,
    angle: f32,
) {
    if angle == 0.0 {
        return paint_icon(painter, icon, c, color, size);
    }
    let mut mesh = egui::Mesh::with_texture(texture(painter.ctx(), icon).id());
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    mesh.add_rect_with_uv(Rect::from_center_size(c, vec2(size, size)), uv, color);
    mesh.rotate(egui::emath::Rot2::from_angle(angle), c);
    painter.add(mesh);
}

/// Side of an agent logo, in points.
pub(super) const LOGO: f32 = 14.0;
/// What a logo takes in a line of text: itself and the gap after it.
pub(super) const LOGO_SPACE: f32 = LOGO + 5.0;

/// An agent logo rasterized at `side` physical pixels: white, so it is tinted when drawn and a
/// new theme needs no new texture. Made once per logo and pixel size.
fn logo_texture(ctx: &egui::Context, logo: Logo, side: usize) -> TextureHandle {
    let id = egui::Id::unique(("agent-logo", logo, side));
    if let Some(handle) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return handle;
    }
    let white = |a| Color32::from_white_alpha(a);
    let pixels = logo.coverage(side).into_iter().map(white).collect();
    let color = egui::ColorImage::new([side, side], pixels);
    let name = format!("logo-{logo:?}-{side}");
    let handle = ctx.load_texture(name, color, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
    handle
}

/// The physical pixels of a logo on this screen (HiDPI).
fn logo_pixels(ctx: &egui::Context) -> usize {
    (LOGO * ctx.pixels_per_point()).round().max(1.0) as usize
}

/// Draws an agent logo with its left edge at `left` (centered vertically on it), tinted.
pub(super) fn draw_logo(ui: &egui::Ui, logo: Logo, left: Pos2, color: Color32) {
    let ppp = ui.ctx().pixels_per_point();
    let side = logo_pixels(ui.ctx());
    let tex = logo_texture(ui.ctx(), logo, side);
    // On whole pixels, one texel per pixel: that keeps it sharp.
    let snap = |v: f32| (v * ppp).round() / ppp;
    let min = pos2(snap(left.x), snap(left.y - LOGO / 2.0));
    let rect = Rect::from_min_size(min, egui::Vec2::splat(side as f32 / ppp));
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().image(tex.id(), rect, uv, color);
}

/// An agent logo as a widget, for buttons and menus, in the text color.
pub(super) fn logo_image(ctx: &egui::Context, logo: Logo) -> egui::Image<'static> {
    let tex = logo_texture(ctx, logo, logo_pixels(ctx));
    let size = egui::Vec2::splat(LOGO);
    egui::Image::new(egui::load::SizedTexture::new(tex.id(), size)).tint(theme().fg)
}

/// A button that is only an icon. It lights up under the mouse.
pub(super) fn icon_button(ui: &egui::Ui, rect: Rect, id: egui::Id, icon: Icon) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    let lit = motion::hover(ui.ctx(), response.id, response.hovered());
    if lit > 0.0 {
        let fill = theme().hover().gamma_multiply(lit);
        ui.painter().rect_filled(rect, RADIUS - 1.0, fill);
    }
    let color = mix(theme().muted(), theme().fg, lit);
    draw_icon(ui, icon, rect.center(), color);
    response
}

/// A clickable row with the hover and selection colors of the sidebar.
pub(super) fn selectable_row(
    ui: &mut egui::Ui,
    height: f32,
    selected: bool,
) -> (Rect, egui::Response) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let lit = motion::hover(ui.ctx(), response.id, response.hovered());
    row_background(ui, rect, selected, lit);
    (rect, response)
}

/// El fondo de una fila elegida o bajo el puntero (`lit`: cuán encendida está, ver
/// `motion::hover`).
pub(super) fn row_background(ui: &egui::Ui, rect: Rect, selected: bool, lit: f32) {
    if selected {
        ui.painter().rect_filled(rect, RADIUS, theme().selection);
    } else if lit > 0.0 {
        let fill = theme().hover().gamma_multiply(lit);
        ui.painter().rect_filled(rect, RADIUS, fill);
    }
}

/// A button with an icon on the left and a label. It dims when disabled.
pub(super) fn icon_text_button(
    ui: &mut egui::Ui,
    icon: Icon,
    text: &str,
    enabled: bool,
) -> egui::Response {
    let font = medium(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), theme().fg);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 34.0, 24.0), Sense::click());
    let hovered = enabled && response.hovered();
    let lit = motion::hover(ui.ctx(), response.id, hovered);
    let color = if enabled {
        mix(theme().secondary(), theme().fg, lit)
    } else {
        theme().muted()
    };
    row_background(ui, rect, false, lit);
    draw_icon(ui, icon, pos2(rect.min.x + 12.0, rect.center().y), color);
    let text_rect = Rect::from_min_max(
        pos2(rect.min.x + 24.0, rect.min.y),
        pos2(rect.max.x - 6.0, rect.max.y),
    );
    label(ui.painter(), text_rect, text, font, color);
    response
}

/// A checkbox in Orion's style: a small box with a check when it is on.
pub(super) fn toggle(ui: &mut egui::Ui, text: &str, on: &mut bool) -> egui::Response {
    let font = medium(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), theme().fg);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 30.0, 22.0), Sense::click());
    let lit = motion::hover(ui.ctx(), response.id, response.hovered());
    row_background(ui, rect, false, lit);
    let box_rect =
        Rect::from_center_size(pos2(rect.min.x + 10.0, rect.center().y), vec2(15.0, 15.0));
    // La marca crece desde el centro del cuadro mientras se llena.
    let filled = motion::hover(ui.ctx(), response.id.with("marca"), *on);
    if filled < 1.0 {
        let stroke = egui::Stroke::new(1.0, theme().line());
        ui.painter()
            .rect_stroke(box_rect, 4.0, stroke, egui::StrokeKind::Inside);
    }
    if filled > 0.0 {
        let fill = theme().accent().gamma_multiply(filled);
        ui.painter().rect_filled(box_rect, 4.0, fill);
        let check = theme().bg.gamma_multiply(filled);
        let size = 13.0 * (0.6 + 0.4 * filled);
        draw_icon_size(ui, Icon::Check, box_rect.center(), check, size);
    }
    let text_rect = Rect::from_min_max(
        pos2(rect.min.x + 24.0, rect.min.y),
        pos2(rect.max.x - 4.0, rect.max.y),
    );
    let color = mix(theme().secondary(), theme().fg, lit);
    label(ui.painter(), text_rect, text, font, color);
    if response.clicked() {
        *on = !*on;
    }
    response
}

/// The header of a panel section: icon, title, count in gray and a chevron. `open` is how
/// open it is (see `motion::openness`). Returns true if it was clicked (the caller flips its state).
pub(super) fn section_header(
    ui: &mut egui::Ui,
    icon: Icon,
    title: &str,
    count: usize,
    open: f32,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let lit = motion::hover(ui.ctx(), response.id, response.hovered());
    row_background(ui, rect, false, lit);
    let color = mix(theme().secondary(), theme().fg, lit);
    draw_icon(ui, icon, pos2(rect.min.x + 14.0, rect.center().y), color);
    let text_rect = Rect::from_min_max(
        pos2(rect.min.x + 28.0, rect.min.y),
        pos2(rect.max.x - 28.0, rect.max.y),
    );
    let used = label(ui.painter(), text_rect, title, medium(12.5), color);
    let count_rect = Rect::from_min_max(
        pos2(text_rect.min.x + used + 6.0, rect.min.y),
        pos2(rect.max.x - 24.0, rect.max.y),
    );
    label(
        ui.painter(),
        count_rect,
        format!("({count})"),
        FontId::proportional(11.5),
        theme().muted(),
    );
    let at = pos2(rect.max.x - 14.0, rect.center().y);
    motion::chevron(ui, at, theme().muted(), 16.0, open);
    response.clicked()
}

/// Search field with the magnifier inside, like the one in Configuración.
pub(super) fn search_field(
    ui: &mut egui::Ui,
    filter: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    let height = 28.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let stroke = egui::Stroke::new(1.0, theme().line());
    ui.painter().rect(
        rect,
        RADIUS,
        theme().hover(),
        stroke,
        egui::StrokeKind::Inside,
    );
    draw_icon(
        ui,
        Icon::Search,
        pos2(rect.min.x + 14.0, rect.center().y),
        theme().muted(),
    );
    let edit = Rect::from_min_max(
        pos2(rect.min.x + 28.0, rect.min.y),
        rect.max - vec2(6.0, 0.0),
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(edit));
    child.add(
        egui::TextEdit::singleline(filter)
            .hint_text(hint)
            .frame(egui::Frame::NONE)
            .desired_width(f32::INFINITY),
    )
}

/// The parts of `rect` that `hole` does not cover, as up to four rectangles.
fn subtract(rect: Rect, hole: Rect) -> Vec<Rect> {
    let hole = hole.intersect(rect);
    if !hole.is_positive() {
        return vec![rect];
    }
    let pieces = [
        Rect::from_min_max(rect.min, pos2(rect.max.x, hole.min.y)),
        Rect::from_min_max(pos2(rect.min.x, hole.max.y), rect.max),
        Rect::from_min_max(pos2(rect.min.x, hole.min.y), hole.left_bottom()),
        Rect::from_min_max(hole.right_top(), pos2(rect.max.x, hole.max.y)),
    ];
    pieces.into_iter().filter(Rect::is_positive).collect()
}

/// Fills `area` with `color`, except the `holes`, which have rounded corners.
///
/// Painting the whole area and the holes' content on top would be simpler, but with a
/// see-through window (Mica, acrylic) the two layers would add up and look darker.
pub(super) fn paint_around(
    painter: &Painter,
    area: Rect,
    holes: impl IntoIterator<Item = Rect>,
    radius: f32,
    color: Color32,
) {
    let mut mesh = egui::Mesh::default();
    let mut pieces = vec![area];
    for hole in holes {
        pieces = pieces.iter().flat_map(|p| subtract(*p, hole)).collect();
        // Each corner: the bit of the hole's square corner that is outside its rounded one.
        for (corner, inward) in [
            (hole.left_top(), vec2(1.0, 1.0)),
            (hole.right_top(), vec2(-1.0, 1.0)),
            (hole.right_bottom(), vec2(-1.0, -1.0)),
            (hole.left_bottom(), vec2(1.0, -1.0)),
        ] {
            const STEPS: u32 = 8;
            let first = mesh.vertices.len() as u32;
            let center = corner + inward * radius;
            mesh.colored_vertex(corner, color);
            for step in 0..=STEPS {
                let angle = step as f32 / STEPS as f32 * std::f32::consts::FRAC_PI_2;
                let arc = vec2(-inward.x * angle.sin(), -inward.y * angle.cos()) * radius;
                mesh.colored_vertex(center + arc, color);
            }
            for step in 1..=STEPS {
                mesh.add_triangle(first, first + step, first + step + 1);
            }
        }
    }
    for piece in pieces {
        mesh.add_colored_rect(piece, color);
    }
    painter.add(mesh);
}

/// One line of text, left-aligned and vertically centered in `rect`. Text that does not fit
/// ends in "…". Returns the width it used.
pub(super) fn label(
    painter: &Painter,
    rect: Rect,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
) -> f32 {
    // Sin lugar ni para una letra no se dibuja nada: un «…» solo, fuera de su espacio, se
    // vería como un desborde.
    if rect.width() < font.size {
        return 0.0;
    }
    let mut job = LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = TextWrapping::truncate_at_width(rect.width());
    let galley = painter.layout_job(job);
    let width = galley.size().x;
    let pos = pos2(rect.min.x, rect.center().y - galley.size().y / 2.0);
    painter.galley(pos, galley, color);
    width
}

/// Cuánto brilla un punto del texto cuando el destello va por `head`: 1 justo en la cabeza y 0
/// a partir de `width` de distancia. `x` y `head` van de 0 (primera letra) a 1 (última).
fn glow_at(x: f32, head: f32, width: f32) -> f32 {
    let distance = ((x - head) / width).abs();
    if distance >= 1.0 {
        0.0
    } else {
        // Al cuadrado: el brillo cae rápido y la banda se ve como un reflejo, no como un degradado.
        (1.0 - distance) * (1.0 - distance)
    }
}

/// Dónde va el destello en este instante: entra por la izquierda en 0, sale por la derecha en 1
/// y vuelve a empezar cada `secs`.
pub(super) fn sweep(time: f64, secs: f32) -> f32 {
    (time / f64::from(secs.max(0.001))).rem_euclid(1.0) as f32
}

/// Ancho de la banda de luz, en partes del texto.
const BAND: f32 = 0.22;

/// Lo mismo que `label`, pero con un destello que recorre el texto: así se ve, sin leerlo, que
/// eso sigue en marcha. `phase` sale de `sweep`, y cada letra se pinta entre `color` y `glow`
/// según lo cerca que le pase el destello. Devuelve el ancho que usó.
/// ponytail: una sección de texto por letra, así que es para una línea (un título, un resumen),
/// no para párrafos; para texto largo haría falta un shader.
pub(super) fn shimmer(
    painter: &Painter,
    rect: Rect,
    text: &str,
    font: FontId,
    color: Color32,
    glow: Color32,
    phase: f32,
) -> f32 {
    let mut job = shimmer_job(text, font, color, glow, phase);
    job.wrap = TextWrapping::truncate_at_width(rect.width().max(0.0));
    let galley = painter.layout_job(job);
    let width = galley.size().x;
    let pos = pos2(rect.min.x, rect.center().y - galley.size().y / 2.0);
    painter.galley(pos, galley, color);
    width
}

/// El destello de `shimmer` como texto de egui, para cuando el hueco lo reparte el layout
/// (una tarjeta del orquestador) y no hay un rect de antemano.
pub(super) fn shimmer_job(
    text: &str,
    font: FontId,
    color: Color32,
    glow: Color32,
    phase: f32,
) -> LayoutJob {
    // El destello entra antes de la primera letra y sale después de la última: no aparece de golpe.
    let head = phase * (1.0 + 2.0 * BAND) - BAND;
    let letters: Vec<char> = text.chars().collect();
    let last = letters.len().saturating_sub(1).max(1) as f32;
    let mut job = LayoutJob::default();
    for (i, letter) in letters.iter().enumerate() {
        let lit = glow_at(i as f32 / last, head, BAND);
        job.append(
            &letter.to_string(),
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: color.lerp_to_gamma(glow, lit),
                ..Default::default()
            },
        );
    }
    job
}

/// Cuánto lleva algo corriendo, en la unidad más grande: "12 s", "3 min", "1 h 5 min".
pub(super) fn elapsed(d: std::time::Duration) -> String {
    let secs = d.as_secs();
    match (secs / 3600, secs / 60 % 60) {
        (0, 0) => tf("{n} s", &[("n", &secs.to_string())]),
        (0, m) => tf("{n} min", &[("n", &m.to_string())]),
        (h, 0) => tf("{n} h", &[("n", &h.to_string())]),
        (h, m) => tf(
            "{h} h {m} min",
            &[("h", &h.to_string()), ("m", &m.to_string())],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glow_peaks_where_the_sweep_is_and_dies_away() {
        assert_eq!(glow_at(0.5, 0.5, 0.2), 1.0); // justo debajo
        assert_eq!(glow_at(0.0, 0.5, 0.2), 0.0); // fuera de la banda
        assert!(glow_at(0.55, 0.5, 0.2) > glow_at(0.6, 0.5, 0.2)); // cae con la distancia
    }

    #[test]
    fn the_sweep_goes_round_once_per_turn() {
        assert_eq!(sweep(0.0, 2.0), 0.0);
        assert_eq!(sweep(1.0, 2.0), 0.5);
        assert_eq!(sweep(2.0, 2.0), 0.0); // vuelve a empezar
        assert_eq!(sweep(4.5, 2.0), 0.25);
    }

    #[test]
    fn the_shimmer_lights_part_of_the_line_and_moves() {
        let job = |phase| {
            let font = FontId::proportional(12.0);
            let job = shimmer_job("abcdefghij", font, Color32::BLACK, Color32::WHITE, phase);
            let colors: Vec<Color32> = job.sections.iter().map(|s| s.format.color).collect();
            colors
        };
        let lit = job(0.5);
        // Una sección por letra, salvo que egui junte las vecinas del mismo color.
        assert!((2..=10).contains(&lit.len()), "{} secciones", lit.len());
        assert!(
            lit.iter().any(|&c| c != Color32::BLACK),
            "algo tiene que brillar"
        );
        assert!(lit.contains(&Color32::BLACK), "y algo que no");
        assert_ne!(lit, job(0.1), "el destello se mueve con la fase");
    }

    #[test]
    fn elapsed_time_reads_in_the_biggest_units() {
        let secs = std::time::Duration::from_secs;
        assert_eq!(elapsed(secs(9)), "9 s");
        assert_eq!(elapsed(secs(90)), "1 min");
        assert_eq!(elapsed(secs(3600)), "1 h");
        assert_eq!(elapsed(secs(3900)), "1 h 5 min");
    }

    #[test]
    fn subtracting_a_hole_leaves_the_rest() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0));
        let area = |pieces: &[Rect]| pieces.iter().map(|r| r.area()).sum::<f32>();
        // A hole in the middle leaves four pieces around it.
        let hole = Rect::from_min_max(pos2(2.0, 2.0), pos2(6.0, 5.0));
        let pieces = subtract(rect, hole);
        assert_eq!(pieces.len(), 4);
        assert_eq!(area(&pieces), 100.0 - 12.0);
        assert!(pieces.iter().all(|p| !p.intersects(hole.shrink(0.1))));
        // A hole on an edge leaves fewer; one outside leaves the rectangle as it was.
        let corner = Rect::from_min_max(pos2(0.0, 0.0), pos2(4.0, 10.0));
        assert_eq!(subtract(rect, corner).len(), 1);
        assert_eq!(subtract(rect, rect.translate(vec2(20.0, 0.0))), [rect]);
        assert!(subtract(rect, rect).is_empty());
    }

    #[test]
    fn every_tabler_png_loads() {
        for icon in [
            Icon::Gear,
            Icon::Palette,
            Icon::Sidebar,
            Icon::Split,
            Icon::Theme,
            Icon::Plus,
            Icon::Chevron,
            Icon::Close,
            Icon::Search,
            Icon::Appearance,
            Icon::Colors,
            Icon::Font,
            Icon::Terminal,
            Icon::Advanced,
            Icon::ChevronRight,
            Icon::GitBranch,
            Icon::GitCommit,
            Icon::GitMerge,
            Icon::GitPullRequest,
            Icon::GitCherryPick,
            Icon::ArrowBarToDown,
            Icon::ArrowBarUp,
            Icon::Refresh,
            Icon::Archive,
            Icon::PackageExport,
            Icon::Tag,
            Icon::Folder,
            Icon::Cloud,
            Icon::Check,
            Icon::Copy,
            Icon::Trash,
            Icon::AlertTriangle,
            Icon::ArrowBackUp,
            Icon::FilePlus,
            Icon::FileMinus,
            Icon::FileDiff,
            Icon::ExternalLink,
            Icon::ChartBar,
            Icon::Sitemap,
            Icon::Robot,
            Icon::Sparkles,
            Icon::GraphNodes,
            Icon::Photo,
            Icon::FileCode,
            Icon::FileText,
            Icon::Link,
            Icon::ArrowUp,
        ] {
            let image = image::load_from_memory(icon.png()).expect("png");
            assert_eq!(image.width(), 48);
            assert_eq!(image.height(), 48);
        }
    }
}
