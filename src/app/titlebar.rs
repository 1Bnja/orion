//! La barra de título. Orion dibuja la suya en vez de la del sistema, al estilo de Claude Code,
//! Zed o VS Code: a la izquierda el botón de la barra lateral (en Mac, justo después de los tres
//! círculos) y dónde estás (la carpeta del panel enfocado y su rama de git); a la derecha, solo
//! las acciones de todos los días. El nombre de la app no va: ya lo dice el Dock.
//! En Windows también dibuja minimizar / maximizar / cerrar. En Mac los círculos son los nativos:
//! la barra solo les deja lugar a la izquierda.
//! Arrastrar la barra mueve la ventana; doble clic la maximiza.

use super::chrome::{Icon, icon_button, medium, paint_icon};
use super::{Action, Content, MAC, Orion};
use crate::colors::{surface, theme};
use crate::i18n::t;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Color32, CursorIcon, FontId, Pos2, Rect, ResizeDirection, Sense, Stroke, ViewportCommand,
    vec2,
};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

const HEIGHT: f32 = 34.0;
/// Width of each window button (like the ones in Windows 11).
const WINDOW_BUTTON: f32 = 46.0;
/// Mac: room on the left for the native circles.
const LIGHTS_WIDTH: f32 = 72.0;
const BUTTON: egui::Vec2 = vec2(28.0, 24.0);
const BUTTON_GAP: f32 = 2.0;
/// Cada cuánto se vuelve a mirar la rama de la carpeta (un `git checkout` en la shell la cambia).
const BRANCH_REFRESH: f64 = 2.0;

/// The folder as (parents, name), with the home folder written as "~":
/// "/home/ana/code/orion" is ("~/code/", "orion").
fn breadcrumb(cwd: &Path, home: Option<&Path>) -> (String, String) {
    let text = match home.and_then(|home| cwd.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~{MAIN_SEPARATOR}{}", rest.display()),
        None => cwd.display().to_string(),
    };
    match text.rfind(MAIN_SEPARATOR) {
        Some(i) if i + 1 < text.len() => (text[..=i].to_string(), text[i + 1..].to_string()),
        _ => (String::new(), text),
    }
}

/// `parents` without its first folder, with "…" in its place: "~/code/rust/" becomes
/// "…/rust/". None when there is nothing left to drop.
fn drop_first(parents: &str) -> Option<String> {
    // "~" and "…" both stand for a folder already dropped; skip them the same way.
    let rest = parents
        .strip_prefix('…')
        .or_else(|| parents.strip_prefix('~'))
        .unwrap_or(parents);
    let rest = rest.trim_start_matches(MAIN_SEPARATOR);
    let cut = rest.find(MAIN_SEPARATOR)?;
    Some(format!("…{MAIN_SEPARATOR}{}", &rest[cut + 1..]))
}

fn home() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from)
}

/// Lo que dice `HEAD`: el nombre de la rama, o el commit corto si está suelto.
fn parse_head(head: &str) -> Option<String> {
    let head = head.trim();
    match head.strip_prefix("ref:") {
        Some(reference) => {
            let reference = reference.trim();
            let name = reference.strip_prefix("refs/heads/").unwrap_or(reference);
            (!name.is_empty()).then(|| name.to_string())
        }
        None => (head.len() >= 7 && head.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| head[..7].to_string()),
    }
}

/// La rama del repo que contiene `dir`, leyendo `.git/HEAD` directamente: lanzar `git` en cada
/// frame sería caro, y esto es leer un archivo. En un worktree `.git` es un archivo que dice
/// dónde está su carpeta (`gitdir: …`).
fn head_branch(dir: &Path) -> Option<String> {
    for folder in dir.ancestors() {
        let git = folder.join(".git");
        let git_dir = if git.is_dir() {
            git
        } else if git.is_file() {
            let text = std::fs::read_to_string(&git).ok()?;
            let target = text.trim().strip_prefix("gitdir:")?.trim();
            folder.join(target)
        } else {
            continue;
        };
        return parse_head(&std::fs::read_to_string(git_dir.join("HEAD")).ok()?);
    }
    None
}

