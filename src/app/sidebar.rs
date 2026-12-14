//! The tab sidebar: the "new tab" button, one row per tab (grouped by repo), the saved projects
//! and the version at the bottom. Its right edge can be dragged to make it wider or narrower.
//!
//! Cada proyecto (repo) se lee como un bloque: su nombre, más grande, con la carpeta y, a la
//! derecha, su grafo de git, su orquestador y el «+»; debajo, con sangría y una línea tenue a la
//! izquierda que abarca todo el bloque, tres espacios reservados siempre en el mismo orden: Grafo
//! de dependencias (la pestaña, o una fila atenuada que la abre), Grafo de git y Orquestador
//! (estos dos solo si se abrieron, desde el encabezado). Después las terminales del repo y, bajo
//! «Agentes», las pestañas de agentes, cada una con sus hijas. El
//! orden de las filas es el de `Orion::tab_order` (`grouped_order`), así los atajos ⌘1… y
//! Ctrl+Tab siguen lo que se ve. «Guardados» va aparte, más abajo, y se esconde con su flecha.

use super::agentbar;
use super::chrome::{
    self, Icon, LOGO, LOGO_SPACE, RADIUS, draw_icon, draw_icon_size, draw_logo, icon_button, label,
    logo_image, medium,
};
use super::orchestrate::Orchestrators;
use super::{
    Action, Content, MAC, Orion, Slot, Tab, TabDrag, custom_name, default_shell, folder_name,
    plain_title, render, row_title, tab_label,
};
use crate::blocks::Status;
use crate::colors::{surface, theme};
use crate::i18n::{t, tf};
use crate::pty::{SHELLS, installed_shells};
use crate::update::{self, State as UpdateState};
use crate::usage::{self, LimitLevel};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, pos2, vec2};
use std::path::Path;

/// A tab row has two lines: the name and a detail.
const TAB_ROW: f32 = 42.0;
/// La fila de un agente tiene tres: quién es, qué se le pidió y cómo va.
const TASK_ROW: f32 = TAB_ROW + LINE;
/// The first line of a tab row is centered this far from its top.
const TITLE_Y: f32 = 13.0;
const DETAIL_Y: f32 = 29.0;
/// Lo que baja cada línea de la anterior.
const LINE: f32 = 16.0;
/// Filas de una sola línea (proyectos guardados, grupos, el consumo de hoy y la versión).
const ROW: f32 = 26.0;
/// Where the text of a row starts, after its dot.
const TEXT_X: f32 = 26.0;
/// La sangría de una pestaña hija (una terminal del worktree de un agente): bien marcada, para
/// que se lea que sale de él.
const CHILD_INDENT: f32 = 28.0;
/// Dónde baja la guía de las hijas, desde el borde de la fila: entre el punto del padre y su
/// logo, para que se vea que sale de él.
const CHILD_GUIDE_X: f32 = 20.0;
/// La sangría de las filas de un proyecto, a la derecha de la línea que lo abarca.
const GROUP_INDENT: f32 = 10.0;
/// El nombre de un proyecto: más grande que las filas, para que se lea que todo lo de abajo es suyo.
const PROJECT_FONT: f32 = 13.5;
/// Los tres espacios reservados de un proyecto, en el orden en que van.
const RESERVED: [Slot; 3] = [Slot::FileGraph, Slot::Graph, Slot::Orchestrate];
/// Una vuelta del destello de la fila de un agente que trabaja (la misma que la banda).
const SWEEP: f32 = 1.6;

/// El color con que una pestaña tiñe su fila: pasteles que no compiten con el texto.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum TabColor {
    Red,
    Blue,
    Green,
    Yellow,
    Purple,
    Orange,
    White,
}

impl TabColor {
    pub(super) const ALL: [Self; 7] = [
        Self::Red,
        Self::Blue,
        Self::Green,
        Self::Yellow,
        Self::Purple,
        Self::Orange,
        Self::White,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Red => t("Rojo"),
            Self::Blue => t("Azul"),
            Self::Green => t("Verde"),
            Self::Yellow => t("Amarillo"),
            Self::Purple => t("Morado"),
            Self::Orange => t("Naranjo"),
            Self::White => t("Blanco"),
        }
    }

    /// El tono, desaturado a propósito (a ojo: ningún chillón sobre fondos oscuros ni claros).
    fn rgb(self) -> [u8; 3] {
        match self {
            Self::Red => [214, 110, 118],
            Self::Blue => [100, 148, 214],
            Self::Green => [110, 180, 130],
            Self::Yellow => [214, 190, 100],
            Self::Purple => [160, 130, 205],
            Self::Orange => [222, 150, 92],
            Self::White => [235, 235, 235],
        }
    }

    /// El color de la muestra del menú.
    fn swatch(self) -> Color32 {
        let [r, g, b] = self.rgb();
        Color32::from_rgb(r, g, b)
    }

    /// El tinte de la fila: el color con poco alfa, más en el tema claro (ahí se diluye más).
    /// Bajo el mouse (`hover`) sube un escalón, para que se note sin salirse del color.
    /// «Blanco» sobre un tema claro no se vería: ahí tiñe con el color del texto.
    fn tint(self, light: bool, fg: Color32, hover: bool) -> Color32 {
        let white_on_light = self == Self::White && light;
        let [r, g, b] = if white_on_light {
            [fg.r(), fg.g(), fg.b()]
        } else {
            self.rgb()
        };
        let alpha = match (white_on_light, light) {
            (true, _) => 0.08,
            (_, true) => 0.22,
            _ => 0.14,
        };
        let alpha = if hover { alpha * 1.9 } else { alpha };
        Color32::from_rgba_unmultiplied(r, g, b, (alpha * 255.0) as u8)
    }
}

/// La edición del nombre de una fila, mientras dura (en la memoria de egui: la barra lateral
/// se dibuja con `&self`).
#[derive(Clone, Default)]
struct RenameEdit {
    tab: u64,
    text: String,
    /// Todavía no se le dio el foco al campo.
    fresh: bool,
}

/// Si se está escribiendo el nombre de una fila: el teclado es del campo, no de la shell.
pub(super) fn renaming(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<RenameEdit>(rename_key()).is_some())
}

fn rename_key() -> egui::Id {
    egui::Id::unique("renombrar-pestana")
}

