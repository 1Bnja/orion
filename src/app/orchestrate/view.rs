//! Cómo se ve el orquestador: un panel por pasos (describir, revisar el plan, en marcha) y,
//! con más de un proyecto, una fila de pestañas arriba para pasar de uno a otro.
//! Solo dibuja: lo que se pide vuelve como `Intent` y lo aplica `orchestrate_window`.

use super::super::chrome::{self, Icon, draw_icon_size, elapsed, medium};
use super::super::overlay::{
    self, Button, Kind, border, dim_text, faint_text, mix, panel_fill, tint,
};
use super::graph::{self, Edge};
use super::{Orchestrate, Run, Step};
use crate::agents::BranchSummary;
use crate::colors::theme;
use crate::config::{Executor, Price};
use crate::file_graph::FileGraph;
use crate::i18n::{t, tf};
use crate::orchestrator::{
    INSTRUCTIONS_FILE, MAX_SUBTASKS, Subtask, all_planners, can_wait_for, clashes, launch_blocker,
    project_instructions, toggle_dependency,
};
use crate::usage::{self, Report};
use eframe::egui::{
    self, Color32, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use std::time::Duration;

pub(super) const WIDTH: f32 = 860.0;
/// La distancia del panel al borde de arriba (y la misma abajo): la de todas las hojas.
pub(super) const TOP: f32 = overlay::SHEET_TOP;
/// Cada cuánto se repinta mientras algo gira: la ventana entera, así que no al máximo.
const SPINNER_FRAME: std::time::Duration = super::super::agentbar::FRAME;
/// Una vuelta del destello que recorre el título de una subtarea en marcha.
const SWEEP: f32 = 1.6;
const PAD: i8 = 20;

/// Lo que se pidió desde la ventana.
pub(super) enum Intent {
    Close,
    Plan,
    Launch,
    /// Volver a la tarea; durante la planificación, cancelarla.
    Back,
    Forget,
    Resume,
    /// Fusionar las ramas del plan terminado en una rama `feat/…` nueva.
    Integrate,
    /// Pedir la limpieza del plan terminado (pide confirmación), y responderla.
    Clean,
    CancelClean,
    ConfirmClean,
    /// Elegiste otro ejecutor para una subtarea: (índice, id).
    Pick(usize, String),
    /// Editaste una subtarea: (índice, título, prompt).
    Edit(usize, String, String),
    Add,
    Remove(usize),
    /// Dos clics en el grafo: poner o quitar la dependencia entre esas subtareas.
    Link(usize, usize),
    /// Diste por terminada a mano la subtarea con ese índice.
    Finish(usize),
    Retry(usize),
    /// Revisión de una subtarea por revisar: aprobarla, descartarla (borra su rama) o pedirle
    /// cambios a su agente con ese mensaje.
    Approve(usize),
    Discard(usize),
    Changes(usize, String),
    /// Abrir la revisión grande de la subtarea con ese índice, y volver de ella al plan.
    Inspect(usize),
    CloseInspect,
    /// Poner o sacar «Aprobar sola» en la ronda (desde 1).
    Auto(usize, bool),
    /// Ir a la pestaña del panel con ese id.
    Reveal(u64),
    /// Abrir una terminal en el worktree de esa subtarea para probarla.
    Try(usize),
    /// Abrir Configuración → Agentes para agregar ejecutores.
    EditConfig,
    /// Ver el orquestador del proyecto con ese índice (una pestaña de arriba).
    Switch(usize),
    /// Cerrar la pestaña de ese proyecto (solo si no tiene un plan en curso).
    CloseProject(usize),
    /// Se pegó una imagen con el foco en la tarea: se guarda y se suma a la lista.
    Paste(std::sync::Arc<egui::ColorImage>),
    /// Quitar de la tarea la imagen con ese índice.
    RemoveImage(usize),
}

/// Una pestaña de la fila de proyectos: el nombre de la carpeta del repo, su ruta, cómo va y si
/// se puede cerrar.
pub(super) struct ProjectTab {
    pub(super) name: String,
    pub(super) path: String,
    pub(super) status: Option<&'static str>,
    pub(super) closable: bool,
}

/// Un ejecutor del catálogo y por qué no se puede usar (None = está instalado).
pub(super) type Member = (Executor, Option<String>);

/// Lo leído del consumo y con qué precios se cuenta.
pub(super) struct Spend<'a> {
    pub(super) report: &'a Report,
    pub(super) prices: &'a [Price],
}

/// Puntos de partida para no empezar con la caja vacía: nombre y texto.
const EXAMPLES: [(&str, &str); 4] = [
    (
        "Nueva función",
        "Añade la siguiente función, con sus tests:\n",
    ),
    (
        "Arreglar un error",
        "Encuentra la causa de este error, arréglalo y añade un test que lo cubra:\n",
    ),
    (
        "Revisar y probar",
        "Revisa el código en busca de errores y casos sin test, y corrige lo que encuentres en: ",
    ),
    (
        "Documentar",
        "Documenta lo que falta, sin cambiar el comportamiento, en: ",
    ),
];

/// "claude-opus-5-5" → "Opus 5.5"; un agente del catálogo, su nombre ("claude-code" → "Claude
/// Code", que si no quedaba en "Code"); los demás, su id.
pub(in crate::app) fn display_name(id: &str) -> String {
    let mut agents = crate::agents::PROVIDERS.iter();
    if let Some(agent) = agents.find(|p| crate::agents::slug(p.name) == id) {
        return agent.name.to_string();
    }
    if id.starts_with("codex-")
        && let Some(model) = (crate::cli_models::codex_models().into_iter())
            .find(|m| crate::cli_models::codex_executor_id(m) == id)
    {
        return model.name;
    }
    if id.starts_with("opencode-")
        && let Some(model) = (crate::cli_models::opencode_models().into_iter())
            .find(|m| crate::cli_models::opencode_executor_id(m) == id)
    {
        return model.name;
    }
    let Some(rest) = id.strip_prefix("claude-") else {
        return id.to_string();
    };
    let mut parts = rest.split('-');
    let mut name: String = parts.next().unwrap_or_default().to_string();
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let version: Vec<&str> = parts.collect();
    if !version.is_empty() {
        name = format!("{name} {}", version.join("."));
    }
    name
}

/// El CLI de un ejecutor, para agrupar el equipo: los modelos de Claude bajo «Claude Code», los de
/// Codex bajo «Codex», los de Ollama juntos, los demás CLIs conocidos (un modelo cada uno) bajo
/// «Otros» y lo que agregaste tú, aparte.
pub(in crate::app) fn member_group(id: &str) -> String {
    let provider = || (crate::agents::PROVIDERS.iter()).any(|p| crate::agents::slug(p.name) == id);
    if id.starts_with("claude-") {
        "Claude Code".into()
    } else if id == "codex" || id.starts_with("codex-") {
        "Codex".into()
    } else if id.starts_with("opencode-") {
        "OpenCode".into()
    } else if id.starts_with("ollama-") {
        "Ollama".into()
    } else if provider() {
        "Otros".into()
    } else {
        "Tus agentes".into()
    }
}

/// El nombre de un ejecutor dentro de su grupo: el que no fija modelo, al lado de sus modelos, es
/// «Predeterminado» (usa el modelo de la config del CLI).
fn member_label(id: &str, group_size: usize) -> String {
    match id {
        "codex" if group_size > 1 => t("Predeterminado").into(),
        _ => display_name(id),
    }
}

/// El nombre de un grupo del equipo en el idioma de la ventana. `member_group` devuelve la clave en
/// español, que también ordena los grupos: por eso se traduce solo al dibujarlo.
pub(in crate::app) fn group_name(group: &str) -> String {
    match group {
        "Otros" => t("Otros").into(),
        "Tus agentes" => t("Tus agentes").into(),
        other => other.to_string(),
    }
}

/// Para qué sirve un ejecutor. Los del catálogo traen su texto en `PROVIDERS`, que se traduce al
/// dibujar; un agente propio de config.toml trae el suyo. Al planificador le llega el original.
fn use_for_of(id: &str, own: &str) -> String {
    match (crate::agents::PROVIDERS.iter()).find(|p| crate::agents::slug(p.name) == id) {
        Some(provider) => t(provider.use_for).into(),
        None => own.into(),
    }
}

/// Un chip de una fila del planificador o del equipo.
struct Chip {
    text: String,
    on: bool,
    /// Con marca (se prende y apaga) o sin ella (se elige uno).
    check: bool,
    tip: Option<String>,
}

/// Una fila con el nombre del grupo a la izquierda y sus chips a la derecha, todos de `width` y en
/// columnas: con el mismo ancho en todas las filas, las columnas se alinean entre grupos.
/// Devuelve el índice del chip tocado.
fn chip_grid(ui: &mut Ui, label: &str, chips: &[Chip], width: f32) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(GROUP_LABEL, 26.0), Sense::hover());
        ui.painter().text(
            pos2(rect.min.x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::proportional(11.5),
            faint_text(),
        );
        let columns = grid_columns(ui.available_width(), width);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(CHIP_GAP, CHIP_GAP);
            for (row, chunk) in chips.chunks(columns).enumerate() {
                ui.horizontal(|ui| {
                    for (i, chip) in chunk.iter().enumerate() {
                        let response = overlay::chip_sized(
                            ui,
                            &chip.text,
                            chip.on,
                            true,
                            chip.check,
                            Some(width),
                        );
                        let response = match &chip.tip {
                            Some(tip) => response.on_hover_text(tip),
                            None => response,
                        };
                        if response.clicked() {
                            clicked = Some(row * columns + i);
                        }
                    }
                });
            }
        });
    });
    clicked
}