/// `head_branch` guardada unos segundos por carpeta, para no tocar el disco en cada frame.
fn cached_branch(ctx: &egui::Context, dir: &Path) -> Option<String> {
    let id = egui::Id::unique(("rama-de-la-barra", dir));
    let now = ctx.input(|i| i.time);
    if let Some((when, branch)) = ctx.data(|d| d.get_temp::<(f64, Option<String>)>(id))
        && now - when < BRANCH_REFRESH
    {
        return branch;
    }
    let branch = head_branch(dir);
    ctx.data_mut(|d| d.insert_temp(id, (now, branch.clone())));
    branch
}

/// Dónde está el panel enfocado: su carpeta (como `(padres, nombre)`), la carpeta en sí para
/// buscar su rama y la rama del worktree si la pestaña tiene uno.
struct Location {
    parents: String,
    name: String,
    dir: Option<PathBuf>,
    branch: Option<String>,
}

impl Orion {
    pub(super) fn title_bar(&self, ui: &mut egui::Ui) -> Option<Action> {
        let mut action = None;
        let frame = egui::Frame::new().fill(surface(theme().sidebar()));
        egui::Panel::top("barra")
            .exact_size(HEIGHT)
            .show_separator_line(false)
            .frame(frame)
            .show(ui, |ui| {
                let bar = ui.max_rect();
                let ctx = ui.ctx().clone();
                // The draggable background goes first: the buttons sit on top and take their clicks.
                let drag = ui.interact(
                    bar,
                    ui.scope_id().with("arrastrar"),
                    Sense::click_and_drag(),
                );
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                if drag.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if drag.double_clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }
                let mid = bar.center().y;

                // Izquierda: la barra lateral, donde la buscan los que vienen de otros editores.
                let left = bar.min.x + if MAC { LIGHTS_WIDTH + 4.0 } else { 8.0 };
                let toggle = Rect::from_min_size(Pos2::new(left, mid - BUTTON.y / 2.0), BUTTON);
                let tip = if self.sidebar_hidden {
                    format!(
                        "{}{}",
                        t("Mostrar la barra lateral"),
                        keys!("   ", "+B", "")
                    )
                } else {
                    format!(
                        "{}{}",
                        t("Ocultar la barra lateral"),
                        keys!("   ", "+B", "")
                    )
                };
                let button = icon_button(ui, toggle, ui.scope_id().with("lateral"), Icon::Sidebar);
                if button.on_hover_text(tip).clicked() {
                    action = Some(Action::ToggleSidebar);
                }

                // Derecha: lo de todos los días (antes de los botones de la ventana en Windows).
                // La paleta no va: es un atajo, y lo que no está acá se busca ahí.
                let mut buttons = vec![(
                    Icon::Plus,
                    format!("{}{}", t("Nueva pestaña"), keys!("   ", "+Shift+T", "")),
                    Action::NewTab(None),
                )];
                // Dividir solo tiene sentido con una terminal enfocada y lugar en la vista.
                if self
                    .tabs
                    .get(self.active)
                    .and_then(|t| t.focused())
                    .is_some()
                    && !self.view_full()
                {
                    buttons.push((
                        Icon::Split,
                        t("Dividir: a la derecha o hacia abajo, según el espacio\n\
                           Clic derecho para elegir el lado")
                        .to_string(),
                        Action::SplitAuto,
                    ));
                }
                buttons.push((
                    Icon::Gear,
                    format!("{}{}", t("Configuración"), keys!("   ", "+,", "")),
                    Action::OpenSettings,
                ));
                let right = bar.max.x - if MAC { 8.0 } else { 3.0 * WINDOW_BUTTON + 6.0 };
                let buttons_left = right - buttons.len() as f32 * (BUTTON.x + BUTTON_GAP);
                let mut x = buttons_left;
                for (icon, tip, act) in buttons {
                    let rect = Rect::from_min_size(Pos2::new(x, mid - BUTTON.y / 2.0), BUTTON);
                    let button = icon_button(ui, rect, ui.scope_id().with(&tip), icon);
                    // Clic derecho en Dividir: elegir el lado.
                    if matches!(act, Action::SplitAuto) {
                        button.context_menu(|ui| {
                            for (text, right) in [
                                (
                                    format!(
                                        "{}{}",
                                        t("Dividir a la derecha"),
                                        keys!("   ", "+Shift+D", "")
                                    ),
                                    true,
                                ),
                                (
                                    format!(
                                        "{}{}",
                                        t("Dividir hacia abajo"),
                                        keys!("   ", "+Shift+E", "")
                                    ),
                                    false,
                                ),
                            ] {
                                if ui.button(text).clicked() {
                                    action = Some(Action::Split(right));
                                }
                            }
                        });
                    }
                    if button.on_hover_text(tip).clicked() {
                        action = Some(act);
                    }
                    x += BUTTON.x + BUTTON_GAP;
                }

                let space =
                    Rect::from_x_y_ranges(toggle.max.x + 10.0..=buttons_left - 16.0, bar.y_range());
                if let Some(location) = self.location() {
                    draw_location(ui, space, location);
                }

                if !MAC {
                    windows_buttons(ui, bar, maximized);
                }
            });
        action
    }

    /// La carpeta del panel enfocado o, si la shell no la dijo, el título del panel. None sin
    /// pestañas (en el inicio no hay nada que ubicar).
    fn location(&self) -> Option<Location> {
        let tab = self.tabs.get(self.active)?;
        let dir = match &tab.content {
            Content::FileGraph(fg) => Some(fg.root().to_path_buf()),
            _ => {
                let session = tab.focused()?;
                if session.cwd.is_none() {
                    return Some(Location {
                        parents: String::new(),
                        name: session.title(),
                        dir: None,
                        branch: tab.branch.clone(),
                    });
                }
                session.cwd.clone()
            }
        }?;
        let (parents, name) = breadcrumb(&dir, home().as_deref());
        Some(Location {
            parents,
            name,
            dir: Some(dir),
            branch: tab.branch.clone(),
        })
    }
}