/// La rama de un worktree sin el `orion/` de adelante: en la barra lateral, angosta, lo que
/// importa es el nombre de la tarea.
fn short_branch(branch: &str) -> &str {
    branch.strip_prefix("orion/").unwrap_or(branch)
}

/// La última línea de una fila: cómo va su agente o, sin agente, el último comando (el nombre
/// de la shell si todavía no corrió nada). Una pestaña Grafo dice cómo le fue a su carga.
struct Detail {
    /// El estado, con el color que le toca.
    state: String,
    color: Color32,
    /// La rama de su worktree, si lo es: es lo que la separa de la terminal del repo.
    branch: Option<String>,
    /// Su agente está trabajando: un destello recorre lo que se le pidió.
    working: bool,
}

fn tab_detail(tab: &Tab) -> Detail {
    let quiet = |state: String| Detail {
        state,
        color: theme().muted(),
        branch: None,
        working: false,
    };
    let session = match (&tab.content, tab.focused()) {
        (Content::Graph(graph), _) => return quiet(graph.detail()),
        (Content::FileGraph(fg), _) => return quiet(fg.detail()),
        (_, Some(session)) => session,
        (_, None) => return quiet(String::new()),
    };
    // Un agente corre como un solo comando hasta que escribes `/exit`: las marcas de la shell
    // no dicen si está trabajando, si te pide algo o si ya contestó (`Tab::agent_activity`).
    let activity = tab.activity;
    let (state, color) = match tab.shown_status() {
        Some(status) => agentbar::status_label(status, activity),
        None => (
            session
                .last_command()
                .unwrap_or(SHELLS[session.kind].name)
                .to_string(),
            theme().muted(),
        ),
    };
    Detail {
        state,
        color,
        branch: tab.branch.as_deref().map(|b| short_branch(b).to_string()),
        working: activity == Some(agentbar::Activity::Working),
    }
}

/// El detalle de la pestaña de un orquestador: cuántas subtareas del plan terminaron («Terminó»
/// con todas, como dicen los agentes) o, antes de lanzarlo, en qué paso va.
fn orchestrate_detail(orchestrate: &Orchestrators, dir: &Path) -> Detail {
    let (state, color) = match orchestrate.progress(dir) {
        Some(p) if p.done == p.total => (t("Terminó").to_string(), theme().ansi[2]),
        Some(p) => {
            let done = tf(
                "{hechas}/{total} terminadas",
                &[
                    ("hechas", &p.done.to_string()),
                    ("total", &p.total.to_string()),
                ],
            );
            let state = if p.paused {
                format!("{done} · {}", t("en pausa"))
            } else {
                done
            };
            (state, theme().muted())
        }
        None => (
            orchestrate.status(dir).unwrap_or_default().to_string(),
            theme().muted(),
        ),
    };
    Detail {
        state,
        color,
        branch: None,
        working: false,
    }
}

/// The dot of a tab: a ring while a command runs, a full dot when it ended (the color says
/// how) and a small quiet dot if nothing ran yet.
fn draw_status(painter: &egui::Painter, center: Pos2, activity: Option<Status>) {
    match activity {
        None => {
            painter.circle_filled(center, 2.0, theme().muted());
        }
        Some(status @ Status::Running(_)) => {
            let stroke = Stroke::new(1.5, render::status_color(status));
            painter.circle_stroke(center, 3.25, stroke);
        }
        Some(status) => {
            painter.circle_filled(center, 3.5, render::status_color(status));
        }
    }
}

/// The key that jumps to the tab in that place of the sidebar (only the first nine have one).
fn tab_shortcut(place: usize) -> Option<String> {
    let prefix = if MAC { "⌘" } else { "Alt+" };
    (place < 9).then(|| format!("{prefix}{}", place + 1))
}

/// Where the small button of a row goes: at its right, centered `line_y` below its top.
fn side_button(row: Rect, line_y: f32) -> Rect {
    Rect::from_center_size(pos2(row.max.x - 15.0, row.min.y + line_y), vec2(20.0, 20.0))
}

/// Los botones del encabezado de un proyecto.
struct HeaderButtons {
    /// Otro agente o una terminal en ese repo.
    plus: egui::Response,
    /// Su pestaña Grafo de git.
    graph: egui::Response,
    orchestrate: egui::Response,
}

/// El nombre de un grupo de pestañas y, si es un proyecto (`repo`), su carpeta delante y sus
/// botones a la derecha (que devuelve). Un proyecto va más grande y con más contraste; los
/// rótulos de adentro («Agentes») y los de fuera de un proyecto («Terminales», «Guardados»), chicos
/// y tenues.
fn group_header(ui: &mut egui::Ui, name: &str, repo: Option<&Path>) -> Option<HeaderButtons> {
    ui.add_space(6.0);
    let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
    let plus_rect = side_button(rect, ROW / 2.0);
    let orchestrate_rect = plus_rect.translate(vec2(-22.0, 0.0));
    let graph_rect = orchestrate_rect.translate(vec2(-22.0, 0.0));
    let Some(repo) = repo else {
        let text = Rect::from_min_max(
            rect.min + vec2(10.0, 0.0),
            pos2(plus_rect.min.x - 4.0, rect.max.y),
        );
        label(ui.painter(), text, name, medium(11.5), theme().muted());
        return None;
    };
    // La carpeta se ve siempre, no solo con el mouse encima; el texto corre a su derecha lo justo
    // para no pisarla.
    draw_icon(
        ui,
        Icon::Folder,
        pos2(rect.min.x + 14.0, rect.center().y),
        theme().secondary(),
    );
    let text = Rect::from_min_max(
        rect.min + vec2(TEXT_X, 0.0),
        pos2(graph_rect.min.x - 4.0, rect.max.y),
    );
    label(ui.painter(), text, name, medium(PROJECT_FONT), theme().fg);
    // Los accesos aparecen con el mouse encima (o con el menú de «+» abierto): fijos eran más
    // ruido que ayuda. El grafo y el orquestador abren su pestaña, que recién ahí toma su espacio.
    let plus_id = row.id.with("mas");
    let menu = egui::Popup::is_id_open(ui.ctx(), plus_id.with("popup"));
    let shown = ui.rect_contains_pointer(rect) || menu;
    row.on_hover_text(repo.display().to_string());
    shown.then(|| {
        let graph = icon_button(ui, graph_rect, plus_id.with("grafo"), Icon::GitBranch);
        let orchestrate = icon_button(ui, orchestrate_rect, plus_id.with("orq"), Icon::Sitemap);
        let plus = icon_button(ui, plus_rect, plus_id, Icon::Plus);
        HeaderButtons {
            plus: plus.on_hover_text(t("Otro agente en este proyecto")),
            graph: graph.on_hover_text(t("Ver grafo de ramas")),
            orchestrate: orchestrate.on_hover_text(t("Orquestar este proyecto")),
        }
    })
}