/// Cuántos chips de `width` caben en `available`, con su separación. Al menos uno.
fn grid_columns(available: f32, width: f32) -> usize {
    (((available + CHIP_GAP) / (width + CHIP_GAP)).floor() as usize).max(1)
}

/// El ancho común de los chips: el del texto más largo, para que ninguno se corte.
fn grid_width(ui: &Ui, chips: &[(&str, bool)]) -> f32 {
    chips
        .iter()
        .map(|(text, check)| overlay::chip_width(ui, text, *check))
        .fold(0.0, f32::max)
}

/// El ancho de la columna con el nombre del grupo en las filas de chips.
const GROUP_LABEL: f32 = 92.0;
const CHIP_GAP: f32 = 8.0;

/// El equipo agrupado por CLI, siempre en el mismo orden. Dentro de Codex, el que usa el modelo de
/// su config va primero, como en el planificador.
fn team_groups(team: &[Member]) -> Vec<(String, Vec<&Member>)> {
    const ORDER: [&str; 6] = [
        "Claude Code",
        "Codex",
        "OpenCode",
        "Otros",
        "Ollama",
        "Tus agentes",
    ];
    let mut groups: Vec<(String, Vec<&Member>)> = Vec::new();
    for member in team {
        let group = member_group(&member.0.id);
        match groups.iter_mut().find(|(g, _)| *g == group) {
            Some((_, members)) => members.push(member),
            None => groups.push((group, vec![member])),
        }
    }
    groups.sort_by_key(|(g, _)| ORDER.iter().position(|o| o == g).unwrap_or(ORDER.len()));
    for (_, members) in &mut groups {
        members.sort_by_key(|m| m.0.id != "codex");
    }
    groups
}

/// La ronda (desde 1) en la que arranca cada subtarea: una después de las que necesita.
pub(super) fn rounds(subtasks: &[&Subtask]) -> Vec<usize> {
    let mut rounds: Vec<usize> = Vec::with_capacity(subtasks.len());
    for s in subtasks {
        let last = s.after.iter().filter_map(|&j| rounds.get(j)).max();
        rounds.push(last.map_or(1, |r| r + 1));
    }
    rounds
}

/// La ventana entera.
pub(super) fn panel(
    ui: &mut Ui,
    o: &mut Orchestrate,
    step: &Step,
    team: &[Member],
    spend: &Spend,
    out: &mut Vec<Intent>,
) {
    let current = if !o.plan.is_empty() {
        2
    } else {
        match step {
            Step::Ready(..) => 1,
            _ => 0,
        }
    };
    // La revisión grande ocupa la ventana entera mientras su subtarea siga por revisar; si ya
    // no (se aprobó, descartó o pidió cambios), se vuelve sola al plan.
    if let Some(mut inspect) = o.inspecting.take() {
        let open = matches!(
            o.plan.get(inspect.i),
            Some((_, Run::Review { branch, .. } | Run::CheckFailed { branch, .. }))
                if *branch == inspect.branch
        );
        if open {
            super::review::panel(ui, o, &mut inspect, out);
            o.inspecting = Some(inspect);
            return;
        }
    }
    header(ui, o, out);
    stepper(ui, current);
    overlay::divider(ui);

    // El cuerpo cambia de scroll en cada paso: al pasar al plan, arranca desde arriba.
    let id = egui::Id::unique(("orquestador", current));
    let body = |ui: &mut Ui, (o, out): &mut (&mut Orchestrate, &mut Vec<Intent>)| {
        if !o.plan.is_empty() {
            running(ui, o, spend, out);
        } else {
            match step {
                Step::Writing => writing(ui, o, team, out),
                Step::Planning => planning(ui, o, out),
                Step::Ready(subtasks, offered, note, files) => {
                    let files = files.as_deref();
                    review(ui, o, subtasks, offered, team, note, files, out)
                }
                Step::Failed(e) => failed(ui, e),
            }
        }
    };
    let foot = |ui: &mut Ui, (o, out): &mut (&mut Orchestrate, &mut Vec<Intent>)| {
        footer(ui, o, step, team, out)
    };
    overlay::body_and_footer(ui, id, TOP, &mut (o, out), body, foot);
}

/// Arriba de todo, una pastilla por proyecto (la del que se ve, marcada) con su estado, y una ×
/// en las que no tienen un plan en curso. Solo con más de un proyecto: con uno, el encabezado ya
/// dice cuál es.
pub(super) fn project_tabs(ui: &mut Ui, tabs: &[ProjectTab], shown: usize, out: &mut Vec<Intent>) {
    if tabs.len() < 2 {
        return;
    }
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(PAD, 8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
                for (k, tab) in tabs.iter().enumerate() {
                    let text = match tab.status {
                        Some(status) => format!("{}  ·  {status}", tab.name),
                        None => tab.name.clone(),
                    };
                    let chip = overlay::chip(ui, &text, k == shown, true, false);
                    if chip.on_hover_text(&tab.path).clicked() {
                        out.push(Intent::Switch(k));
                    }
                    if tab.closable {
                        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 26.0), Sense::hover());
                        let rect = Rect::from_center_size(rect.center(), vec2(18.0, 18.0));
                        let id = ui.scope_id().with(("cerrar-proyecto", k));
                        let close = chrome::icon_button(ui, rect, id, Icon::Close);
                        if close.on_hover_text(t("Cerrar este proyecto")).clicked() {
                            out.push(Intent::CloseProject(k));
                        }
                    }
                    ui.add_space(6.0);
                }
            });
        });
    overlay::divider(ui);
}

fn header(ui: &mut Ui, o: &Orchestrate, out: &mut Vec<Intent>) {
    // Solo el nombre del repo: la ruta completa queda al pasar el mouse.
    let repo = super::super::folder_name(&o.dir);
    let top = overlay::header(
        ui,
        t("Orquestador"),
        &repo,
        t("Cerrar (Esc). El plan se conserva mientras Orion siga abierto."),
    );
    top.subtitle.on_hover_text(o.dir.display().to_string());
    if top.close {
        out.push(Intent::Close);
    }
}

/// ① Tarea ─ ② Plan ─ ③ Seguimiento, con la línea que avanza.
fn stepper(ui: &mut Ui, current: usize) {
    const STEPS: [&str; 3] = ["Tarea", "Plan", "Seguimiento"];
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let inner = rect.shrink2(vec2(PAD as f32, 0.0));
    let each = (inner.width() - 16.0) / 3.0;
    let at = ui.ctx().animate_value_with_time(
        egui::Id::unique("orquestador-paso"),
        current as f32,
        0.12,
    );
    for (i, &name) in STEPS.iter().enumerate() {
        let x = inner.min.x + i as f32 * (each + 8.0);
        let bar = Rect::from_min_size(pos2(x, inner.max.y - 9.0), vec2(each, 3.0));
        ui.painter().rect_filled(bar, 2.0, tint(0.09));
        let filled = (at - i as f32 + 1.0).clamp(0.0, 1.0);
        if filled > 0.0 {
            let part = Rect::from_min_size(bar.min, vec2(each * filled, 3.0));
            ui.painter().rect_filled(part, 2.0, tint(0.75));
        }
        let done = i < current;
        let color = if i == current {
            theme().fg
        } else if done {
            dim_text()
        } else {
            faint_text()
        };
        let circle = pos2(x + 8.0, inner.min.y + 13.0);
        if done {
            draw_icon_size(ui, Icon::Check, circle, dim_text(), 13.0);
        } else {
            ui.painter()
                .circle_stroke(circle, 7.5, Stroke::new(1.0, color));
            overlay::centered(
                ui.painter(),
                circle,
                &(i + 1).to_string(),
                medium(10.0),
                color,
            );
        }
        let text = Rect::from_min_max(
            pos2(x + 22.0, circle.y - 9.0),
            pos2(x + each, circle.y + 9.0),
        );
        overlay::line_at(ui.painter(), text, t(name), medium(12.0), color);
    }
}

/// El título de una sección, con una aclaración al lado.
fn section(ui: &mut Ui, title: &str, hint: &str) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(medium(12.5)).color(theme().fg));
        ui.label(RichText::new(hint).size(11.5).color(faint_text()));
    });
}

/// El título de una ronda, con su «Aprobar sola» a la derecha.
fn round_section(
    ui: &mut Ui,
    title: &str,
    hint: &str,
    round: usize,
    auto: bool,
    out: &mut Vec<Intent>,
) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(medium(12.5)).color(theme().fg));
        ui.label(RichText::new(hint).size(11.5).color(faint_text()));
        right(ui, |ui| {
            let chip = overlay::chip(ui, t("Aprobar sola"), auto, true, true);
            let tip = t(
                "Sus subtareas se aprueban sin esperarte apenas el agente hace commit y termina de contestar, sin cerrarlo, si pasa la comprobación (.orion/check). La que falle queda para revisar y solo detiene a las que dependen de ella.",
            );
            if chip.on_hover_text(tip).clicked() {
                out.push(Intent::Auto(round, !auto));
            }
        });
    });
}

fn note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(11.5).color(faint_text()));
}

/// Una tarjeta: fondo apenas elevado y borde que se aclara al pasar el mouse.
fn card<R>(ui: &mut Ui, accent: Option<Color32>, content: impl FnOnce(&mut Ui) -> R) -> R {
    let mut frame = egui::Frame::new()
        .fill(tint(0.028))
        .stroke(Stroke::new(1.0, border()))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .begin(ui);
    frame
        .content_ui
        .set_width(frame.content_ui.available_width());
    let inner = content(&mut frame.content_ui);
    let response = frame.allocate_space(ui);
    let hovered = ui.rect_contains_pointer(response.rect);
    if hovered {
        frame.frame.stroke.color = tint(0.20);
    }
    if let Some(color) = accent {
        frame.frame.stroke.color = mix(panel_fill(), color, if hovered { 0.6 } else { 0.4 });
    }
    frame.paint(ui);
    inner
}