/// La ubicación, alineada a la izquierda de `space`: las carpetas de arriba en un color
/// tenue, la última en el del texto y, si es un repo, su rama con el ícono de rama, también
/// tenue. Si no entra se acortan las carpetas desde la izquierda y, en último caso, se quita
/// la rama.
fn draw_location(ui: &egui::Ui, space: Rect, location: Location) {
    let Location {
        mut parents,
        name,
        dir,
        branch,
    } = location;
    let branch = branch.or_else(|| cached_branch(ui.ctx(), dir.as_deref()?));
    let font = FontId::proportional(12.5);
    let layout = |parents: &str| {
        let mut job = LayoutJob::default();
        job.append(
            parents,
            0.0,
            TextFormat::simple(font.clone(), theme().muted()),
        );
        job.append(&name, 0.0, TextFormat::simple(medium(12.5), theme().fg));
        ui.painter().layout_job(job)
    };
    const ICON: f32 = 14.0;
    const BRANCH_GAP: f32 = 14.0;
    let branch = branch.map(|b| {
        ui.painter()
            .layout_no_wrap(b, font.clone(), theme().muted())
    });
    let branch_w = |b: &Option<std::sync::Arc<egui::Galley>>| {
        b.as_ref()
            .map_or(0.0, |g| BRANCH_GAP + ICON + 4.0 + g.size().x)
    };
    let mut galley = layout(&parents);
    while galley.size().x + branch_w(&branch) > space.width()
        && let Some(shorter) = drop_first(&parents)
    {
        parents = shorter;
        galley = layout(&parents);
    }
    let fits = galley.size().x + branch_w(&branch) <= space.width();
    let branch = branch.filter(|_| fits);

    let painter = ui.painter().with_clip_rect(space);
    let y = space.center().y;
    let end = space.min.x + galley.size().x;
    painter.galley(
        Pos2::new(space.min.x, y - galley.size().y / 2.0),
        galley,
        theme().fg,
    );
    if let Some(branch) = branch {
        let icon = Pos2::new(end + BRANCH_GAP + ICON / 2.0, y);
        paint_icon(&painter, Icon::GitBranch, icon, theme().muted(), ICON);
        let x = end + BRANCH_GAP + ICON + 4.0;
        painter.galley(
            Pos2::new(x, y - branch.size().y / 2.0),
            branch,
            theme().muted(),
        );
    }
}