/// El nombre de un espacio reservado, el mismo con la pestaña abierta o cerrada.
fn reserved_name(slot: Slot) -> &'static str {
    match slot {
        Slot::FileGraph => t("Grafo de dependencias"),
        Slot::Graph => t("Grafo de git"),
        _ => t("Orquestador"),
    }
}

/// El ícono que lleva delante el título de una pestaña que no es una terminal.
fn view_icon(content: &Content) -> Option<Icon> {
    match content {
        Content::FileGraph(_) => Some(Icon::GraphNodes),
        Content::Graph(_) => Some(Icon::GitBranch),
        Content::Orchestrate(_) => Some(Icon::Sitemap),
        Content::Terminal(_) => None,
    }
}

impl Orion {
    /// Cuántos agentes de ese repo están trabajando ahora (los que ya contestaron no cuentan:
    /// lo que el título del grupo dice es cuánto hay en marcha).
    fn working_in(&self, repo: Option<&Path>) -> usize {
        (self.tabs.iter())
            .filter(|tab| tab.repo.as_deref() == repo)
            .filter(|tab| tab.activity == Some(agentbar::Activity::Working))
            .count()
    }

    pub(super) fn tab_sidebar(&self, ui: &mut egui::Ui) -> Option<Action> {
        // Oculta, el panel se desliza hacia la izquierda y la terminal se queda con todo el
        // ancho. Arrastrar el borde más allá del mínimo (o un doble clic en él) también la
        // oculta: egui cambia `expanded` y se avisa con la misma acción que el botón.
        let mut expanded = !self.sidebar_hidden;
        let mut action = None;
        let margin = egui::Margin {
            left: 8,
            right: 8,
            top: 2,
            bottom: 6,
        };
        let frame = egui::Frame::new()
            .fill(surface(theme().sidebar()))
            .inner_margin(margin);
        egui::Panel::left("pestañas")
            .resizable(true)
            .default_size(208.0)
            .min_size(140.0)
            .max_size(360.0)
            .show_separator_line(false)
            .drag_to_open(false)
            .frame(frame)
            .show_collapsible(ui, &mut expanded, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                self.new_tab_button(ui, &mut action);
                ui.add_space(8.0);

                // La versión queda abajo, debajo del consumo de hoy; las filas se desplazan en
                // lo que sobra arriba.
                let rest = ui.available_rect_before_wrap();
                let (list, bottom) = rest.split_top_bottom_at_y(rest.max.y - 2.0 * ROW);
                let (today, footer) = bottom.split_top_bottom_at_y(bottom.max.y - ROW);
                let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(list));
                egui::ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .show(&mut rows, |ui| {
                        self.tab_rows(ui, &mut action);
                        self.saved_rows(ui, &mut action);
                    });
                self.today_row(ui, today, &mut action);
                self.footer(ui, footer, &mut action);
            });
        if expanded == self.sidebar_hidden {
            action = action.or(Some(Action::ToggleSidebar));
        }
        action
    }

    /// "Nueva pestaña": a click opens a terminal. The arrow (or a right click) opens the menu
    /// with projects, other shells and agents.
    fn new_tab_button(&self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        let (rect, new) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
        let more_rect = rect.with_min_x(rect.max.x - 28.0);
        let more = ui.interact(more_rect, new.id.with("menu"), Sense::click());

        let painter = ui.painter();
        let fill = if new.hovered() || more.hovered() {
            theme().hover()
        } else {
            Color32::TRANSPARENT
        };
        // Sin borde: como las filas de abajo, solo se ilumina bajo el mouse.
        painter.rect_filled(rect, RADIUS, fill);
        if new.hovered() || more.hovered() {
            let line = Stroke::new(1.0, theme().frame_line());
            painter.vline(more_rect.min.x, rect.y_range().shrink(8.0), line);
        }
        let color = |hovered: bool| {
            if hovered {
                theme().fg
            } else {
                theme().secondary()
            }
        };
        let plus = pos2(rect.min.x + 14.0, rect.center().y);
        draw_icon(ui, Icon::Plus, plus, color(new.hovered()));
        let text = Rect::from_min_max(
            rect.min + vec2(TEXT_X, 0.0),
            pos2(more_rect.min.x - 4.0, rect.max.y),
        );
        let font = FontId::proportional(13.0);
        label(
            painter,
            text,
            t("Nueva pestaña"),
            font,
            color(new.hovered()),
        );
        draw_icon(ui, Icon::Chevron, more_rect.center(), color(more.hovered()));

        if new.clicked() {
            *action = Some(Action::NewTab(None));
        }
        let open = if new.secondary_clicked() {
            Some(egui::SetOpenCommand::Bool(true))
        } else if more.clicked() {
            Some(egui::SetOpenCommand::Toggle)
        } else {
            None
        };
        let providers = self.providers();
        let broken = self.broken_providers();
        egui::Popup::menu(&new).open_memory(open).show(|ui| {
            ui.weak(t("Proyecto"));
            if ui
                .button(t("Nuevo proyecto (repo + agente)…"))
                .on_hover_text(t(
                    "Elige un repo y un agente; con worktree, cada uno en su rama.",
                ))
                .clicked()
            {
                *action = Some(Action::NewProject);
                ui.close();
            }
            ui.separator();
            ui.weak(t("Terminal"));
            let default = default_shell(&self.settings);
            if ui
                .button(tf(
                    "Terminal ({nombre})",
                    &[("nombre", SHELLS[default].name)],
                ))
                .clicked()
            {
                *action = Some(Action::NewTab(None));
                ui.close();
            }
            for &i in installed_shells() {
                if i != default
                    && ui
                        .button(tf("Terminal: {nombre}", &[("nombre", SHELLS[i].name)]))
                        .clicked()
                {
                    *action = Some(Action::NewTab(Some(i)));
                    ui.close();
                }
            }
            if !providers.is_empty() || !broken.is_empty() || !self.settings.agents.is_empty() {
                ui.separator();
                ui.weak(t("Agente en esta carpeta"));
            }
            for &i in &providers {
                let provider = &crate::agents::PROVIDERS[i];
                let logo = logo_image(ui.ctx(), provider.logo);
                let text = tf("Agente: {nombre}", &[("nombre", provider.name)]);
                let button = ui.add(egui::Button::image_and_text(logo, text));
                if button.on_hover_text(provider.about).clicked() {
                    *action = Some(Action::Provider(i));
                    ui.close();
                }
            }
            for (i, missing) in &broken {
                let provider = &crate::agents::PROVIDERS[*i];
                let logo = logo_image(ui.ctx(), provider.logo);
                let text = tf("Agente: {nombre} (roto)", &[("nombre", provider.name)]);
                let missing = missing.display().to_string();
                ui.add_enabled(false, egui::Button::image_and_text(logo, text))
                    .on_disabled_hover_text(tf(
                        "Instalación rota: falta {falta}. Reinstálalo ({ayuda})",
                        &[("falta", &missing), ("ayuda", provider.about)],
                    ));
            }
            for (i, agent) in self.settings.agents.iter().enumerate() {
                let logo = logo_image(ui.ctx(), crate::agents::logo_for(&agent.command));
                let text = tf("Agente: {nombre}", &[("nombre", &agent.name)]);
                if ui.add(egui::Button::image_and_text(logo, text)).clicked() {
                    *action = Some(Action::Agent(i));
                    ui.close();
                }
            }
        });
        let tip = format!(
            "{}{}",
            keys!("", "+Shift+T", ""),
            t("\n▾ o clic derecho: proyecto, shell o agente")
        );
        new.on_hover_text(tip);
    }

    /// One row per tab, grouped by repo: the repos in the order they appear and the loose
    /// terminals last. Without any repo open the list is flat.
    fn tab_rows(&self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        // (lugar en la barra, índice en `tabs`): el lugar es el del atajo ⌘1….
        let order: Vec<(usize, usize)> = self.tab_order().into_iter().enumerate().collect();
        if !self.tabs.iter().any(|t| t.repo.is_some()) {
            for &(place, i) in &order {
                self.tab_row(ui, i, place, action);
            }
            return;
        }
        let mut rest = order.as_slice();
        while let Some(&(_, first)) = rest.first() {
            let repo = self.tabs[first].repo.as_deref();
            // Una hija va con su padre aunque su repo sea otro: si no, abriría un grupo suelto.
            let len = 1
                + (rest[1..].iter())
                    .take_while(|&&(_, i)| {
                        self.parent_of(i).is_some() || self.tabs[i].repo.as_deref() == repo
                    })
                    .count();
            let (group, after) = rest.split_at(len);
            match repo {
                Some(repo) => self.project_rows(ui, repo, group, action),
                None => {
                    group_header(ui, t("Terminales"), None);
                    for &(place, i) in group {
                        self.tab_row(ui, i, place, action);
                    }
                }
            }
            rest = after;
        }
    }

    /// El bloque de un proyecto: su nombre, sus tres espacios reservados, sus terminales y sus
    /// agentes. `group` son sus pestañas, en el orden de `tab_order` (las reservadas primero).
    fn project_rows(
        &self,
        ui: &mut egui::Ui,
        repo: &Path,
        group: &[(usize, usize)],
        action: &mut Option<Action>,
    ) {
        // Cualquier pestaña del repo sirve para las acciones que lo buscan por una pestaña.
        let any = group[0].1;
        let name = folder_name(repo);
        // En el título, cuántos agentes de ese repo están trabajando ahora.
        let title = match self.working_in(Some(repo)) {
            0 => name.clone(),
            1 => tf("{nombre}  ·  1 trabajando", &[("nombre", &name)]),
            n => tf(
                "{nombre}  ·  {n} trabajando",
                &[("nombre", &name), ("n", &n.to_string())],
            ),
        };
        if let Some(buttons) = group_header(ui, &title, Some(repo)) {
            self.repo_menu(&buttons.plus, any, action);
            if buttons.graph.clicked() {
                *action = Some(Action::Graph(any));
            }
            if buttons.orchestrate.clicked() {
                *action = Some(Action::OrchestrateIn(any));
            }
        }
        let mut style = (**ui.style()).clone();
        style.spacing.indent = GROUP_INDENT;
        style.visuals.indent_has_left_vline = false;
        let body = ui.scope(|ui| {
            ui.set_style(style);
            ui.indent(repo, |ui| {
                // Las de `group` que ocupan un espacio reservado ya van primero (`grouped_order`).
                for slot in RESERVED {
                    match group.iter().find(|&&(_, i)| self.tabs[i].slot() == slot) {
                        Some(&(place, i)) => self.tab_row(ui, i, place, action),
                        // El grafo y el orquestador solo están si se abrieron (desde el
                        // encabezado); el mapa tiene su fila siempre.
                        None if slot == Slot::FileGraph => self.file_graph_row(ui, repo, action),
                        None => {}
                    }
                }
                let mut agents = false;
                for &(place, i) in group {
                    let slot = self.tabs[i].slot();
                    if RESERVED.contains(&slot) {
                        continue;
                    }
                    // El rótulo antes del primer agente; una hija va con su padre, sin rótulo.
                    if slot == Slot::Agent && !agents && self.parent_of(i).is_none() {
                        agents = true;
                        group_header(ui, t("Agentes"), None);
                    }
                    self.tab_row(ui, i, place, action);
                }
            })
        });
        // Una línea tenue a la izquierda, del nombre a la última fila: el bloque se lee como uno
        // solo sin cajas que peleen con el fondo de la fila activa (sirve igual en temas claros).
        let rect = body.inner.response.rect;
        let x = rect.min.x - GROUP_INDENT + 4.0;
        let line = Stroke::new(1.0, theme().line());
        ui.painter()
            .vline(x, rect.min.y + 2.0..=rect.max.y - 2.0, line);
    }

    /// El espacio del grafo de dependencias sin su pestaña: una fila atenuada que la abre.
    fn file_graph_row(&self, ui: &mut egui::Ui, repo: &Path, action: &mut Option<Action>) {
        let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        let color = if row.hovered() {
            ui.painter().rect_filled(rect, RADIUS, theme().hover());
            theme().secondary()
        } else {
            theme().muted()
        };
        // El ícono y el nombre en el mismo lugar que cuando la pestaña está abierta.
        let center = pos2(rect.min.x + TEXT_X + LOGO / 2.0, rect.center().y);
        draw_icon_size(ui, Icon::GraphNodes, center, color, LOGO);
        let text = Rect::from_min_max(
            pos2(rect.min.x + TEXT_X + LOGO_SPACE, rect.min.y),
            pos2(rect.max.x - 10.0, rect.max.y),
        );
        let font = FontId::proportional(13.0);
        label(
            ui.painter(),
            text,
            reserved_name(Slot::FileGraph),
            font,
            color,
        );
        let tip = t("Abrir el grafo de dependencias del proyecto");
        if row.on_hover_text(tip).clicked() {
            *action = Some(Action::RepoFileGraph(repo.to_path_buf()));
        }
    }

    /// The menu of a repo group: an agent or a terminal in its folder, and its file graph.
    /// `tab` is any tab of the repo. Agents in a new branch stay in the palette and in
    /// «Nuevo proyecto»: from here they were almost never used.
    fn repo_menu(&self, plus: &egui::Response, tab: usize, action: &mut Option<Action>) {
        let choices = self.agent_choices();
        egui::Popup::menu(plus).show(|ui| {
            ui.menu_button(t("Agente"), |ui| {
                for &choice in &choices {
                    let logo = logo_image(ui.ctx(), choice.logo(&self.settings));
                    let name = choice.name(&self.settings);
                    if ui.add(egui::Button::image_and_text(logo, name)).clicked() {
                        *action = Some(Action::InProject(tab, choice, false));
                        ui.close();
                    }
                }
                if choices.is_empty() {
                    ui.weak(t("No hay agentes"));
                }
            });
            if ui.button(t("Terminal")).clicked() {
                *action = Some(Action::TerminalIn(tab));
                ui.close();
            }
            ui.separator();
            if ui.button(t("Grafo de dependencias")).clicked() {
                *action = Some(Action::FileGraph(tab));
                ui.close();
            }
        });
    }

    /// El campo para escribir el nombre de la fila `i`, sobre su primera línea: Enter confirma,
    /// Escape cancela y, al perder el foco de otra forma (un clic afuera), también confirma.
    fn rename_field(&self, ui: &mut egui::Ui, at: Rect, i: usize, action: &mut Option<Action>) {
        let Some(mut edit) = ui.data(|d| d.get_temp::<RenameEdit>(rename_key())) else {
            return;
        };
        // Con id fijo: el automático cambia entre frames (depende de cuántos widgets se dibujaron
        // antes, ej. el botón de cerrar al pasar el mouse) y el campo perdía el foco al instante.
        // `place` y no `put`: `put` avanza el cursor del ScrollArea y corría las filas de abajo.
        // El campo ocupa justo la línea del título (con un margen chico para que no crezca).
        let field = egui::TextEdit::singleline(&mut edit.text)
            .id(rename_key().with("campo"))
            .font(FontId::proportional(13.0))
            .margin(vec2(4.0, 1.0))
            .desired_width(f32::INFINITY);
        let at = at.expand2(vec2(4.0, 1.0));
        let response = ui.place(at, field);
        if edit.fresh {
            response.request_focus();
            edit.fresh = false;
        }
        let cancel = ui.input(|s| s.key_pressed(egui::Key::Escape));
        if cancel {
            ui.data_mut(|d| d.remove_temp::<RenameEdit>(rename_key()));
        } else if response.lost_focus() {
            *action = Some(Action::Rename(i, custom_name(&edit.text)));
            ui.data_mut(|d| d.remove_temp::<RenameEdit>(rename_key()));
        } else {
            ui.data_mut(|d| d.insert_temp(rename_key(), edit));
        }
    }

    /// The row of tab `i`, which is in that `place` of the sidebar.
    fn tab_row(&self, ui: &mut egui::Ui, i: usize, place: usize, action: &mut Option<Action>) {
        let tab = &self.tabs[i];
        // With splits, the row shows the focused pane (a Grafo tab has none).
        let session = tab.focused();
        // Lo que se le pidió al agente va en su propia línea: en la del nombre no se lee.
        let task = tab.task_line();
        let height = if task.is_some() { TASK_ROW } else { TAB_ROW };
        let size = vec2(ui.available_width(), height);
        // Una terminal se arrastra sobre los paneles para verla al lado de otra.
        let sense = if tab.is_terminal() {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        let (mut rect, row) = ui.allocate_exact_size(size, sense);
        if let Some(parent) = self.parent_of(i) {
            // Una hija va con sangría y una guía en «└» que sube hasta su padre; si le siguen
            // hermanas, en «├», para que la línea no se corte entre ellas. Las hijas van en el
            // orden en que se abrieron (`grouped_order`): la última es la de índice mayor.
            let last = !(i + 1..self.tabs.len()).any(|j| self.parent_of(j) == Some(parent));
            let x = rect.min.x + CHILD_GUIDE_X;
            let mid = rect.min.y + TITLE_Y;
            let bottom = if last { mid } else { rect.max.y + 2.0 };
            let guide = Stroke::new(1.0, theme().muted().gamma_multiply(0.6));
            ui.painter()
                .line_segment([pos2(x, rect.min.y - 2.0), pos2(x, bottom)], guide);
            let end = rect.min.x + CHILD_INDENT + 4.0;
            ui.painter()
                .line_segment([pos2(x, mid), pos2(end, mid)], guide);
            rect.min.x += CHILD_INDENT;
        }
        if row.drag_started() {
            let drag = TabDrag {
                id: tab.id,
                title: tab.drag_title(),
            };
            egui::DragAndDrop::set_payload(ui.ctx(), drag);
        }
        let close_rect = side_button(rect, TITLE_Y);
        let hovered = row.hovered() || ui.rect_contains_pointer(close_rect);
        let active = i == self.active;
        // El atajo de la fila (⌘1…) solo mientras tienes apretada su tecla, como en los
        // navegadores: el resto del tiempo sobra.
        let held = ui.input(|i| {
            if MAC {
                i.modifiers.mac_cmd
            } else {
                i.modifiers.alt
            }
        });
        // Las otras que se ven ahora, al lado de la activa: con su borde, sin el fondo.
        let in_view =
            (self.view.as_ref()).is_some_and(|v| v.leaves().len() > 1 && v.get(tab.id).is_some());
        let tint = |hover| {
            tab.color
                .map(|c| c.tint(theme().is_light(), theme().fg, hover))
        };
        let painter = ui.painter();
        if active {
            // The active tab has the color of the terminal: it reads as part of it.
            let line = Stroke::new(1.0, theme().line());
            painter.rect(rect, RADIUS, theme().bg, line, egui::StrokeKind::Inside);
            if let Some(tint) = tint(hovered) {
                painter.rect_filled(rect, RADIUS, tint);
            }
        } else {
            // Con color, el hover es un escalón más fuerte del mismo color, no el gris.
            if let Some(tint) = tint(hovered) {
                painter.rect_filled(rect, RADIUS, tint);
            } else if hovered {
                painter.rect_filled(rect, RADIUS, theme().hover());
            }
            if in_view {
                let line = Stroke::new(1.0, theme().line());
                painter.rect_stroke(rect, RADIUS, line, egui::StrokeKind::Inside);
            }
        }

        // A pane of the tab asking for attention replaces the dot with a pulse of the accent.
        let dot = rect.min + vec2(14.0, TITLE_Y);
        let alert = tab
            .panes()
            .into_iter()
            .flat_map(|p| p.leaves())
            .find_map(|s| s.attention.clone());
        if alert.is_some() {
            let time = ui.input(|i| i.time) as f32;
            let pulse = (time * 4.0).sin() * 0.5 + 0.5;
            let ring = theme().accent().gamma_multiply(0.35 * (1.0 - pulse));
            painter.circle_filled(dot, 4.0 + 4.0 * pulse, ring);
            painter.circle_filled(dot, 4.0, theme().accent());
            ui.ctx().request_repaint_after(agentbar::FRAME);
        } else {
            draw_status(painter, dot, session.and_then(|s| s.activity()));
        }

        // On the right of the first line: the shortcut or, under the mouse, the close button.
        let mut title_end = rect.max.x - 10.0;
        if hovered {
            title_end = close_rect.min.x - 4.0;
        } else if let Some(shortcut) = tab_shortcut(place).filter(|_| held) {
            let font = FontId::proportional(11.0);
            let pos = pos2(rect.max.x - 10.0, rect.min.y + TITLE_Y);
            let drawn = painter.text(
                pos,
                egui::Align2::RIGHT_CENTER,
                shortcut,
                font,
                theme().muted(),
            );
            title_end = drawn.min.x - 8.0;
        }

        let line = |y: f32, end: f32| {
            Rect::from_x_y_ranges(
                rect.min.x + TEXT_X..=end,
                rect.min.y + y - 9.0..=rect.min.y + y + 9.0,
            )
        };
        let (font, color) = if active {
            (medium(13.0), theme().fg)
        } else {
            (FontId::proportional(13.0), theme().secondary())
        };
        // An agent tab starts with its logo: the accent on the active one.
        let mut title_line = line(TITLE_Y, title_end);
        let mut title = tab.title();
        let tint = if active { theme().accent() } else { color };
        if let Some(logo) = tab.logo() {
            draw_logo(ui, logo, title_line.left_center(), tint);
            title_line.min.x += LOGO_SPACE;
            title = plain_title(&title).to_string();
        } else if let Some(icon) = view_icon(&tab.content) {
            let center = title_line.left_center() + vec2(LOGO / 2.0, 0.0);
            draw_icon_size(ui, icon, center, tint, LOGO);
            title_line.min.x += LOGO_SPACE;
        }
        // Una pestaña de agente dice arriba solo quién trabaja (el agente, o su modelo en las de
        // un plan): la carpeta ya está en su grupo y la tarea, en su propia línea. La de un espacio
        // reservado se llama como su espacio, abierta o no.
        let slot = tab.slot();
        let auto = match tab.who() {
            Some(who) => who,
            None if RESERVED.contains(&slot) => reserved_name(slot).into(),
            None => tab_label(tab.agent.as_deref(), &title),
        };
        let title = row_title(tab.custom_title.as_deref(), auto);
        let editing = ui
            .data(|d| d.get_temp::<RenameEdit>(rename_key()))
            .is_some_and(|e| e.tab == tab.id);
        if !editing {
            label(painter, title_line, title.clone(), font.clone(), color);
        }

        let detail = match &tab.content {
            Content::Orchestrate(dir) => orchestrate_detail(&self.orchestrate, dir),
            _ => tab_detail(tab),
        };
        let mut y = DETAIL_Y;
        if let Some(task) = &task {
            let at = line(y, rect.max.x - 10.0);
            let font = FontId::proportional(12.0);
            if detail.working {
                // El mismo destello que la banda del panel: mientras se mueve, el agente sigue.
                let phase = chrome::sweep(ui.input(|i| i.time), SWEEP);
                let (color, glow) = (theme().secondary(), theme().fg);
                chrome::shimmer(painter, at, task, font, color, glow, phase);
                ui.ctx().request_repaint_after(agentbar::FRAME);
            } else {
                label(painter, at, task, font, theme().secondary());
            }
            y += LINE;
        }
        // Abajo el estado, con su color, y después la rama.
        // La rama se reserva su lugar (hasta la mitad de la línea): un estado largo, como un
        // comando, se corta antes en vez de empujarla fuera de la fila.
        let font = FontId::proportional(11.5);
        let at = line(y, rect.max.x - 12.0);
        let branch = detail.branch.as_ref().map(|b| format!("· {b}"));
        let branch_width = branch.as_ref().map_or(0.0, |b| {
            let galley = painter.layout_no_wrap(b.clone(), font.clone(), theme().muted());
            (galley.size().x + 6.0).min(at.width() / 2.0)
        });
        let state = at.with_max_x(at.max.x - branch_width);
        let used = label(painter, state, &detail.state, font.clone(), detail.color);
        if let Some(branch) = branch {
            let rest = Rect::from_x_y_ranges(at.min.x + used + 6.0..=at.max.x, at.y_range());
            label(painter, rest, branch, font, theme().muted());
        }
        // Sin barra del acento en las de worktree: bajo «Agentes», y con su rama en la última
        // línea, ya se distinguen de la terminal del repo; junto a la línea del proyecto eran
        // demasiadas rayas verticales.

        if hovered {
            let close = icon_button(ui, close_rect, row.id.with("cerrar"), Icon::Close);
            let tip = if tab.is_terminal() {
                t("Cerrar la terminal")
            } else {
                t("Cerrar pestaña")
            };
            if close.on_hover_text(tip).clicked() {
                *action = Some(Action::CloseTab(i));
            }
        }
        let hint = if tab.is_terminal() {
            t("Arrástrala sobre un panel para verla al lado\nClic del medio para cerrar")
        } else {
            t("Clic del medio para cerrar")
        };
        let mut tip = match session.and_then(|s| s.last_command()) {
            Some(command) => tf(
                "Último comando: {comando}\n{pista}",
                &[("comando", command), ("pista", hint)],
            ),
            None => hint.into(),
        };
        if let Some(alert) = &alert {
            tip = tf(
                "🔔 {alerta}\n{pista}",
                &[("alerta", alert), ("pista", &tip)],
            );
        }
        let row = row.on_hover_text(tip);
        // Clic derecho: renombrar y colorear (todas) y, con worktree, ver, fusionar o descartar.
        row.context_menu(|ui| {
            if ui.button(t("Renombrar…")).clicked() {
                let text = title.clone();
                let edit = RenameEdit {
                    tab: tab.id,
                    text,
                    fresh: true,
                };
                ui.data_mut(|d| d.insert_temp(rename_key(), edit));
                ui.close();
            }
            if tab.custom_title.is_some() && ui.button(t("Restaurar nombre")).clicked() {
                *action = Some(Action::Rename(i, None));
                ui.close();
            }
            ui.menu_button(t("Color"), |ui| {
                for color in TabColor::ALL {
                    let text = format!("      {}", color.name());
                    let item = ui.add(egui::Button::new(text).selected(tab.color == Some(color)));
                    let dot = item.rect.left_center() + vec2(14.0, 0.0);
                    ui.painter().circle_filled(dot, 5.0, color.swatch());
                    let ring = Stroke::new(1.0, theme().line());
                    ui.painter().circle_stroke(dot, 5.0, ring);
                    if item.clicked() {
                        *action = Some(Action::SetColor(i, Some(color)));
                        ui.close();
                    }
                }
                if ui.button(t("Sin color")).clicked() {
                    *action = Some(Action::SetColor(i, None));
                    ui.close();
                }
            });
            if let (Some(_), Some(repo)) = (&tab.worktree, &tab.repo) {
                ui.separator();
                // Una terminal más en el mismo worktree (para un front y un back, por ejemplo): la
                // hija de «Probar» y la del agente la tienen; cada clic abre otra.
                if tab.is_terminal()
                    && ui
                        .button(t("Nueva terminal en el worktree"))
                        .on_hover_text(t(
                            "Otra terminal en la carpeta de esta rama, colgada de su agente",
                        ))
                        .clicked()
                {
                    *action = Some(Action::NewWorktreeTerminal(i));
                    ui.close();
                }
                if ui.button(t("Ver cambios")).clicked() {
                    *action = Some(Action::Review(i));
                    ui.close();
                }
                // ponytail: git on the window thread, only while the menu is open.
                let into = crate::agents::current_branch(repo).unwrap_or_else(|_| "?".into());
                if ui
                    .button(tf("Fusionar en {rama}", &[("rama", &into)]))
                    .clicked()
                {
                    *action = Some(Action::Merge(i));
                    ui.close();
                }
                if ui.button(t("Descartar rama…")).clicked() {
                    *action = Some(Action::Review(i));
                    ui.close();
                }
            }
        });
        if editing {
            self.rename_field(ui, title_line, i, action);
        }
        if row.clicked() {
            *action = Some(Action::SelectTab(i));
        }
        if row.middle_clicked() {
            *action = Some(Action::CloseTab(i));
        }
    }

    /// Saved projects without an open tab: a click opens them again.
    fn saved_rows(&self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        let closed: Vec<usize> = (0..self.saved.len())
            .filter(|&i| !self.repo_busy(&self.saved[i].dir))
            .collect();
        if closed.is_empty() {
            return;
        }
        // Aparte de lo abierto: un espacio claro y un separador antes de su rótulo.
        if !self.tabs.is_empty() {
            ui.add_space(12.0);
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            let x = line.x_range().shrink(6.0);
            ui.painter()
                .hline(x, line.center().y, Stroke::new(1.0, theme().line()));
        }
        if self.saved_header(ui).clicked() {
            *action = Some(Action::ToggleSaved);
        }
        if self.saved_collapsed {
            return;
        }
        for i in closed {
            let saved = &self.saved[i];
            let size = vec2(ui.available_width(), ROW);
            let (rect, row) = ui.allocate_exact_size(size, Sense::click());
            let close_rect = side_button(rect, ROW / 2.0);
            let hovered = row.hovered() || ui.rect_contains_pointer(close_rect);
            if hovered {
                ui.painter().rect_filled(rect, RADIUS, theme().hover());
            }
            // The folder and, after it and quieter, its agent.
            let mut text = Rect::from_min_max(
                rect.min + vec2(10.0, 0.0),
                pos2(close_rect.min.x - 4.0, rect.max.y),
            );
            let font = FontId::proportional(13.0);
            let name = folder_name(&saved.dir);
            text.min.x += label(ui.painter(), text, name, font, theme().secondary()) + 8.0;
            if let Some(logo) = self.saved_logo(&saved.agent)
                && text.width() > LOGO_SPACE
            {
                draw_logo(ui, logo, text.left_center(), theme().muted());
                text.min.x += LOGO_SPACE;
            }
            let font = FontId::proportional(11.5);
            label(ui.painter(), text, &saved.agent, font, theme().muted());

            if hovered {
                let close = icon_button(ui, close_rect, row.id.with("olvidar"), Icon::Close);
                if close.on_hover_text(t("Quitar de los guardados")).clicked() {
                    *action = Some(Action::ForgetSaved(i));
                }
            }
            if row.on_hover_text(saved.dir.display().to_string()).clicked() {
                *action = Some(Action::OpenSaved(i));
            }
        }
    }

    /// El rótulo «Guardados», chico y tenue como los otros, con la flecha que despliega y esconde
    /// la lista: hacia abajo desplegada, hacia la derecha escondida. Un clic en toda la fila sirve.
    fn saved_header(&self, ui: &mut egui::Ui) -> egui::Response {
        ui.add_space(4.0);
        let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        let color = if row.hovered() {
            ui.painter().rect_filled(rect, RADIUS, theme().hover());
            theme().secondary()
        } else {
            theme().muted()
        };
        let text = Rect::from_min_max(
            rect.min + vec2(10.0, 0.0),
            pos2(rect.max.x - 28.0, rect.max.y),
        );
        label(ui.painter(), text, t("Guardados"), medium(11.5), color);
        let (chevron, tip) = if self.saved_collapsed {
            (Icon::ChevronRight, t("Mostrar los guardados"))
        } else {
            (Icon::Chevron, t("Esconder los guardados"))
        };
        draw_icon(ui, chevron, pos2(rect.max.x - 14.0, rect.center().y), color);
        row.on_hover_text(tip)
    }

    /// El total de hoy abre el desglose y los topes configurados.
    fn today_row(&self, ui: &egui::Ui, rect: Rect, action: &mut Option<Action>) {
        let today = self.usage.report.today.as_ref();
        let prices = &self.settings.prices;
        let limits = &self.usage.limits;
        let level = limits
            .iter()
            .map(|limit| limit.level())
            .max()
            .unwrap_or_default();
        let color = match level {
            LimitLevel::Below => theme().secondary(),
            LimitLevel::Warning => theme().ansi[3],
            LimitLevel::Reached => theme().ansi[1],
        };
        let row = ui.interact(rect, ui.scope_id().with("consumo"), Sense::click());
        if row.hovered() || row.has_focus() {
            ui.painter().rect_filled(rect, RADIUS, theme().hover());
        }
        draw_icon(
            ui,
            Icon::Chevron,
            pos2(rect.max.x - 14.0, rect.center().y),
            color,
        );
        draw_icon(
            ui,
            Icon::ChartBar,
            pos2(rect.min.x + 14.0, rect.center().y),
            color,
        );
        let text = today.map_or_else(
            || t("Hoy · Calculando…").into(),
            |tally| {
                let tokens = usage::models(tally).map(|(_, tokens)| tokens.total()).sum();
                tf(
                    "Hoy · {tokens} tokens",
                    &[("tokens", &usage::count(tokens))],
                )
            },
        );
        label(
            ui.painter(),
            rect.with_min_x(rect.min.x + 28.0)
                .with_max_x(rect.max.x - 27.0),
            &text,
            medium(11.5),
            color,
        );
        row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &text));
        let opened_settings = egui::Popup::menu(&row)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .gap(5.0)
            .frame(egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(14)))
            .show(|ui| super::usage_panel::show(ui, today, prices, limits, row.clicked()))
            .is_some_and(|popup| popup.inner);
        if opened_settings {
            *action = Some(Action::OpenUsageSettings);
        }
        row.on_hover_text(t("Ver consumo de hoy y topes diarios"));
    }

    /// The last line of the sidebar: Orion's version (a click looks for a new one) or, when
    /// there is an update, what to do with it.
    fn footer(&self, ui: &egui::Ui, rect: Rect, action: &mut Option<Action>) {
        let update = theme().ansi[2];
        let (text, color, next, tip) = match self.updater.state() {
            UpdateState::Available(version) => (
                tf("↑  Actualizar a {version}", &[("version", &version)]),
                update,
                Some(Action::InstallUpdate(version.clone())),
                t("Descarga la versión nueva, la verifica y la deja lista"),
            ),
            UpdateState::Installing(version) => (
                tf("Descargando {version}…", &[("version", &version)]),
                update,
                None,
                t("Puedes seguir usando Orion mientras tanto"),
            ),
            UpdateState::Ready => (
                t("↻  Reiniciar Orion").into(),
                update,
                Some(Action::RestartForUpdate),
                t("Se cierran las pestañas y Orion abre la versión nueva"),
            ),
            _ => (
                format!("Orion {}", update::CURRENT),
                theme().muted(),
                Some(Action::CheckUpdates),
                t("Buscar actualizaciones"),
            ),
        };
        let row = ui.interact(rect, ui.scope_id().with("version"), Sense::click());
        if row.hovered() && next.is_some() {
            ui.painter().rect_filled(rect, RADIUS, theme().hover());
        }
        let text_rect = rect.shrink2(vec2(10.0, 0.0));
        label(
            ui.painter(),
            text_rect,
            text,
            FontId::proportional(11.5),
            color,
        );
        if row.on_hover_text(tip).clicked() {
            *action = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_shows_without_its_orion_prefix() {
        assert_eq!(
            short_branch("orion/arreglar-el-test-1"),
            "arreglar-el-test-1"
        );
        assert_eq!(short_branch("main"), "main");
    }

    #[test]
    fn color_tints_are_faint_in_both_themes() {
        let fg = Color32::WHITE;
        for color in TabColor::ALL {
            for light in [false, true] {
                let alpha = color.tint(light, fg, false).a();
                assert!((10..=60).contains(&alpha), "{color:?} {light}: {alpha}");
            }
        }
    }

    #[test]
    fn hover_is_a_stronger_step_of_the_same_color() {
        for color in TabColor::ALL {
            let (rest, hover) = (
                color.tint(false, Color32::WHITE, false),
                color.tint(false, Color32::WHITE, true),
            );
            assert!(hover.a() > rest.a());
        }
    }

    #[test]
    fn white_tints_with_the_text_color_on_a_light_theme() {
        let dark_text = Color32::from_rgb(20, 20, 20);
        let tint = TabColor::White.tint(true, dark_text, false);
        assert!(tint.r() < 60, "{tint:?}");
    }

    #[test]
    fn only_the_first_nine_tabs_have_a_shortcut() {
        let first = tab_shortcut(0).unwrap();
        assert!(first.ends_with('1'), "{first}");
        assert!(tab_shortcut(8).unwrap().ends_with('9'));
        assert_eq!(tab_shortcut(9), None);
    }
}