fn writing(ui: &mut Ui, o: &mut Orchestrate, team: &[Member], out: &mut Vec<Intent>) {
    // Se consume antes de la caja: si no, ⌘/Ctrl+Enter también metería una línea.
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
        && plan_blocker(o, team).is_none()
    {
        out.push(Intent::Plan);
    }

    ui.label(
        RichText::new(t("¿Qué quieres lograr?"))
            .font(medium(14.0))
            .color(theme().fg),
    );
    note(
        ui,
        t(
            "La tarea se divide en partes, tú apruebas el plan y cada agente trabaja en su propia pestaña y rama.",
        ),
    );
    let id = egui::Id::unique("orquestador-tarea");
    let focused = ui.memory(|m| m.has_focus(id));
    let focus = ui
        .ctx()
        .animate_bool_with_time(id.with("foco"), focused, 0.08);
    // Con el foco en la tarea, una imagen pegada va a su lista; el campo no la muestra.
    if focused {
        let pasted = ui.input_mut(|i| {
            let mut found = Vec::new();
            i.events.retain(|e| match e {
                egui::Event::PasteImage(image) => {
                    found.push(image.clone());
                    false
                }
                _ => true,
            });
            found
        });
        out.extend(pasted.into_iter().map(Intent::Paste));
    }
    egui::Frame::new()
        .fill(tint(0.028))
        .stroke(Stroke::new(1.0, tint(0.14 + 0.22 * focus)))
        .corner_radius(10.0)
        .inner_margin(12)
        .show(ui, |ui| {
            let hint = RichText::new(t(
                "Describe el resultado que esperas. Cuanto más concreto (archivos, comportamiento, cómo probarlo), mejor será el plan.",
            ))
            .size(13.5)
            .color(faint_text());
            let edit = egui::TextEdit::multiline(&mut o.task)
                .id(id)
                .hint_text(hint)
                .font(FontId::proportional(13.5))
                .frame(egui::Frame::NONE)
                .desired_rows(4)
                .desired_width(f32::INFINITY);
            let edit = ui.add(edit);
            if ui.memory(|m| m.focused().is_none()) {
                edit.request_focus();
            }
        });
    if !o.images.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (k, path) in o.images.iter().enumerate() {
                let name = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned();
                overlay::badge(ui, &name, dim_text()).on_hover_text(path.display().to_string());
                let (rect, _) = ui.allocate_exact_size(vec2(18.0, 26.0), Sense::hover());
                let rect = Rect::from_center_size(rect.center(), vec2(18.0, 18.0));
                let id = ui.scope_id().with(("quitar-imagen", k));
                let close = chrome::icon_button(ui, rect, id, Icon::Close);
                if close.on_hover_text(t("Quitar esta imagen")).clicked() {
                    out.push(Intent::RemoveImage(k));
                }
            }
        });
    }
    ui.horizontal(|ui| {
        ui.set_height(26.0);
        note(ui, t("Empezar con:"));
        for (name, text) in EXAMPLES {
            let (name, text) = (t(name), t(text));
            if overlay::chip(ui, name, false, true, false).clicked() {
                // Lo que ya escribiste no se pierde: va después del encabezado.
                if !o.task.starts_with(text) {
                    o.task = format!("{text}{}", o.task);
                }
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
    });

    section(
        ui,
        t("Planificador"),
        t("analiza el repo y arma el plan, sin cambiar código"),
    );
    // Solo los instalados: si el elegido desaparece, pasa al primero que haya.
    let available = crate::orchestrator::planners(&o.favorites);
    if !available.contains(&o.planner_model)
        && let Some(&first) = available.first()
    {
        o.planner_model = first;
    }
    // Primero el CLI y después sus modelos: todos juntos eran una docena de chips sin orden.
    let all = all_planners();
    let groups: Vec<&[usize]> = available
        .chunk_by(|&a, &b| all[a].group == all[b].group)
        .collect();
    // Al lado de sus modelos, el que no fija ninguno es el de la config del CLI.
    let model_name = |i: usize, group_size: usize| match all[i].model {
        None if group_size > 1 => t("Predeterminado"),
        _ => all[i].name.as_str(),
    };
    let team_groups = team_groups(team);
    // Un solo ancho para todos los chips de la ventana: las columnas quedan alineadas entre filas.
    let mut texts: Vec<(String, bool)> = Vec::new();
    for group in &groups {
        texts.push((all[group[0]].group.to_string(), false));
        texts.extend(
            group
                .iter()
                .map(|&i| (model_name(i, group.len()).to_string(), false)),
        );
    }
    for (_, members) in &team_groups {
        texts.extend((members.iter()).map(|m| (member_label(&m.0.id, members.len()), true)));
    }
    let borrowed: Vec<(&str, bool)> = texts.iter().map(|(t, c)| (t.as_str(), *c)).collect();
    let width = grid_width(ui, &borrowed);

    if groups.len() > 1 {
        let chips: Vec<Chip> = (groups.iter())
            .map(|group| Chip {
                text: all[group[0]].group.to_string(),
                on: all[o.planner_model].group == all[group[0]].group,
                check: false,
                tip: None,
            })
            .collect();
        if let Some(k) = chip_grid(ui, "CLI", &chips, width)
            && !chips[k].on
        {
            o.planner_model = groups[k][0];
            o.chosen = Some(all[groups[k][0]].id.clone());
        }
    }
    let current = groups
        .iter()
        .find(|g| all[g[0]].group == all[o.planner_model].group);
    if let Some(group) = current {
        let label = if groups.len() > 1 {
            t("Modelo")
        } else {
            all[group[0]].group
        };
        let chips: Vec<Chip> = (group.iter())
            .map(|&i| Chip {
                text: model_name(i, group.len()).to_string(),
                on: o.planner_model == i,
                check: false,
                tip: Some(all[i].about.clone()),
            })
            .collect();
        if let Some(k) = chip_grid(ui, label, &chips, width) {
            o.planner_model = group[k];
            o.chosen = Some(all[group[k]].id.clone());
        }
    }
    note(
        ui,
        if available.is_empty() {
            t(
                "No encuentro ningún planificador: instala Claude Code, Gemini CLI, Codex, Qwen Code o Antigravity CLI.",
            )
        } else {
            &all[o.planner_model].about
        },
    );

    section(ui, t("Equipo"), t("quiénes pueden recibir subtareas"));
    let on = |o: &Orchestrate, m: &Member| m.1.is_none() && !o.excluded.contains(&m.0.id);
    let active = team.iter().filter(|m| on(o, m)).count();
    for (group, members) in &team_groups {
        let chips: Vec<Chip> = (members.iter())
            .map(|member| {
                let (executor, _) = member;
                let selected = on(o, member);
                // El último que queda no se puede apagar: alguien tiene que hacer el trabajo.
                let use_for = use_for_of(&executor.id, &executor.use_for);
                let tip = if selected && active == 1 {
                    format!(
                        "{use_for}\n\n{}",
                        t("Debe quedar al menos un agente activo.")
                    )
                } else {
                    format!("{use_for}\n\n{}", executor.command)
                };
                Chip {
                    text: member_label(&executor.id, members.len()),
                    on: selected,
                    check: true,
                    tip: Some(tip),
                }
            })
            .collect();
        if let Some(k) = chip_grid(ui, &group_name(group), &chips, width) {
            let id = &members[k].0.id;
            if !chips[k].on {
                o.excluded.remove(id);
            } else if active > 1 {
                o.excluded.insert(id.clone());
            }
        }
    }
    if team.is_empty() {
        note(
            ui,
            t("No hay ningún agente instalado: agrégalos en Configuración → Agentes."),
        );
    }
    ui.horizontal(|ui| {
        if Button::new(t("Añadir otro agente"), Kind::Ghost)
            .icon(Icon::Plus)
            .small()
            .show(ui)
            .on_hover_text(t(
                "Abre Configuración → Agentes para sumar agentes al equipo (OpenCode, Codex, Gemini…).",
            ))
            .clicked()
        {
            out.push(Intent::EditConfig);
        }
    });
}

/// Por qué no se puede planificar todavía; None = se puede.
fn plan_blocker(o: &Orchestrate, team: &[Member]) -> Option<&'static str> {
    if o.task.trim().is_empty() && o.images.is_empty() {
        Some(t("Escribe la tarea para continuar"))
    } else if !team
        .iter()
        .any(|m| m.1.is_none() && !o.excluded.contains(&m.0.id))
    {
        Some(t("No hay ningún agente disponible en el equipo"))
    } else if !crate::orchestrator::planners(&o.favorites).contains(&o.planner_model) {
        Some(t("No hay ningún planificador instalado"))
    } else {
        None
    }
}