/// Windows: minimize, maximize and close on the right, drawn with lines (sharp at any scale).
fn windows_buttons(ui: &egui::Ui, bar: Rect, maximized: bool) {
    let ctx = ui.ctx();
    let stroke = |hovered: bool| {
        let color = if hovered {
            theme().fg
        } else {
            theme().secondary()
        };
        Stroke::new(1.0, color)
    };
    let window_button = |ui: &egui::Ui, i: f32, id: &str| {
        let r = Rect::from_min_size(
            Pos2::new(bar.max.x - (3.0 - i) * WINDOW_BUTTON, bar.min.y),
            vec2(WINDOW_BUTTON, HEIGHT),
        );
        (r, ui.interact(r, ui.scope_id().with(id), Sense::click()))
    };
    let (r, minimize) = window_button(ui, 0.0, "minimizar");
    if minimize.hovered() {
        ui.painter().rect_filled(r, 0.0, theme().hover());
    }
    ui.painter().hline(
        r.center().x - 5.0..=r.center().x + 5.0,
        r.center().y,
        stroke(minimize.hovered()),
    );
    if minimize.clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }

    let (r, maximize) = window_button(ui, 1.0, "maximizar");
    if maximize.hovered() {
        ui.painter().rect_filled(r, 0.0, theme().hover());
    }
    let square = Rect::from_center_size(r.center(), vec2(10.0, 10.0));
    if maximized {
        // Restore: two overlapping squares.
        ui.painter().rect_stroke(
            square.translate(vec2(2.0, -2.0)),
            1.0,
            stroke(maximize.hovered()),
            egui::StrokeKind::Inside,
        );
        ui.painter().rect_filled(
            square.translate(vec2(-1.0, 1.0)),
            1.0,
            surface(theme().sidebar()),
        );
        ui.painter().rect_stroke(
            square.translate(vec2(-1.0, 1.0)),
            1.0,
            stroke(maximize.hovered()),
            egui::StrokeKind::Inside,
        );
    } else {
        ui.painter().rect_stroke(
            square,
            1.0,
            stroke(maximize.hovered()),
            egui::StrokeKind::Inside,
        );
    }
    let tip = if maximized {
        t("Restaurar")
    } else {
        t("Maximizar")
    };
    if maximize.on_hover_text(tip).clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }

    let (r, close) = window_button(ui, 2.0, "cerrar");
    let red = Color32::from_rgb(0xc4, 0x2b, 0x1c); // the close red of Windows 11
    if close.hovered() {
        ui.painter().rect_filled(r, 0.0, red);
    }
    let x_stroke = Stroke::new(
        1.0,
        if close.hovered() {
            Color32::WHITE
        } else {
            theme().secondary()
        },
    );
    let c = r.center();
    ui.painter()
        .line_segment([c - vec2(5.0, 5.0), c + vec2(5.0, 5.0)], x_stroke);
    ui.painter()
        .line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], x_stroke);
    if close.clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
}

/// Grosor de la zona de redimensión en cada borde, en puntos.
const EDGE: f32 = 5.0;
/// Lado de la zona de cada esquina: más grande que el borde, para acertarle sin puntería.
const CORNER: f32 = 12.0;