fn planning(ui: &mut Ui, o: &Orchestrate, out: &mut Vec<Intent>) {
    let _ = out;
    let time = ui.input(|i| i.time);
    let seconds = o.started.map_or(0, |s| s.elapsed().as_secs());
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
        spinner(ui, rect.center(), 11.0, theme().fg, time);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let planner = &all_planners()[o.planner_model].name;
            ui.label(
                RichText::new(tf(
                    "{planner} está analizando el repo",
                    &[("planner", planner.as_str())],
                ))
                    .font(medium(14.0))
                    .color(theme().fg),
            );
            note(
                ui,
                &tf(
                    "{min}:{seg} · Suele tardar un par de minutos. Puedes cerrar esta ventana; seguirá en curso.",
                    &[
                        ("min", &(seconds / 60).to_string()),
                        ("seg", &format!("{:02}", seconds % 60)),
                    ],
                ),
            );
        });
    });
    section(ui, t("Tarea"), "");
    card(ui, None, |ui| {
        ui.label(RichText::new(o.task.trim()).size(12.5).color(dim_text()));
    });
    ui.add_space(6.0);
    // Donde van a aparecer las subtareas, latiendo de a una.
    for (n, width) in [0.46, 0.62, 0.38].into_iter().enumerate() {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        let wave = ((time * 2.4 - n as f64 * 0.7).sin() * 0.5 + 0.5) as f32;
        ui.painter().rect(
            rect,
            10.0,
            tint(0.015 + 0.02 * wave),
            Stroke::new(1.0, tint(0.08)),
            StrokeKind::Inside,
        );
        let ghost = tint(0.06 + 0.06 * wave);
        ui.painter()
            .circle_filled(pos2(rect.min.x + 22.0, rect.center().y), 9.0, ghost);
        let bar = Rect::from_min_size(
            pos2(rect.min.x + 44.0, rect.center().y - 5.0),
            vec2(rect.width() * width, 10.0),
        );
        ui.painter().rect_filled(bar, 5.0, ghost);
    }
    ui.ctx().request_repaint_after(SPINNER_FRAME);
}

/// Un arco que gira.
fn spinner(ui: &Ui, center: Pos2, radius: f32, color: Color32, time: f64) {
    ui.painter()
        .circle_stroke(center, radius, Stroke::new(2.0, tint(0.10)));
    let start = (time * 4.5) as f32;
    let sweep = 1.8 + 0.9 * (time * 2.0).sin() as f32;
    let points: Vec<Pos2> = (0..=24)
        .map(|i| {
            let angle = start + sweep * i as f32 / 24.0;
            center + radius * vec2(angle.cos(), angle.sin())
        })
        .collect();
    ui.painter()
        .add(egui::Shape::line(points, Stroke::new(2.0, color)));
}

/// El número de una subtarea en su círculo. Devuelve dónde quedó.
fn number(ui: &mut Ui, n: usize) -> Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
    ui.painter().circle(
        rect.center(),
        10.5,
        tint(0.06),
        Stroke::new(1.0, tint(0.16)),
    );
    overlay::centered(
        ui.painter(),
        rect.center(),
        &n.to_string(),
        medium(11.0),
        theme().fg,
    );
    rect
}

/// Ancho de cada carril del grafo, y lo que queda entre el último y las tarjetas.
const LANE: f32 = 12.0;
const LANE_GAP: f32 = 6.0;

/// Cómo se dibuja una línea del grafo.
enum Line {
    Solid(Color32),
    /// Punteada y en movimiento: la dependencia sigue trabajando.
    Moving(Color32),
}

/// La línea que sale de una subtarea lanzada, según cómo va.
fn line(run: &Run, title: &str) -> Line {
    let (_, color, why) = status(run, title);
    match run {
        _ if why.is_some() => Line::Solid(color),
        Run::Working { .. } => Line::Moving(color),
        Run::Waiting => Line::Solid(color.gamma_multiply(0.5)),
        _ => Line::Solid(color),
    }
}

/// El grafo de dependencias (al estilo `git log --graph`) en el margen izquierdo de las tarjetas.
/// Mientras se pintan se anota dónde quedó cada una; las líneas van al final, encima.
struct Graph {
    edges: Vec<Edge>,
    lanes: usize,
    len: usize,
}

/// La `Ui` de las tarjetas (corrida a la derecha del margen) y, por subtarea, el centro de su
/// círculo y el rect de su tarjeta.
type Cards = (Ui, Vec<(Pos2, Rect)>);

/// El rect de la tarjeta que se acaba de pintar, que empezó en `top`.
fn card_rect(ui: &Ui, top: f32) -> Rect {
    Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.min_rect().max.y)
}

impl Graph {
    fn new(subtasks: &[&Subtask], rounds: &[usize]) -> Self {
        let (edges, lanes) = graph::edges(subtasks, &graph::screen_order(rounds));
        let len = subtasks.len();
        Self { edges, lanes, len }
    }

    /// Reserva el margen: las tarjetas se pintan en la `Ui` que devuelve.
    fn margin(&self, ui: &mut Ui) -> Cards {
        let margin = if self.lanes == 0 {
            0.0
        } else {
            self.lanes as f32 * LANE + LANE_GAP
        };
        let mut rect = ui.available_rect_before_wrap();
        rect.min.x += margin;
        let cards = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        (cards, vec![(Pos2::ZERO, Rect::NOTHING); self.len])
    }

    /// Da por pintadas las tarjetas y dibuja las líneas; `style(origen)` dice cómo va cada una.
    fn finish(&self, ui: &mut Ui, (cards, at): Cards, style: impl Fn(usize) -> Line) {
        ui.advance_cursor_after_rect(cards.min_rect());
        // Al pasar el mouse por una tarjeta se destacan ella, sus vecinas y las líneas entre ellas.
        let hovered = at.iter().position(|(_, r)| ui.rect_contains_pointer(*r));
        let near = |i: usize| {
            hovered.is_none_or(|h| {
                i == h
                    || (self.edges.iter())
                        .any(|e| (e.from, e.to) == (h, i) || (e.to, e.from) == (h, i))
            })
        };
        let painter = ui.painter();
        for (i, (_, rect)) in at.iter().enumerate() {
            if !near(i) {
                painter.rect_filled(*rect, 10.0, panel_fill().gamma_multiply(0.55));
            }
        }

        let time = ui.input(|i| i.time) as f32;
        let mut moving = false;
        let left = cards.max_rect().min.x;
        for e in &self.edges {
            let (Some(&(a, _)), Some(&(b, _))) = (at.get(e.from), at.get(e.to)) else {
                continue;
            };
            let lit = hovered.is_some_and(|h| h == e.from || h == e.to);
            let (color, dashed) = match style(e.from) {
                Line::Solid(c) => (c, false),
                Line::Moving(c) => (c, true),
            };
            let (color, width) = match hovered {
                None => (color, 1.5),
                Some(_) if lit => (color, 2.0),
                Some(_) => (color.gamma_multiply(0.25), 1.5),
            };
            let stroke = Stroke::new(width, color);
            let points = path(a, b, left - LANE_GAP - LANE / 2.0 - e.lane as f32 * LANE);
            if dashed {
                moving = true;
                let offset = (time * 16.0).rem_euclid(8.0);
                painter.extend(egui::Shape::dashed_line_with_offset(
                    &points,
                    stroke,
                    &[4.0],
                    &[4.0],
                    offset,
                ));
            } else {
                painter.add(egui::Shape::line(points, stroke));
            }
        }
        if moving {
            ui.ctx().request_repaint_after(SPINNER_FRAME);
        }
    }
}

/// El trazo de una línea del grafo: sale del círculo `a` hacia la izquierda, baja (o sube) por el
/// carril en `x` con las esquinas curvas y entra al círculo `b`.
fn path(a: Pos2, b: Pos2, x: f32) -> Vec<Pos2> {
    // Del borde de cada círculo, no de su centro.
    let (a, b) = (a - vec2(11.0, 0.0), b - vec2(11.0, 0.0));
    let r = 7.0_f32.min((b.y - a.y).abs() / 2.0);
    let dy = r * (b.y - a.y).signum();
    let corner = |from: Pos2, at: Pos2, to: Pos2| {
        egui::epaint::QuadraticBezierShape::from_points_stroke(
            [from, at, to],
            false,
            Color32::TRANSPARENT,
            Stroke::NONE,
        )
        .flatten(Some(0.2))
    };
    let mut points = vec![a];
    points.extend(corner(pos2(x + r, a.y), pos2(x, a.y), pos2(x, a.y + dy)));
    points.extend(corner(pos2(x, b.y - dy), pos2(x, b.y), pos2(x + r, b.y)));
    points.push(b);
    points
}

/// El botón que muestra el ejecutor de una subtarea y deja cambiarlo.
fn executor_menu(
    ui: &mut Ui,
    i: usize,
    current: &str,
    offered: &[String],
    team: &[Member],
    out: &mut Vec<Intent>,
) {
    let name = display_name(current);
    let galley = ui.painter().layout_no_wrap(name, medium(12.0), theme().fg);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 36.0, 28.0), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() || open,
        0.06,
    );
    ui.painter().rect(
        rect,
        8.0,
        tint(0.055 + 0.055 * hover),
        Stroke::new(1.0, tint(0.13 + 0.12 * hover)),
        StrokeKind::Inside,
    );
    let pos = pos2(rect.min.x + 12.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, theme().fg);
    draw_icon_size(
        ui,
        Icon::Chevron,
        pos2(rect.max.x - 13.0, rect.center().y),
        mix(faint_text(), theme().fg, hover),
        13.0,
    );
    let response = response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(t("Cambiar el agente de esta subtarea"));

    egui::Popup::menu(&response)
        .align(egui::RectAlign::BOTTOM_END)
        .gap(6.0)
        .show(|ui| {
            ui.set_width(330.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            for id in offered {
                let use_for = (team.iter())
                    .find(|m| m.0.id == *id)
                    .map_or(String::new(), |m| use_for_of(&m.0.id, &m.0.use_for));
                let (rect, row) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
                let selected = id == current;
                if selected || row.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        7.0,
                        tint(if row.hovered() { 0.11 } else { 0.07 }),
                    );
                }
                let line = |y: f32| {
                    Rect::from_min_max(
                        pos2(rect.min.x + 12.0, y - 9.0),
                        pos2(rect.max.x - 28.0, y + 9.0),
                    )
                };
                overlay::line_at(
                    ui.painter(),
                    line(rect.min.y + 15.0),
                    &display_name(id),
                    medium(12.5),
                    theme().fg,
                );
                overlay::line_at(
                    ui.painter(),
                    line(rect.min.y + 32.0),
                    &use_for,
                    FontId::proportional(11.0),
                    faint_text(),
                );
                if selected {
                    let at = pos2(rect.max.x - 15.0, rect.center().y);
                    draw_icon_size(ui, Icon::Check, at, theme().fg, 14.0);
                }
                if row
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(use_for.as_str())
                    .clicked()
                {
                    out.push(Intent::Pick(i, id.clone()));
                    ui.close();
                }
            }
        });
}