/// Las zonas de redimensión de una ventana, esquinas primero (ganan donde se solapan con los bordes).
fn resize_zones(window: Rect) -> [(ResizeDirection, Rect); 8] {
    use ResizeDirection::*;
    let (min, max) = (window.min, window.max);
    let corner = |x: f32, y: f32| Rect::from_min_size(Pos2::new(x, y), vec2(CORNER, CORNER));
    [
        (NorthWest, corner(min.x, min.y)),
        (NorthEast, corner(max.x - CORNER, min.y)),
        (SouthWest, corner(min.x, max.y - CORNER)),
        (SouthEast, corner(max.x - CORNER, max.y - CORNER)),
        (
            North,
            Rect::from_min_max(min, Pos2::new(max.x, min.y + EDGE)),
        ),
        (
            South,
            Rect::from_min_max(Pos2::new(min.x, max.y - EDGE), max),
        ),
        (
            West,
            Rect::from_min_max(min, Pos2::new(min.x + EDGE, max.y)),
        ),
        (
            East,
            Rect::from_min_max(Pos2::new(max.x - EDGE, min.y), max),
        ),
    ]
}

/// Qué lado o esquina de `window` se redimensiona desde `pos`, si el puntero está en el borde.
fn resize_direction(window: Rect, pos: Pos2) -> Option<ResizeDirection> {
    resize_zones(window)
        .into_iter()
        .find(|(_, zone)| zone.contains(pos))
        .map(|(direction, _)| direction)
}

fn resize_cursor(direction: ResizeDirection) -> CursorIcon {
    use ResizeDirection::*;
    match direction {
        North | South => CursorIcon::ResizeVertical,
        East | West => CursorIcon::ResizeHorizontal,
        NorthWest | SouthEast => CursorIcon::ResizeNwSe,
        NorthEast | SouthWest => CursorIcon::ResizeNeSw,
    }
}