/// El círculo de una subtarea del plan en revisión: el primer clic lo elige y el segundo, en otro,
/// pone o quita la dependencia entre ambos.
fn link_circle(
    ui: &mut Ui,
    o: &mut Orchestrate,
    subtasks: &[Subtask],
    i: usize,
    out: &mut Vec<Intent>,
) -> Pos2 {
    let rect = number(ui, i + 1);
    let from = o.linking.filter(|&a| a != i);
    // Se prueba sobre una copia: lo que formaría un ciclo ni se puede elegir.
    let allowed = from.is_none_or(|a| toggle_dependency(&mut subtasks.to_vec(), a, i).is_some());
    let sense = if allowed {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(("circulo", i)), sense);
    if o.linking == Some(i) || (allowed && (response.hovered() || response.has_focus())) {
        ui.painter()
            .circle_stroke(rect.center(), 11.0, Stroke::new(2.0, theme().accent()));
    }
    let tip: String = match from {
        _ if o.linking == Some(i) => t("Clic para cancelar").into(),
        None => t("Clic aquí y luego en otro círculo para poner o quitar una dependencia").into(),
        Some(_) if !allowed => t("No se puede: se formaría un ciclo").into(),
        Some(a) if subtasks[i].after.contains(&a) || subtasks[a].after.contains(&i) => tf(
            "Quitar la dependencia entre #{a} y #{b}",
            &[("a", &(a + 1).to_string()), ("b", &(i + 1).to_string())],
        ),
        Some(a) => tf(
            "Que #{a} vaya después de #{b}",
            &[("a", &(i + 1).to_string()), ("b", &(a + 1).to_string())],
        ),
    };
    let cursor = if allowed {
        CursorIcon::PointingHand
    } else {
        CursorIcon::NotAllowed
    };
    if response
        .on_hover_cursor(cursor)
        .on_hover_text(tip)
        .clicked()
    {
        match o.linking {
            None => o.linking = Some(i),
            Some(a) if a == i => o.linking = None,
            Some(a) => out.push(Intent::Link(a, i)),
        }
        ui.ctx().request_repaint();
    }
    rect.center()
}

/// El título y el prompt de una subtarea, para cambiarlos, de cuáles depende (eso decide en qué
/// ronda arranca) y el botón para quitarla.
fn editor(ui: &mut Ui, id: u32, i: usize, subtasks: &[Subtask], out: &mut Vec<Intent>) {
    let s = &subtasks[i];
    let (mut title, mut prompt) = (s.title.clone(), s.prompt.clone());
    let field = |ui: &mut Ui, edit: egui::TextEdit| {
        egui::Frame::new()
            .fill(panel_fill())
            .stroke(Stroke::new(1.0, border()))
            .corner_radius(8.0)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.add(edit.frame(egui::Frame::NONE).desired_width(f32::INFINITY))
            })
            .inner
            .changed()
    };
    ui.add_space(4.0);
    let name = egui::TextEdit::singleline(&mut title)
        .id(egui::Id::unique(("orquestador-titulo", id)))
        .hint_text(t("Título (da nombre a la rama)"))
        .char_limit(40)
        .font(FontId::proportional(13.0));
    let mut changed = field(ui, name);
    let text = egui::TextEdit::multiline(&mut prompt)
        .id(egui::Id::unique(("orquestador-prompt", id)))
        .hint_text(t(
            "Qué tiene que hacer el agente, que no ve las otras subtareas",
        ))
        .desired_rows(4)
        .font(FontId::proportional(12.5));
    changed |= field(ui, text);
    if changed {
        out.push(Intent::Edit(i, title, prompt));
    }
    if subtasks.len() > 1 {
        note(
            ui,
            t("Empieza después de (sin marcar ninguna, empieza al lanzar):"),
        );
        ui.horizontal_wrapped(|ui| {
            for (j, other) in subtasks.iter().enumerate().filter(|&(j, _)| j != i) {
                let mut on = s.after.contains(&j);
                let label = format!("#{} {}", j + 1, other.title);
                let check = egui::Checkbox::new(&mut on, label);
                let response = ui.add_enabled(can_wait_for(subtasks, i, j), check);
                if response
                    .on_disabled_hover_text(t("No se puede: se formaría un ciclo"))
                    .changed()
                {
                    out.push(Intent::Link(j, i));
                }
            }
        });
    }
    if subtasks.len() > 1
        && Button::new(t("Quitar subtarea"), Kind::Danger)
            .icon(Icon::Trash)
            .small()
            .show(ui)
            .clicked()
    {
        out.push(Intent::Remove(i));
    }
}

#[allow(clippy::too_many_arguments)]
fn review(
    ui: &mut Ui,
    o: &mut Orchestrate,
    subtasks: &[Subtask],
    offered: &[String],
    team: &[Member],
    availability: &str,
    files: Option<&FileGraph>,
    out: &mut Vec<Intent>,
) {
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)) {
        out.push(Intent::Launch);
    }
    let refs: Vec<&Subtask> = subtasks.iter().collect();
    let rounds = rounds(&refs);
    let total = rounds.iter().copied().max().unwrap_or(1);
    let graph = Graph::new(&refs, &rounds);
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    ui.label(
        RichText::new(tf(
            "{subtareas} en {rondas}",
            &[
                (
                    "subtareas",
                    &plural(subtasks.len(), t("subtarea"), t("subtareas")),
                ),
                ("rondas", &plural(total, t("ronda"), t("rondas"))),
            ],
        ))
        .font(medium(14.0))
        .color(theme().fg),
    );
    note(
        ui,
        t(
            "Cada subtarea abre una pestaña con su propia rama. Antes de lanzar puedes editarlas; haz clic en un círculo y luego en otro para poner o quitar una dependencia.",
        ),
    );
    if let Some(a) = o.linking {
        let a = a + 1;
        note(
            ui,
            &tf(
                "Elige otro círculo para unirlo con #{a} (Esc cancela).",
                &[("a", &a.to_string())],
            ),
        );
    }

    for (a, b, why) in clashes(subtasks, files) {
        card(ui, Some(theme().ansi[3]), |ui| {
            ui.horizontal(|ui| {
                ui.set_height(28.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let chain = Button::new(t("Encadenar"), Kind::Secondary)
                        .small()
                        .show(ui);
                    let tip = tf(
                        "Que #{a} vaya después de #{b}",
                        &[("a", &(b + 1).to_string()), ("b", &(a + 1).to_string())],
                    );
                    if chain.on_hover_text(tip).clicked() {
                        out.push(Intent::Link(a, b));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let text = tf(
                            "{a} y {b} {why}",
                            &[
                                ("a", &(a + 1).to_string()),
                                ("b", &(b + 1).to_string()),
                                ("why", &why.to_string()),
                            ],
                        );
                        let label = RichText::new(&text).size(12.5).color(theme().fg);
                        ui.add(egui::Label::new(label).truncate())
                            .on_hover_text(text);
                    });
                });
            });
        });
    }

    let mut cards = graph.margin(ui);
    let (parent, ui) = (ui, &mut cards.0);
    for round in 1..=total {
        let members: Vec<usize> = (0..subtasks.len())
            .filter(|&i| rounds[i] == round)
            .collect();
        let title = tf("Ronda {n}", &[("n", &round.to_string())]);
        let hint = match (round, members.len()) {
            (1, 1) => t("empieza al lanzar"),
            (1, _) => t("empiezan juntas al lanzar"),
            (_, 1) => t("empieza sola cuando esté listo lo que necesita"),
            _ => t("empiezan solas cuando esté listo lo que necesitan"),
        };
        let auto = members.iter().all(|&i| subtasks[i].auto);
        round_section(ui, &title, hint, round, auto, out);
        for i in members {
            let s = &subtasks[i];
            let top = ui.cursor().min.y;
            card(ui, None, |ui| {
                let open = o.expanded == Some(i);
                ui.horizontal(|ui| {
                    ui.set_height(28.0);
                    cards.1[i].0 = link_circle(ui, o, subtasks, i, out);
                    ui.add_space(2.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        executor_menu(ui, i, &s.executor, offered, team, out);
                        let text = if open { t("Cerrar") } else { t("Editar") };
                        if Button::new(text, Kind::Ghost).small().show(ui).clicked() {
                            o.open_editor((!open).then_some(i));
                        }
                        if !s.after.is_empty() {
                            overlay::badge(ui, &super::after_text(&s.after), dim_text());
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let title =
                                RichText::new(&s.title).font(medium(13.5)).color(theme().fg);
                            ui.add(egui::Label::new(title).truncate());
                        });
                    });
                });
                if open {
                    editor(ui, o.editor, i, subtasks, out);
                }
            });
            cards.1[i].1 = card_rect(ui, top);
        }
    }
    graph.finish(parent, cards, |_| Line::Solid(dim_text()));
    let ui = parent;
    ui.add_space(4.0);
    let full = subtasks.len() >= MAX_SUBTASKS;
    let add = Button::new(t("Agregar subtarea"), Kind::Secondary)
        .icon(Icon::Plus)
        .small()
        .enabled(!full)
        .show(ui);
    if add.clicked() {
        out.push(Intent::Add);
    }
    if full {
        add.on_hover_text(tf(
            "Un plan admite hasta {n} subtareas",
            &[("n", &MAX_SUBTASKS.to_string())],
        ));
    }
    // ponytail: se lee en cada frame (es un archivo chico) y así se ve lo recién editado.
    if let Some(common) = project_instructions(&o.dir) {
        let title = RichText::new(t("Instrucciones comunes"))
            .font(medium(12.5))
            .color(theme().fg);
        egui::CollapsingHeader::new(title)
            .id_salt("instrucciones")
            .show(ui, |ui| {
                note(
                    ui,
                    &tf(
                        "Van al final de cada prompt. Se editan en {archivo}.",
                        &[("archivo", INSTRUCTIONS_FILE)],
                    ),
                );
                note(ui, &common);
            });
    }
    note(
        ui,
        t(
            "Al lanzar, esta ventana se cierra. Para seguir el avance, vuelve a abrir el orquestador.",
        ),
    );
    if !availability.is_empty() {
        note(ui, availability);
    }
}

fn failed(ui: &mut Ui, error: &str) {
    card(ui, Some(theme().ansi[1]), |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
            draw_icon_size(
                ui,
                Icon::AlertTriangle,
                rect.center(),
                theme().ansi[1],
                18.0,
            );
            ui.label(
                RichText::new(t("No se pudo crear el plan"))
                    .font(medium(14.0))
                    .color(theme().fg),
            );
        });
        ui.add(egui::Label::new(RichText::new(error).size(12.5).color(dim_text())).wrap());
    });
    note(ui, t("Tu texto se conserva. Puedes reintentar o editarlo."));
}

/// La primera letra en mayúscula: los motivos se escriben para ir en medio de una frase.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// El estado de una subtarea lanzada: la etiqueta corta, su color y el motivo si hay problema.
fn status(run: &Run, title: &str) -> (&'static str, Color32, Option<String>) {
    let (text, bad) = run.label(title);
    match run {
        _ if bad => (
            t("Necesita atención"),
            theme().ansi[1],
            Some(capitalized(&text)),
        ),
        Run::Waiting => (t("En espera"), dim_text(), None),
        Run::Working { .. } => (t("Trabajando"), theme().fg, None),
        Run::Checking { .. } => (t("Comprobando"), theme().fg, None),
        Run::Review { .. } => (t("Por revisar"), theme().ansi[3], None),
        _ => (t("Lista"), theme().fg, None),
    }
}

/// La primera ronda con alguna subtarea que no terminó bien; `None` si todas lo hicieron.
fn active_round(rounds: &[usize], runs: &[&Run]) -> Option<usize> {
    (rounds.iter().zip(runs))
        .filter(|(_, run)| !run.succeeded())
        .map(|(&round, _)| round)
        .min()
}

/// Qué le falta a una subtarea en espera: "Espera a #2 (trabajando, 4 min) y #3 (en espera)".
/// Cada dependencia es su índice en el plan, cómo va y cuánto lleva su agente, si se sabe.
fn waiting_text<'a>(deps: impl IntoIterator<Item = (usize, &'a Run, Option<Duration>)>) -> String {
    let mut pending: Vec<String> = (deps.into_iter())
        .filter(|(_, run, _)| !run.succeeded())
        .map(|(i, run, time)| {
            let state = match run {
                Run::Working { .. } => match time {
                    Some(time) => tf(
                        "trabajando, {tiempo}",
                        &[("tiempo", &elapsed(time).to_string())],
                    ),
                    None => t("trabajando").into(),
                },
                Run::Waiting => t("en espera").into(),
                Run::Checking { .. } => t("comprobando").into(),
                Run::Review { .. } => t("por revisar").into(),
                Run::Blocked(_) => t("bloqueada").into(),
                _ => t("necesita atención").into(),
            };
            format!("#{} ({state})", i + 1)
        })
        .collect();
    let Some(last) = pending.pop() else {
        return t("Por arrancar").into();
    };
    if pending.is_empty() {
        tf("Espera a {ultima}", &[("ultima", &last)])
    } else {
        tf(
            "Espera a {lista} y {ultima}",
            &[("lista", &pending.join(", ")), ("ultima", &last)],
        )
    }
}

/// Lo que hay para revisar en una subtarea cuyo agente terminó: sus commits, el `diff --stat` y
/// sus acciones; «Revisar cambios» abre el diff entero (`review`).
fn review_card(
    ui: &mut Ui,
    i: usize,
    summary: Option<&BranchSummary>,
    failed: bool,
    out: &mut Vec<Intent>,
) {
    if let Some(summary) = summary {
        for line in summary
            .commits
            .iter()
            .map(String::as_str)
            .chain(summary.stat.lines())
        {
            ui.horizontal(|ui| {
                ui.add_space(32.0);
                let text = RichText::new(line).size(11.0).color(dim_text()).monospace();
                ui.add(egui::Label::new(text).truncate());
            });
        }
        if summary.dirty {
            ui.horizontal(|ui| {
                ui.add_space(32.0);
                note(
                    ui,
                    t("Tiene cambios sin commitear: no entran en lo que se aprueba"),
                );
            });
        }
    }
    review_actions(ui, i, failed, out);
}