/// Redimensionar con el mouse desde los cuatro bordes y las cuatro esquinas. Sin la barra del
/// sistema (`with_decorations(false)`) winit no da zonas de redimensión en todos los lados, así que
/// las ponemos nosotros: ocho áreas encima de todo (por eso ganan sobre la terminal y el sidebar)
/// que al presionar piden al sistema empezar el redimensionado. En Mac la ventana conserva sus
/// bordes nativos y no hace falta.
/// ponytail: las zonas comen 5 px del borde de la terminal y del sidebar (12 px en las esquinas).
pub(super) fn resize_borders(ctx: &egui::Context) {
    let (maximized, fullscreen) = ctx.input(|i| {
        let v = i.viewport();
        (v.maximized.unwrap_or(false), v.fullscreen.unwrap_or(false))
    });
    if MAC || maximized || fullscreen {
        return;
    }
    // El cursor sale de la posición del puntero, también mientras se arrastra.
    let pointer = ctx.input(|i| i.pointer.latest_pos());
    if let Some(direction) = pointer.and_then(|pos| resize_direction(ctx.content_rect(), pos)) {
        ctx.set_cursor_icon(resize_cursor(direction));
    }
    for (direction, zone) in resize_zones(ctx.content_rect()) {
        let response = egui::Area::new(egui::Id::unique(("redimensionar", direction as u8)))
            .order(egui::Order::Debug)
            .fixed_pos(zone.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.allocate_exact_size(zone.size(), Sense::click_and_drag())
                    .1
            })
            .inner;
        if response.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path written with "/" in the form of this system.
    fn native(path: &str) -> String {
        path.replace('/', std::path::MAIN_SEPARATOR_STR)
    }

    #[test]
    fn breadcrumb_splits_the_folder_and_shortens_home() {
        let home = PathBuf::from(native("/home/ana"));
        let crumb = |path: &str| breadcrumb(Path::new(&native(path)), Some(&home));
        assert_eq!(
            crumb("/home/ana/code/orion"),
            (native("~/code/"), "orion".to_string())
        );
        assert_eq!(crumb("/home/ana"), (String::new(), "~".to_string()));
        assert_eq!(crumb("/usr/local"), (native("/usr/"), "local".to_string()));
        // Another user's folder only starts the same: it is not inside home.
        assert_eq!(crumb("/home/anabel"), (native("/home/"), "anabel".into()));
        let root = breadcrumb(Path::new(&native("/")), None);
        assert_eq!(root, (String::new(), native("/")));
    }

    #[test]
    fn long_paths_lose_folders_from_the_left() {
        let step = |parents: &str| drop_first(&native(parents));
        assert_eq!(step("~/code/rust/"), Some(native("…/rust/")));
        assert_eq!(step("/usr/local/"), Some(native("…/local/")));
        assert_eq!(step("…/rust/"), Some(native("…/")));
        assert_eq!(step("…/"), None);
        assert_eq!(step(""), None);
    }

    #[test]
    fn head_dice_la_rama_o_el_commit_corto() {
        assert_eq!(parse_head("ref: refs/heads/main\n"), Some("main".into()));
        assert_eq!(
            parse_head("ref: refs/heads/feat/inicio"),
            Some("feat/inicio".into())
        );
        assert_eq!(
            parse_head("d130983eb2b80573049f8a5619fd858c59f79b37\n"),
            Some("d130983".into())
        );
        assert_eq!(parse_head(""), None);
        assert_eq!(parse_head("ref: "), None);
    }

    #[test]
    fn la_rama_se_lee_tambien_desde_una_subcarpeta_y_un_worktree() {
        let root = std::env::temp_dir().join(format!("orion-barra-{}", std::process::id()));
        let repo = root.join("repo");
        let deep = repo.join("src").join("app");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(repo.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(head_branch(&deep), Some("main".into()));

        // Un worktree: `.git` es un archivo que apunta a su carpeta dentro del repo.
        let meta = repo.join(".git").join("worktrees").join("otra");
        std::fs::create_dir_all(&meta).unwrap();
        std::fs::write(meta.join("HEAD"), "ref: refs/heads/orion/otra-1\n").unwrap();
        let tree = root.join("otra");
        std::fs::create_dir_all(&tree).unwrap();
        std::fs::write(tree.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
        assert_eq!(head_branch(&tree), Some("orion/otra-1".into()));

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn el_borde_y_las_esquinas_dicen_hacia_donde_redimensionar() {
        use ResizeDirection::*;
        let window = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        let at = |x: f32, y: f32| resize_direction(window, Pos2::new(x, y));
        assert_eq!(at(1.0, 1.0), Some(NorthWest));
        assert_eq!(at(799.0, 1.0), Some(NorthEast));
        assert_eq!(at(1.0, 599.0), Some(SouthWest));
        assert_eq!(at(799.0, 599.0), Some(SouthEast));
        assert_eq!(at(400.0, 1.0), Some(North));
        assert_eq!(at(400.0, 599.0), Some(South));
        assert_eq!(at(1.0, 300.0), Some(West));
        assert_eq!(at(799.0, 300.0), Some(East));
        // La esquina es más generosa que el borde.
        assert_eq!(at(10.0, 599.0), Some(SouthWest));
        assert_eq!(at(400.0, 590.0), None);
        assert_eq!(at(400.0, 300.0), None);
        assert_eq!(at(-5.0, 300.0), None);
    }

    #[test]
    fn cada_direccion_tiene_su_cursor() {
        use ResizeDirection::*;
        assert_eq!(resize_cursor(SouthEast), CursorIcon::ResizeNwSe);
        assert_eq!(resize_cursor(SouthWest), CursorIcon::ResizeNeSw);
        assert_eq!(resize_cursor(North), CursorIcon::ResizeVertical);
        assert_eq!(resize_cursor(West), CursorIcon::ResizeHorizontal);
    }
}