/// Las acciones de la tarjeta: «Revisar cambios» abre el diff entero (`review`); aprobar,
/// descartar o pedir cambios. El mensaje de «Pedir cambios» vive en la memoria de egui, por
/// subtarea: el mismo borrador que el del pie de la revisión. Si no pasó la comprobación
/// (`failed`) no se aprueba, y «Pedir cambios» ya lleva el error: el mensaje es opcional.
fn review_actions(ui: &mut Ui, i: usize, failed: bool, out: &mut Vec<Intent>) {
    let id = egui::Id::unique(("cambios", i));
    let mut message: String = ui.data_mut(|d| d.get_temp(id).unwrap_or_default());
    ui.horizontal(|ui| {
        ui.add_space(32.0);
        if Button::new(t("Revisar cambios"), Kind::Primary)
            .small()
            .show(ui)
            .on_hover_text(t("Abre sus commits y el diff de cada archivo"))
            .clicked()
        {
            out.push(Intent::Inspect(i));
        }
        if !failed
            && Button::new(t("Aprobar"), Kind::Secondary)
                .small()
                .show(ui)
                .on_hover_text(t(
                    "Da por buena su rama: las subtareas que dependen de ella arrancan",
                ))
                .clicked()
        {
            out.push(Intent::Approve(i));
        }
        if Button::new(t("Probar"), Kind::Secondary)
            .icon(Icon::Terminal)
            .small()
            .show(ui)
            .on_hover_text(t(
                "Abre una terminal en su worktree y escribe el comando de .orion/run",
            ))
            .clicked()
        {
            out.push(Intent::Try(i));
        }
        if Button::new(t("Descartar"), Kind::Danger)
            .small()
            .show(ui)
            .on_hover_text(t("Borra su rama y su worktree y la marca bloqueada"))
            .clicked()
        {
            out.push(Intent::Discard(i));
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(32.0);
        let hint = if failed {
            t("Algo más que deba cambiar (opcional)…")
        } else {
            t("Qué debería cambiar…")
        };
        let edit = egui::TextEdit::singleline(&mut message).hint_text(hint);
        ui.add(edit.desired_width(ui.available_width() - 130.0));
        let ready = failed || !message.trim().is_empty();
        let ask = ui.add_enabled_ui(ready, |ui| {
            Button::new(t("Pedir cambios"), Kind::Secondary)
                .small()
                .show(ui)
                .on_hover_text(t("Vuelve a lanzar su agente con lo que escribiste"))
                .clicked()
        });
        if ask.inner {
            out.push(Intent::Changes(i, message.trim().to_string()));
            message.clear();
        }
    });
    ui.data_mut(|d| d.insert_temp(id, message));
}

/// El total del plan: lo de todas las subtareas que arrancaron, y cuántas no tienen datos.
fn plan_spend(ui: &mut Ui, o: &Orchestrate, spend: &Spend) {
    let dirs = o.worktrees();
    if dirs.is_empty() {
        return;
    }
    let read: Vec<_> = (dirs.iter())
        .filter_map(|dir| spend.report.agents.get(dir))
        .collect();
    let total = usage::merge(read.iter().copied());
    let mut text = if read.len() < dirs.len() {
        t("calculando…").into()
    } else {
        usage::summary(&total, spend.prices)
    };
    let empty = read.iter().filter(|t| t.is_empty()).count();
    if !total.is_empty() && empty > 0 {
        text += &tf(" · subtareas sin datos: {n}", &[("n", &empty.to_string())]);
    }
    let text = RichText::new(tf("Consumo del plan: {consumo}", &[("consumo", &text)]))
        .size(12.5)
        .color(theme().fg);
    let label = ui.label(text);
    if !total.is_empty() {
        label.on_hover_text(usage::breakdown(&total, spend.prices));
    }
}

/// Lo que gastó el agente de una subtarea.
fn subtask_spend(ui: &mut Ui, dir: &std::path::Path, spend: &Spend) {
    let used = spend.report.agents.get(dir);
    let text = used.map_or_else(
        || t("calculando…").into(),
        |u| usage::summary(u, spend.prices),
    );
    let label = ui.label(
        RichText::new(tf("Consumo: {consumo}", &[("consumo", &text)]))
            .size(11.5)
            .color(dim_text()),
    );
    if let Some(t) = used.filter(|t| !t.is_empty()) {
        label.on_hover_text(usage::breakdown(t, spend.prices));
    }
}

fn running(ui: &mut Ui, o: &Orchestrate, spend: &Spend, out: &mut Vec<Intent>) {
    if o.paused {
        note(
            ui,
            t("Plan recuperado, en pausa. Revisa los commits y pulsa Reanudar."),
        );
    }
    let time = ui.input(|i| i.time);
    let done = (o.plan.iter())
        .filter(|(s, run)| matches!(run, Run::Done { .. }) && !run.label(&s.title).1)
        .count();
    let total = o.plan.len();
    ui.label(
        RichText::new(tf(
            "{hechas} de {total} subtareas listas",
            &[("hechas", &done.to_string()), ("total", &total.to_string())],
        ))
        .font(medium(14.0))
        .color(theme().fg),
    );
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(bar, 3.0, tint(0.09));
    let part = ui.ctx().animate_value_with_time(
        egui::Id::unique("orquestador-progreso"),
        done as f32 / total.max(1) as f32,
        0.2,
    );
    if part > 0.0 {
        let filled = Rect::from_min_size(bar.min, vec2(bar.width() * part, bar.height()));
        ui.painter().rect_filled(filled, 3.0, tint(0.75));
    }
    plan_spend(ui, o, spend);
    if let Some((s, _)) = o.plan.iter().find(|(_, run)| matches!(run, Run::Waiting)) {
        note(ui, &tf("Siguiente: {titulo}", &[("titulo", &s.title)]));
    }
    note(
        ui,
        t(
            "Cuando un agente acabe, revisa su trabajo, confirma que hizo commit y escribe /exit. Las que dependen de él empiezan solas.",
        ),
    );
    note(
        ui,
        t("Al final, «Integrar» fusiona las ramas en una feat/… nueva: no toca tu rama principal."),
    );
    ui.add_space(4.0);

    let refs: Vec<&Subtask> = o.plan.iter().map(|(s, _)| s).collect();
    let runs: Vec<&Run> = o.plan.iter().map(|(_, run)| run).collect();
    let rounds = rounds(&refs);
    let active = active_round(&rounds, &runs);
    let graph = Graph::new(&refs, &rounds);
    let mut cards = graph.margin(ui);
    let (parent, ui) = (ui, &mut cards.0);

    let mut working = false;
    for round in 1..=rounds.iter().copied().max().unwrap_or(0) {
        let hint = match active {
            Some(active) if round == active => t("en curso"),
            Some(active) if round > active => t("a continuación"),
            _ => t("terminada"),
        };
        let title = tf("Ronda {n}", &[("n", &round.to_string())]);
        let auto = (o.plan.iter().zip(&rounds)).all(|((s, _), &r)| r != round || s.auto);
        round_section(ui, &title, hint, round, auto, out);
        for (i, (s, run)) in o.plan.iter().enumerate() {
            if rounds[i] != round {
                continue;
            }
            let (label, color, why) = status(run, &s.title);
            let accent = why.is_some().then_some(color);
            let top = ui.cursor().min.y;
            card(ui, accent, |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(28.0);
                    if matches!(run, Run::Working { .. }) {
                        working = true;
                        let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                        spinner(ui, rect.center(), 8.0, color, time);
                        cards.1[i].0 = rect.center();
                    } else {
                        cards.1[i].0 = number(ui, i + 1).center();
                    }
                    ui.add_space(2.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        overlay::badge(ui, label, color);
                        if let Run::Working { branch, .. } = run
                            && o.committed.contains(branch)
                        {
                            overlay::badge(ui, t("Ya hizo commit"), theme().ansi[3]);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            // Mientras su agente trabaja, un destello recorre el título: es lo
                            // que se le pidió, y se ve que sigue en marcha sin leer el estado.
                            let font = medium(13.5);
                            let title = if matches!(run, Run::Working { .. }) {
                                let phase = chrome::sweep(time, SWEEP);
                                let glow = theme().accent();
                                let job =
                                    chrome::shimmer_job(&s.title, font, theme().fg, glow, phase);
                                egui::Label::new(job)
                            } else {
                                egui::Label::new(
                                    RichText::new(&s.title).font(font).color(theme().fg),
                                )
                            };
                            // `truncate` también con el destello: el título nunca pasa bajo las insignias.
                            ui.add(title.truncate()).on_hover_text(&s.prompt);
                        });
                    });
                });
                // Segunda línea: ejecutor · tiempo · detalle · consumo.
                ui.horizontal(|ui| {
                    ui.add_space(32.0);
                    ui.label(
                        RichText::new(display_name(&s.executor))
                            .size(11.5)
                            .color(dim_text()),
                    );
                    if let Run::Working { pane, .. } = run
                        && let Some(since) = o.since.get(pane)
                    {
                        note(ui, &format!("·  {}", elapsed(since.elapsed())));
                    }
                    if let Run::Waiting = run
                        && !s.after.is_empty()
                    {
                        let detail = waiting_text(s.after.iter().map(|&j| {
                            let run = &o.plan[j].1;
                            let since = match run {
                                Run::Working { pane, .. } => o.since.get(pane),
                                _ => None,
                            };
                            (j, run, since.map(|since| since.elapsed()))
                        }));
                        note(ui, &format!("·  {detail}"));
                    }
                    if let Some(branch) = run.branch() {
                        note(ui, "·");
                        let dir = crate::agents::worktree_path(&o.dir, branch);
                        subtask_spend(ui, &dir, spend);
                    }
                });
                // Las acciones, en su fila bajo el título (con la misma sangría): así el título
                // nunca compite con los botones por el ancho.
                let retry = run.can_retry();
                let test = run.branch().is_some()
                    && !matches!(run, Run::Review { .. } | Run::CheckFailed { .. });
                if retry || test || matches!(run, Run::Working { .. }) {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(32.0);
                        // «Reintentar» solo vuelve a lanzar una bloqueada. A una que ya terminó o se
                        // cerró no la ejecuta de nuevo: mira otra vez sus commits, y así se llama.
                        let (text, tip) = match run {
                            Run::Blocked(_) => (
                                t("Reintentar"),
                                t("Intenta arrancarla de nuevo cuando estén listas las que necesita"),
                            ),
                            Run::CheckFailed { .. } => (
                                t("Reintentar"),
                                t("Vuelve a correr la comprobación y, si pasa, a revisión"),
                            ),
                            _ => (
                                t("Revisar commits"),
                                t("No vuelve a ejecutar el agente: mira si su rama tiene commits y, si los tiene, la pasa a comprobación y revisión"),
                            ),
                        };
                        if retry
                            && Button::new(text, Kind::Secondary)
                                .icon(Icon::Refresh)
                                .small()
                                .show(ui)
                                .on_hover_text(tip)
                                .clicked()
                        {
                            out.push(Intent::Retry(i));
                        }
                        if test
                            && Button::new(t("Probar"), Kind::Secondary)
                                .icon(Icon::Terminal)
                                .small()
                                .show(ui)
                                .on_hover_text(t(
                                    "Abre una terminal en su worktree y escribe el comando de .orion/run",
                                ))
                                .clicked()
                        {
                            out.push(Intent::Try(i));
                        }
                        if let Run::Working { pane, .. } = run {
                            if Button::new(t("Ver pestaña"), Kind::Secondary)
                                .icon(Icon::ExternalLink)
                                .small()
                                .show(ui)
                                .clicked()
                            {
                                out.push(Intent::Reveal(*pane));
                            }
                            // Plan B si la shell no avisa cuándo termina el agente (cmd, WSL).
                            if Button::new(t("Marcar terminada"), Kind::Ghost)
                                .small()
                                .show(ui)
                                .on_hover_text(t(
                                    "Úsalo si Orion no detectó que el agente cerró (cmd, WSL). Se comprueban sus commits.",
                                ))
                                .clicked()
                            {
                                out.push(Intent::Finish(i));
                            }
                        }
                    });
                }
                if let Run::Review { branch, .. } | Run::CheckFailed { branch, .. } = run {
                    let failed = matches!(run, Run::CheckFailed { .. });
                    review_card(ui, i, o.reviews.get(branch), failed, out);
                }
                if let Some(why) = why {
                    ui.horizontal(|ui| {
                        ui.add_space(32.0);
                        ui.add(egui::Label::new(RichText::new(why).size(12.0).color(color)).wrap());
                    });
                }
            });
            cards.1[i].1 = card_rect(ui, top);
        }
    }
    graph.finish(parent, cards, |from| line(runs[from], &refs[from].title));
    if working {
        parent.ctx().request_repaint_after(SPINNER_FRAME);
    }
}

fn footer(ui: &mut Ui, o: &Orchestrate, step: &Step, team: &[Member], out: &mut Vec<Intent>) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(PAD, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(cleanup) = &o.cleanup {
                confirm_clean(ui, &cleanup.summary(), out);
                return;
            }
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                if !o.plan.is_empty() {
                    if o.paused && Button::new(t("Reanudar"), Kind::Secondary).show(ui).clicked() {
                        out.push(Intent::Resume);
                    }
                    let finished = o.plan.iter().all(|(_, run)| run.succeeded());
                    if finished
                        && Button::new(t("Integrar"), Kind::Secondary)
                            .show(ui)
                            .on_hover_text(t(
                                "Crea feat/<plan> desde la rama actual y fusiona las ramas del plan en orden de rondas. Con un conflicto se detiene.",
                            ))
                            .clicked()
                    {
                        out.push(Intent::Integrate);
                    }
                    let cleaning = o.cleaning.is_some();
                    if finished
                        && Button::new(t("Limpiar"), Kind::Secondary)
                            .enabled(!cleaning)
                            .show(ui)
                            .on_hover_text(t(
                                "Cierra las pestañas del plan, borra sus worktrees y las ramas ya integradas. Antes pide confirmación.",
                            ))
                            .clicked()
                    {
                        out.push(Intent::Clean);
                    }
                    if cleaning {
                        ui.spinner();
                        ui.label(RichText::new(t("Limpiando…")).size(12.5).color(theme().fg));
                        // El hilo avisa al terminar; esto es por si el spinner no pidiera otro frame.
                        ui.ctx().request_repaint_after(SPINNER_FRAME);
                    }
                    if Button::new(t("Dejar de seguir"), Kind::Danger)
                        .enabled(!cleaning)
                        .icon(Icon::Trash)
                        .show(ui)
                        .on_hover_text(t(
                            "No lanza las subtareas pendientes. Las pestañas y ramas se conservan. No se puede deshacer.",
                        ))
                        .clicked()
                    {
                        out.push(Intent::Forget);
                    }
                    right(ui, |ui| {
                        if Button::new(t("Ocultar"), Kind::Primary)
                            .keys("Esc")
                            .show(ui)
                            .clicked()
                        {
                            out.push(Intent::Close);
                        }
                    });
                    return;
                }
                match step {
                    Step::Writing => {
                        overlay::keys(ui, "Esc");
                        note(ui, t("Cerrar"));
                        right(ui, |ui| {
                            let why = plan_blocker(o, team);
                            let button = Button::new(t("Crear plan"), Kind::Primary)
                                .keys(keys!("+Enter"))
                                .enabled(why.is_none())
                                .show(ui);
                            if button.clicked() {
                                out.push(Intent::Plan);
                            }
                            if let Some(why) = why {
                                button.on_hover_text(why);
                                note(ui, why);
                            }
                        });
                    }
                    Step::Planning => right(ui, |ui| {
                        if Button::new(t("Cancelar"), Kind::Secondary).show(ui).clicked() {
                            out.push(Intent::Back);
                        }
                    }),
                    Step::Ready(subtasks, ..) => {
                        if Button::new(t("Volver"), Kind::Ghost)
                            .icon(Icon::ArrowBackUp)
                            .show(ui)
                            .on_hover_text(t("Descarta este plan y tus cambios"))
                            .clicked()
                        {
                            out.push(Intent::Back);
                        }
                        right(ui, |ui| {
                            let n = subtasks.len();
                            let text = if n == 1 {
                                t("Lanzar 1 agente").into()
                            } else {
                                tf("Lanzar {n} agentes", &[("n", &n.to_string())])
                            };
                            let why = launch_blocker(subtasks);
                            let button = Button::new(&text, Kind::Primary)
                                .keys(keys!("+Enter"))
                                .enabled(why.is_none())
                                .show(ui);
                            if button.clicked() {
                                out.push(Intent::Launch);
                            }
                            if let Some(why) = why {
                                button.on_hover_text(&why);
                                note(ui, &why);
                            }
                        });
                    }
                    Step::Failed(_) => {
                        if Button::new(t("Editar la tarea"), Kind::Ghost)
                            .icon(Icon::ArrowBackUp)
                            .show(ui)
                            .clicked()
                        {
                            out.push(Intent::Back);
                        }
                        right(ui, |ui| {
                            if Button::new(t("Reintentar"), Kind::Primary)
                                .icon(Icon::Refresh)
                                .show(ui)
                                .clicked()
                            {
                                out.push(Intent::Plan);
                            }
                        });
                    }
                }
            });
        });
}

/// El pie mientras se confirma «Limpiar»: qué va a pasar, y sí o no.
fn confirm_clean(ui: &mut Ui, summary: &str, out: &mut Vec<Intent>) {
    let text = RichText::new(summary).size(12.5).color(theme().fg);
    ui.add(egui::Label::new(text).wrap());
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.set_height(34.0);
        if Button::new(t("Cancelar"), Kind::Secondary)
            .keys("Esc")
            .show(ui)
            .clicked()
        {
            out.push(Intent::CancelClean);
        }
        right(ui, |ui| {
            if Button::new(t("Limpiar plan"), Kind::Danger)
                .icon(Icon::Trash)
                .show(ui)
                .clicked()
            {
                out.push(Intent::ConfirmClean);
            }
        });
    });
}

fn right(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), content);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_names_read_like_names() {
        assert_eq!(display_name("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(display_name("claude-fable-5-2"), "Fable 5.2");
        assert_eq!(display_name("deepseek-pro"), "deepseek-pro");
        // Un agente del catálogo, aunque su id empiece como el de un modelo de Claude.
        assert_eq!(display_name("claude-code"), "Claude Code");
        assert_eq!(display_name("gemini-cli"), "Gemini CLI");
    }

    #[test]
    fn chips_of_the_same_width_fill_whole_columns() {
        // 4 de 120 con su separación ocupan 504: en 504 caben 4, en 503 ya no.
        assert_eq!(grid_columns(504.0, 120.0), 4);
        assert_eq!(grid_columns(503.0, 120.0), 3);
        // Aunque no quepa ni uno, va uno por fila.
        assert_eq!(grid_columns(50.0, 120.0), 1);
    }

    #[test]
    fn the_team_is_grouped_by_cli_in_a_fixed_order() {
        let member = |id: &str| -> Member {
            (
                Executor {
                    id: id.into(),
                    use_for: String::new(),
                    command: format!("{id} {{prompt}}"),
                },
                None,
            )
        };
        // En el orden del catálogo: Claude, providers, perfiles y ejecutores propios.
        let team: Vec<Member> = [
            "claude-opus-5-5",
            "gemini-cli",
            "codex-gpt-a",
            "ollama-qwen",
            "copilot",
            "mi-agente",
            "codex",
            "opencode-deepseek-deepseek-v4-pro",
        ]
        .map(member)
        .to_vec();
        let groups = team_groups(&team);
        let names: Vec<_> = groups.iter().map(|(g, _)| g.as_str()).collect();
        assert_eq!(
            names,
            [
                "Claude Code",
                "Codex",
                "OpenCode",
                "Otros",
                "Ollama",
                "Tus agentes"
            ]
        );
        let codex: Vec<_> = groups[1].1.iter().map(|m| m.0.id.as_str()).collect();
        assert_eq!(codex, ["codex", "codex-gpt-a"]);
        assert_eq!(member_label("codex", codex.len()), "Predeterminado");
        assert_eq!(member_label("codex", 1), "Codex");
        let others: Vec<_> = groups[3].1.iter().map(|m| m.0.id.as_str()).collect();
        assert_eq!(others, ["gemini-cli", "copilot"]);
    }

    #[test]
    fn each_subtask_starts_one_round_after_what_it_needs() {
        let task = |after: &[usize]| Subtask {
            title: "t".into(),
            prompt: "p".into(),
            executor: "x".into(),
            after: after.to_vec(),
            ..Subtask::default()
        };
        let plan = [task(&[]), task(&[]), task(&[0]), task(&[1, 2])];
        let refs: Vec<&Subtask> = plan.iter().collect();
        assert_eq!(rounds(&refs), [1, 1, 2, 3]);
    }

    #[test]
    fn a_graph_line_goes_from_circle_to_circle_through_its_lane() {
        let points = path(pos2(100.0, 10.0), pos2(100.0, 90.0), 40.0);
        assert_eq!(points.first(), Some(&pos2(89.0, 10.0)));
        assert_eq!(points.last(), Some(&pos2(89.0, 90.0)));
        // Llega al carril y nunca se pasa de él, ni vuelve hacia arriba.
        assert!(points.iter().any(|p| p.x == 40.0));
        assert!(points.iter().all(|p| p.x >= 40.0));
        assert!(points.windows(2).all(|w| w[0].y <= w[1].y));
    }

    #[test]
    fn a_waiting_subtask_says_what_it_is_missing() {
        let working = Run::Working {
            pane: 1,
            branch: "b".into(),
            base: "0".into(),
        };
        let done = Run::Done {
            branch: "b".into(),
            base: "0".into(),
            code: Some(0),
            commits: true,
        };
        let blocked = Run::Blocked("x".into());
        let four = Some(Duration::from_secs(240));
        assert_eq!(
            waiting_text([
                (0, &done, None),
                (1, &working, four),
                (2, &Run::Waiting, None)
            ]),
            "Espera a #2 (trabajando, 4 min) y #3 (en espera)"
        );
        assert_eq!(
            waiting_text([
                (0, &working, None),
                (1, &blocked, None),
                (2, &Run::Waiting, None)
            ]),
            "Espera a #1 (trabajando), #2 (bloqueada) y #3 (en espera)"
        );
        assert_eq!(waiting_text([(0, &done, None)]), "Por arrancar");
    }

    #[test]
    fn the_active_round_is_the_first_one_that_did_not_succeed() {
        let done = Run::Done {
            branch: "b".into(),
            base: "0".into(),
            code: Some(0),
            commits: true,
        };
        let no_commits = Run::Done {
            branch: "b".into(),
            base: "0".into(),
            code: Some(0),
            commits: false,
        };
        let working = Run::Working {
            pane: 1,
            branch: "b".into(),
            base: "0".into(),
        };
        let blocked = Run::Blocked("x".into());
        let rounds = [1, 1, 2];
        let active = |runs: [&Run; 3]| active_round(&rounds, &runs);
        assert_eq!(active([&done, &done, &done]), None);
        assert_eq!(active([&done, &working, &Run::Waiting]), Some(1));
        assert_eq!(active([&done, &done, &working]), Some(2));
        assert_eq!(active([&done, &blocked, &Run::Waiting]), Some(1));
        assert_eq!(active([&no_commits, &done, &Run::Waiting]), Some(1));
    }
}
