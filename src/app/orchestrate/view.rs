//! Cómo se ve el orquestador en su pestaña, que ocupa toda la ventana. La tarea se escribe en una
//! caja centrada (con lo adjuntado, el equipo y el planificador en su barra, y los planes de antes
//! debajo); el plan y el seguimiento muestran las subtareas con su grafo de dependencias a la
//! izquierda y la elegida en un panel a la derecha, para editarla o revisarla. Cada proyecto tiene
//! su pestaña. Solo dibuja: lo que se pide vuelve como `Intent` y lo aplica
//! `Orion::orchestrate_tab`.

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
use crate::orchestrator::Attachment;
use crate::orchestrator::{
    INSTRUCTIONS_FILE, MAX_SUBTASKS, Subtask, all_planners, can_wait_for, clashes, launch_blocker,
    project_instructions, toggle_dependency, waits,
};
use crate::usage::{self, Report};
use eframe::egui::{
    self, Color32, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use std::time::Duration;

/// Cada cuánto se repinta mientras algo gira: la pestaña entera, así que no al máximo.
const SPINNER_FRAME: std::time::Duration = super::super::agentbar::FRAME;
/// Una vuelta del destello que recorre el título de una subtarea en marcha.
const SWEEP: f32 = 1.6;
const PAD: i8 = 20;

/// Lo que se pidió desde la pestaña.
pub(super) enum Intent {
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
    /// «Encadenar» en la tabla de archivos: que cada una vaya después de la anterior de la lista.
    Chain(Vec<usize>),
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
    /// Se pegó una imagen con el foco en la tarea: se guarda y se suma a lo adjuntado.
    Paste(std::sync::Arc<egui::ColorImage>),
    /// Con el «+»: elegir qué adjuntar en el selector del sistema, o adjuntar un enlace.
    Browse(Browse),
    Attach(Attachment),
    /// Quitar lo adjuntado con ese índice.
    Unattach(usize),
    /// Abrir la pestaña Grafo del proyecto.
    OpenGraph,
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

/// "claude-opus" → "Opus 5.6", la versión de hoy (o "Opus" si no se sabe); "claude-opus-5-5" →
/// "Opus 5.5"; un agente del catálogo, su nombre ("claude-code" → "Claude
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
    if id.starts_with("antigravity-")
        && let Some(model) = (crate::cli_models::antigravity_models().into_iter())
            .find(|m| crate::cli_models::antigravity_executor_id(m) == id)
    {
        return model.name;
    }
    if let Some(name) = crate::cli_models::claude_version_name(id) {
        return name;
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
    } else if id == "antigravity-cli" || id.starts_with("antigravity-") {
        "Antigravity CLI".into()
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
        "codex" | "antigravity-cli" if group_size > 1 => t("Predeterminado").into(),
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

const CHIP_GAP: f32 = 8.0;

/// El equipo agrupado por CLI, siempre en el mismo orden. Dentro de Codex, el que usa el modelo de
/// su config va primero, como en el planificador.
fn team_groups(team: &[Member]) -> Vec<(String, Vec<&Member>)> {
    const ORDER: [&str; 7] = [
        "Claude Code",
        "Codex",
        "OpenCode",
        "Antigravity CLI",
        "Otros",
        "Ollama",
        "Tus agentes",
    ];
    let mut groups: Vec<(String, Vec<&Member>)> = Vec::new();
    for member in team {
        let mut group = member_group(&member.0.id);
        // Un agente tuyo que corre un CLI con sección propia («opencode -m …») va con los de ese CLI.
        if group == "Tus agentes"
            && let Some(cli) = crate::agents::provider_for(&member.0.command)
            && ORDER[..6].contains(&cli.name)
        {
            group = cli.name.to_string();
        }
        match groups.iter_mut().find(|(g, _)| *g == group) {
            Some((_, members)) => members.push(member),
            None => groups.push((group, vec![member])),
        }
    }
    groups.sort_by_key(|(g, _)| ORDER.iter().position(|o| o == g).unwrap_or(ORDER.len()));
    for (_, members) in &mut groups {
        members.sort_by_key(|m| !matches!(m.0.id.as_str(), "codex" | "antigravity-cli"));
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

/// El ancho de la caja de la tarea y de lo que va debajo de ella.
const BOX: f32 = 760.0;
/// El ancho tope del panel de la derecha del plan y del seguimiento, con la subtarea elegida.
const SIDE: f32 = 520.0;
/// El alto de la barra de pasos, arriba, y del pie.
const BAR: f32 = 48.0;
const FOOT: f32 = 60.0;

/// Qué se elige en el selector del sistema con el «+» de la caja.
#[derive(Clone, Copy)]
pub(super) enum Browse {
    Image,
    File,
    Folder,
    Document,
}

/// La pestaña entera, que ocupa toda la ventana. La tarea va en una caja centrada; el plan y el
/// seguimiento, con la barra de pasos arriba, las subtareas a la izquierda, la elegida en un
/// panel a la derecha y el pie abajo. La revisión grande va centrada, con su ancho tope.
pub(super) fn tab(
    ui: &mut Ui,
    o: &mut Orchestrate,
    step: &Step,
    team: &[Member],
    spend: &Spend,
    out: &mut Vec<Intent>,
) {
    let full = ui.available_rect_before_wrap();
    // La revisión grande ocupa la pestaña mientras su subtarea siga por revisar; si ya no (se
    // aprobó, descartó o pidió cambios), se vuelve sola al plan.
    if let Some(mut inspect) = o.inspecting.take() {
        let open = matches!(
            o.plan.get(inspect.i),
            Some((_, Run::Review { branch, .. } | Run::CheckFailed { branch, .. }))
                if *branch == inspect.branch
        );
        if open {
            let width = super::review::WIDTH.min(full.width());
            let x = full.center().x - width / 2.0;
            let rect = Rect::from_x_y_ranges(x..=x + width, full.y_range());
            super::review::panel(&mut region(ui, rect), o, &mut inspect, out);
            o.inspecting = Some(inspect);
            ui.advance_cursor_after_rect(full);
            return;
        }
    }
    match step {
        _ if !o.plan.is_empty() => split(ui, full, 2, o, step, team, spend, out),
        Step::Ready(..) => split(ui, full, 1, o, step, team, spend, out),
        Step::Planning => planning_page(&mut region(ui, full), o, out),
        Step::Writing | Step::Failed(_) => task_page(&mut region(ui, full), o, step, team, out),
    }
    ui.advance_cursor_after_rect(full);
}

/// El alto que le queda al cuerpo, desde el cursor hasta el fondo de la pestaña, menos el pie.
/// El alto del pie es el del frame anterior (se guarda con `remember_footer`); el primero usa
/// uno aproximado.
pub(super) fn room(ui: &Ui, id: egui::Id) -> f32 {
    let footer = (ui.ctx())
        .data(|d| d.get_temp::<f32>(id.with("alto del pie")))
        .unwrap_or(72.0);
    (ui.available_height() - footer).max(80.0)
}

/// Anota el alto del pie, medido desde `before` (el cursor antes de dibujarlo), para `room`.
pub(super) fn remember_footer(ui: &Ui, id: egui::Id, before: f32) {
    let height = ui.min_rect().max.y - before;
    ui.ctx()
        .data_mut(|d| d.insert_temp(id.with("alto del pie"), height));
}

/// Una `Ui` que dibuja dentro de `rect`, de arriba abajo.
fn region(ui: &mut Ui, rect: Rect) -> Ui {
    let layout = egui::Layout::top_down(egui::Align::Min);
    ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout))
}

/// Un trozo de la pestaña con scroll y el margen de siempre.
fn scrolled(ui: &mut Ui, id: egui::Id, content: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::new().inner_margin(PAD).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                content(ui);
            });
        });
}

/// Una columna de `width` (o menos, si no entra) centrada en lo que queda de `ui`.
fn column(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    let room = ui.available_rect_before_wrap();
    let width = width.min(room.width() - 48.0).max(240.0);
    let x = room.center().x - width / 2.0;
    let rect = Rect::from_x_y_ranges(x..=x + width, room.y_range());
    let mut child = region(ui, rect);
    child.spacing_mut().item_spacing = vec2(8.0, 8.0);
    content(&mut child);
    let used = child.min_rect();
    ui.advance_cursor_after_rect(Rect::from_x_y_ranges(room.x_range(), used.y_range()));
}

/// El plan (`current` 1) o el seguimiento (2): la barra de pasos, las subtareas a la izquierda,
/// la elegida a la derecha y el pie.
#[allow(clippy::too_many_arguments)]
fn split(
    ui: &mut Ui,
    full: Rect,
    current: usize,
    o: &mut Orchestrate,
    step: &Step,
    team: &[Member],
    spend: &Spend,
    out: &mut Vec<Intent>,
) {
    // Confirmar «Limpiar» necesita un renglón más en el pie.
    let foot = if o.cleanup.is_some() { 96.0 } else { FOOT };
    let top = Rect::from_min_max(full.min, pos2(full.max.x, full.min.y + BAR));
    let bottom = Rect::from_min_max(pos2(full.min.x, full.max.y - foot), full.max);
    let body = Rect::from_min_max(pos2(full.min.x, top.max.y), pos2(full.max.x, bottom.min.y));
    let width = (full.width() * 0.36).clamp(320.0, SIDE);
    let side = Rect::from_min_max(pos2(body.max.x - width, body.min.y), body.max);
    let left = Rect::from_min_max(body.min, pos2(side.min.x, body.max.y));
    let line = Stroke::new(1.0, border());
    ui.painter().rect_filled(side, 0.0, tint(0.018));
    ui.painter().hline(full.x_range(), top.max.y, line);
    ui.painter().hline(full.x_range(), bottom.min.y, line);
    ui.painter().vline(side.min.x, body.y_range(), line);

    top_bar(&mut region(ui, top), o, step, current);
    // Cada paso (y cada proyecto) tiene su scroll: al pasar al seguimiento, arranca desde arriba.
    let id = egui::Id::unique(("orquestador", &o.dir, current));
    scrolled(&mut region(ui, left), id.with("subtareas"), |ui| {
        if current == 2 {
            running(ui, o, spend, out);
        } else if let Step::Ready(subtasks, offered, note, files) = step {
            review(ui, o, subtasks, offered, team, note, files.as_deref(), out);
        }
    });
    scrolled(&mut region(ui, side), id.with("panel"), |ui| {
        if current == 2 {
            running_side(ui, o, spend, out);
        } else if let Step::Ready(subtasks, offered, ..) = step {
            review_side(ui, o, subtasks, offered, team, out);
        }
    });
    footer(&mut region(ui, bottom), o, step, out);
}

/// ✓ Tarea ─ ② Plan ─ ③ Seguimiento, de qué se trata y, a la derecha, un resumen.
fn top_bar(ui: &mut Ui, o: &Orchestrate, step: &Step, current: usize) {
    const STEPS: [&str; 3] = ["Tarea", "Plan", "Seguimiento"];
    let rect = ui.max_rect();
    let painter = ui.painter().clone();
    let y = rect.center().y;
    let mut x = rect.min.x + PAD as f32;
    for (i, &name) in STEPS.iter().enumerate() {
        if i > 0 {
            painter.hline(x..=x + 24.0, y, Stroke::new(1.0, tint(0.16)));
            x += 36.0;
        }
        let color = match i.cmp(&current) {
            std::cmp::Ordering::Equal => theme().fg,
            std::cmp::Ordering::Less => dim_text(),
            std::cmp::Ordering::Greater => faint_text(),
        };
        let circle = pos2(x + 9.0, y);
        if i < current {
            draw_icon_size(ui, Icon::Check, circle, dim_text(), 15.0);
        } else {
            painter.circle_stroke(circle, 8.5, Stroke::new(1.0, color));
            let n = (i + 1).to_string();
            overlay::centered(&painter, circle, &n, medium(10.5), color);
        }
        let galley = painter.layout_no_wrap(t(name).to_string(), medium(13.0), color);
        let width = galley.size().x;
        painter.galley(pos2(x + 24.0, y - galley.size().y / 2.0), galley, color);
        x += 24.0 + width + 12.0;
    }

    let summary = match step {
        _ if current == 2 => {
            let done = (o.plan.iter())
                .filter(|(s, run)| matches!(run, Run::Done { .. }) && !run.label(&s.title).1)
                .count();
            let total = o.plan.len().to_string();
            tf(
                "{hechas} de {total} subtareas listas",
                &[("hechas", &done.to_string()), ("total", &total)],
            )
        }
        Step::Ready(subtasks, ..) => {
            let refs: Vec<&Subtask> = subtasks.iter().collect();
            let total = rounds(&refs).into_iter().max().unwrap_or(1);
            let plural = |n: usize, one: &str, many: &str| {
                format!("{n} {}", if n == 1 { one } else { many })
            };
            tf(
                "{subtareas} en {rondas}",
                &[
                    (
                        "subtareas",
                        &plural(subtasks.len(), t("subtarea"), t("subtareas")),
                    ),
                    ("rondas", &plural(total, t("ronda"), t("rondas"))),
                ],
            )
        }
        _ => String::new(),
    };
    let galley = painter.layout_no_wrap(summary, FontId::proportional(12.5), dim_text());
    let right = rect.max.x - PAD as f32;
    let start = right - galley.size().x;
    painter.galley(pos2(start, y - galley.size().y / 2.0), galley, dim_text());
    // De qué se trata, entre los pasos y el resumen: lo que entre.
    let task = if current == 2 {
        o.plan_title()
    } else {
        super::first_line(&o.task)
    };
    if !task.is_empty() && start - x > 120.0 {
        let room = Rect::from_min_max(pos2(x + 8.0, y - 9.0), pos2(start - 20.0, y + 9.0));
        let text = format!("«{task}»");
        overlay::line_at(
            &painter,
            room,
            &text,
            FontId::proportional(12.5),
            faint_text(),
        );
    }
}

/// «Aprobar sola» de una ronda.
fn auto_chip(ui: &mut Ui, round: usize, auto: bool, out: &mut Vec<Intent>) {
    let chip = overlay::chip(ui, t("Aprobar sola"), auto, true, true);
    let tip = t(
        "Sus subtareas se aprueban sin esperarte apenas el agente hace commit y termina de contestar, sin cerrarlo, si pasa la comprobación (.orion/check). La que falle queda para revisar y solo detiene a las que dependen de ella.",
    );
    if chip.on_hover_text(tip).clicked() {
        out.push(Intent::Auto(round, !auto));
    }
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
        frame.frame.stroke.color = mix(panel_fill(), color, if hovered { 0.75 } else { 0.6 });
    }
    frame.paint(ui);
    inner
}

/// Un clic en la tarjeta que ocupa `rect` (en su fondo o en lo que tiene adentro) la elige. Con
/// un menú abierto, el clic es para el menú, aunque caiga encima de otra tarjeta.
fn clicked_card(ui: &Ui, rect: Rect) -> bool {
    ui.rect_contains_pointer(rect)
        && !egui::Popup::is_any_open(ui.ctx())
        && ui.input(|i| i.pointer.primary_clicked())
}

/// La pantalla de la tarea: la pregunta, la caja (con lo adjuntado, el «+», el equipo, el
/// planificador y enviar), de dónde salen las ramas, los puntos de partida y los planes de antes.
fn task_page(
    ui: &mut Ui,
    o: &mut Orchestrate,
    step: &Step,
    team: &[Member],
    out: &mut Vec<Intent>,
) {
    // Se consume antes de la caja: si no, ⌘/Ctrl+Enter también metería una línea.
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
        && plan_blocker(o, team).is_none()
    {
        out.push(Intent::Plan);
    }
    let height = ui.max_rect().height();
    let id = egui::Id::unique(("orquestador-inicio", &o.dir));
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space((height * 0.2).max(28.0));
            column(ui, BOX, |ui| {
                let repo = super::super::folder_name(&o.dir);
                ui.vertical_centered(|ui| {
                    let title = tf("¿Qué quieres lograr en {repo}?", &[("repo", &repo)]);
                    let title = RichText::new(title).font(medium(28.0)).color(theme().fg);
                    ui.label(title).on_hover_text(o.dir.display().to_string());
                });
                ui.add_space(14.0);
                if let Step::Failed(e) = step {
                    failed(ui, e);
                }
                task_box(ui, o, team, out);
                below_box(ui, o, team);
                ui.add_space(12.0);
                examples(ui, o);
                history(ui, o);
                ui.add_space(24.0);
            });
        });
}

/// La caja: lo adjuntado, el texto y su barra (el «+», el equipo, el planificador y enviar).
fn task_box(ui: &mut Ui, o: &mut Orchestrate, team: &[Member], out: &mut Vec<Intent>) {
    let id = egui::Id::unique("orquestador-tarea");
    let focused = ui.memory(|m| m.has_focus(id));
    let focus = ui
        .ctx()
        .animate_bool_with_time(id.with("foco"), focused, 0.08);
    // Con el foco en la tarea, una imagen pegada va a lo adjuntado; el campo no la muestra.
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
    // El campo del enlace, abierto desde el «+»: vive en la memoria de egui mientras se escribe.
    let link_id = id.with("enlace");
    let mut link: Option<String> = ui.data(|d| d.get_temp(link_id));
    egui::Frame::new()
        .fill(tint(0.05))
        .stroke(Stroke::new(1.0, tint(0.12 + 0.2 * focus)))
        .corner_radius(16.0)
        .inner_margin(egui::Margin {
            left: 16,
            right: 12,
            top: 14,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !o.attachments.is_empty() {
                attachments(ui, o, out);
                ui.add_space(6.0);
            }
            let hint = RichText::new(t(
                "Describe el resultado que esperas. Cuanto más concreto (archivos, comportamiento, cómo probarlo), mejor será el plan.",
            ))
            .size(15.0)
            .color(faint_text());
            let edit = egui::TextEdit::multiline(&mut o.task)
                .id(id)
                .hint_text(hint)
                .font(FontId::proportional(15.0))
                .frame(egui::Frame::NONE)
                .desired_rows(3)
                .desired_width(f32::INFINITY);
            let edit = ui.add(edit);
            if ui.memory(|m| m.focused().is_none()) {
                edit.request_focus();
            }
            if let Some(text) = &mut link
                && link_field(ui, link_id.with("campo"), text, out)
            {
                link = None;
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                plus_menu(ui, link_id.with("campo"), &mut link, out);
                team_pill(ui, o, team, out);
                right(ui, |ui| {
                    send_button(ui, plan_blocker(o, team), out);
                    planner_pill(ui, o);
                });
            });
        });
    ui.data_mut(|d| match link {
        Some(text) => {
            d.insert_temp(link_id, text);
        }
        None => d.remove::<String>(link_id),
    });
}

/// Lo adjuntado, en tarjetas chicas con su ícono (o su miniatura), su nombre y una ×.
fn attachments(ui: &mut Ui, o: &mut Orchestrate, out: &mut Vec<Intent>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (k, attachment) in o.attachments.iter().enumerate() {
            let (icon, kind) = match attachment {
                Attachment::Image(_) => (Icon::Photo, t("Imagen")),
                Attachment::File(_) => (Icon::FileCode, t("Archivo del proyecto")),
                Attachment::Folder(_) => (Icon::Folder, t("Carpeta del proyecto")),
                Attachment::Document(_) => (Icon::FileText, t("Documento")),
                Attachment::Link(_) => (Icon::Link, t("Enlace")),
            };
            let full = attachment.text();
            let name = match attachment {
                Attachment::Link(url) => url.clone(),
                _ => std::path::Path::new(&full)
                    .file_name()
                    .map_or(full.clone(), |n| n.to_string_lossy().into_owned()),
            };
            let (rect, response) = ui.allocate_exact_size(vec2(224.0, 46.0), Sense::hover());
            let hovered = response.hovered();
            ui.painter().rect(
                rect,
                10.0,
                tint(0.035),
                Stroke::new(1.0, tint(if hovered { 0.2 } else { 0.12 })),
                StrokeKind::Inside,
            );
            let tile = Rect::from_min_size(rect.min + vec2(5.0, 5.0), vec2(36.0, 36.0));
            ui.painter().rect_filled(tile, 7.0, tint(0.07));
            draw_icon_size(ui, icon, tile.center(), dim_text(), 17.0);
            let text = |y: f32| {
                Rect::from_min_max(
                    pos2(tile.max.x + 9.0, y - 9.0),
                    pos2(rect.max.x - 28.0, y + 9.0),
                )
            };
            overlay::line_at(
                ui.painter(),
                text(rect.min.y + 16.0),
                &name,
                FontId::proportional(13.0),
                theme().fg,
            );
            overlay::line_at(
                ui.painter(),
                text(rect.min.y + 32.0),
                kind,
                FontId::proportional(11.5),
                faint_text(),
            );
            let close =
                Rect::from_center_size(pos2(rect.max.x - 15.0, rect.center().y), vec2(18.0, 18.0));
            let id = ui.scope_id().with(("quitar-adjunto", k));
            if chrome::icon_button(ui, close, id, Icon::Close)
                .on_hover_text(t("Quitar"))
                .clicked()
            {
                out.push(Intent::Unattach(k));
            }
            // La imagen se ve al pasar el mouse: su textura se sube recién la primera vez.
            response.on_hover_ui(|ui| {
                if let Attachment::Image(path) = attachment
                    && let Some(thumb) = o.thumbs.get_mut(path)
                {
                    let texture = thumb.texture(ui.ctx());
                    ui.image((texture.id(), texture.size_vec2()));
                }
                ui.weak(&full);
            });
        }
    });
}

/// El campo para pegar un enlace. Devuelve si hay que cerrarlo (se agregó o se canceló).
fn link_field(ui: &mut Ui, id: egui::Id, text: &mut String, out: &mut Vec<Intent>) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.set_height(30.0);
        let (icon, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
        draw_icon_size(ui, Icon::Link, icon.center(), dim_text(), 16.0);
        let edit = egui::TextEdit::singleline(text)
            .id(id)
            .hint_text(t("Pega el enlace: un issue, un PR o una página"))
            .desired_width(ui.available_width() - 110.0);
        let field = ui.add(edit);
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let add = Button::new(t("Añadir"), Kind::Secondary)
            .small()
            .show(ui)
            .clicked();
        if (enter || add) && !text.trim().is_empty() {
            out.push(Intent::Attach(Attachment::Link(text.trim().into())));
            close = true;
        }
        let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
        let cancel = chrome::icon_button(ui, rect, id.with("cerrar"), Icon::Close);
        close |= cancel.on_hover_text(t("Cancelar")).clicked();
    });
    close
}

/// Una fila de un menú: ícono, nombre y, debajo, para qué sirve.
fn menu_row(ui: &mut Ui, icon: Icon, label: &str, hint: &str) -> egui::Response {
    let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    if row.hovered() {
        ui.painter().rect_filled(rect, 7.0, tint(0.11));
    }
    draw_icon_size(
        ui,
        icon,
        pos2(rect.min.x + 20.0, rect.center().y),
        dim_text(),
        17.0,
    );
    let line = |y: f32| {
        Rect::from_min_max(
            pos2(rect.min.x + 40.0, y - 9.0),
            pos2(rect.max.x - 10.0, y + 9.0),
        )
    };
    overlay::line_at(
        ui.painter(),
        line(rect.min.y + 15.0),
        label,
        medium(12.5),
        theme().fg,
    );
    overlay::line_at(
        ui.painter(),
        line(rect.min.y + 32.0),
        hint,
        FontId::proportional(11.0),
        faint_text(),
    );
    row.on_hover_cursor(CursorIcon::PointingHand)
}

/// El «+» de la caja: qué adjuntar. Las cuatro primeras abren el selector del sistema; «Enlace»,
/// un campo dentro de la caja.
fn plus_menu(ui: &mut Ui, field: egui::Id, link: &mut Option<String>, out: &mut Vec<Intent>) {
    let (rect, response) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() || open,
        0.06,
    );
    ui.painter().rect_filled(rect, 8.0, tint(0.1 * hover));
    draw_icon_size(
        ui,
        Icon::Plus,
        rect.center(),
        mix(dim_text(), theme().fg, hover),
        18.0,
    );
    let response = response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(t("Adjuntar"));
    egui::Popup::menu(&response)
        .align(egui::RectAlign::BOTTOM_START)
        .gap(6.0)
        .show(|ui| {
            ui.set_width(300.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            let options = [
                (
                    Icon::Photo,
                    t("Imagen o captura"),
                    t("PNG, JPG o WebP · también se puede pegar"),
                    Some(Browse::Image),
                ),
                (
                    Icon::FileCode,
                    t("Archivo del proyecto"),
                    t("El plan lo cita por su ruta"),
                    Some(Browse::File),
                ),
                (
                    Icon::Folder,
                    t("Carpeta del proyecto"),
                    t("Los agentes empiezan mirando ahí"),
                    Some(Browse::Folder),
                ),
                (
                    Icon::FileText,
                    t("Documento"),
                    t("MD, TXT o PDF de fuera del repo"),
                    Some(Browse::Document),
                ),
                (
                    Icon::Link,
                    t("Enlace"),
                    t("Issue, PR o página de referencia"),
                    None,
                ),
            ];
            for (icon, label, hint, browse) in options {
                if browse.is_none() {
                    let (line, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
                    ui.painter().hline(
                        line.x_range().shrink(6.0),
                        line.center().y,
                        Stroke::new(1.0, border()),
                    );
                }
                if menu_row(ui, icon, label, hint).clicked() {
                    match browse {
                        Some(kind) => out.push(Intent::Browse(kind)),
                        None => {
                            *link = Some(link.take().unwrap_or_default());
                            ui.memory_mut(|m| m.request_focus(field));
                        }
                    }
                    ui.close();
                }
            }
        });
}

/// Un botón de la barra de la caja: «Equipo · 4 agentes», «Planifica Opus 5.5 ⌄».
fn pill(ui: &mut Ui, icon: Option<Icon>, label: &str, value: &str) -> egui::Response {
    let font = FontId::proportional(13.0);
    let label = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), dim_text());
    let value = ui
        .painter()
        .layout_no_wrap(value.to_string(), medium(13.0), theme().fg);
    let lead = if icon.is_some() { 22.0 } else { 0.0 };
    let width = 10.0 + lead + label.size().x + 5.0 + value.size().x + 22.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() || open,
        0.06,
    );
    ui.painter().rect_filled(rect, 8.0, tint(0.09 * hover));
    let mut x = rect.min.x + 10.0;
    if let Some(icon) = icon {
        draw_icon_size(ui, icon, pos2(x + 8.0, rect.center().y), dim_text(), 15.0);
        x += lead;
    }
    let y = |g: &egui::Galley| rect.center().y - g.size().y / 2.0;
    let after = x + label.size().x + 5.0;
    ui.painter().galley(pos2(x, y(&label)), label, dim_text());
    let end = after + value.size().x;
    ui.painter()
        .galley(pos2(after, y(&value)), value, theme().fg);
    draw_icon_size(
        ui,
        Icon::Chevron,
        pos2(end + 11.0, rect.center().y),
        faint_text(),
        13.0,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// El ancho de los menús de «Equipo» y «Planifica», y el alto tope de su lista: con muchos
/// agentes o modelos, la lista hace scroll y el menú no pasa del borde de la ventana.
const MENU_WIDTH: f32 = 380.0;
const MENU_LIST: f32 = 360.0;

/// El nombre de un planificador dentro de su CLI: al lado de sus modelos, el que no fija ninguno
/// es el de la config del CLI.
fn planner_name(i: usize, group_size: usize) -> &'static str {
    let all = all_planners();
    match all[i].model {
        None if group_size > 1 => t("Predeterminado"),
        _ => all[i].name.as_str(),
    }
}

/// El color de cada proveedor en los menús de agentes: así su sección y sus modelos se
/// reconocen de un vistazo.
fn brand(logo: crate::logo::Logo) -> Color32 {
    use crate::logo::Logo;
    match logo {
        Logo::Claude => Color32::from_rgb(0xd9, 0x77, 0x57),
        Logo::Gemini => Color32::from_rgb(0x5b, 0x8d, 0xf6),
        Logo::Codex => Color32::from_rgb(0x4f, 0xb8, 0x9a),
        Logo::OpenCode => Color32::from_rgb(0xe0, 0xa4, 0x4a),
        Logo::Aider => Color32::from_rgb(0x5c, 0xc2, 0x6a),
        Logo::Qwen => Color32::from_rgb(0x7b, 0x74, 0xf0),
        Logo::Copilot => Color32::from_rgb(0x9b, 0x7b, 0xe8),
        Logo::Cursor => Color32::from_rgb(0x9a, 0xa4, 0xb2),
        Logo::Goose => Color32::from_rgb(0xe8, 0xc5, 0x4a),
        Logo::Kimi => Color32::from_rgb(0x4a, 0xb3, 0xe8),
        Logo::Ollama => Color32::from_rgb(0xc8, 0xc8, 0xc8),
        Logo::Antigravity => Color32::from_rgb(0xb0, 0x8c, 0xf0),
        Logo::Generic => Color32::from_rgb(0x7f, 0xc8, 0xa9),
    }
}

/// El encabezado de un menú: su nombre, para qué es y, a la derecha, un dato.
fn menu_header(ui: &mut Ui, title: &str, hint: &str, count: &str) {
    ui.horizontal(|ui| {
        // Los menús dejan en 0 el espacio entre filas: el título y su texto lo necesitan.
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(6.0);
        ui.label(RichText::new(title).font(medium(13.0)).color(theme().fg));
        ui.label(RichText::new(hint).size(11.5).color(faint_text()));
        right(ui, |ui| {
            ui.add_space(6.0);
            ui.label(RichText::new(count).size(11.5).color(dim_text()));
        });
    });
}

/// El logo de un proveedor en su color, centrado en `center`.
fn brand_logo(ui: &Ui, logo: crate::logo::Logo, center: Pos2) {
    let left = pos2(center.x - chrome::LOGO / 2.0, center.y);
    chrome::draw_logo(ui, logo, left, brand(logo));
}

/// El nombre de la sección de un proveedor, chico y tenue, con su logo si todos sus agentes
/// comparten uno.
fn provider_header(ui: &mut Ui, logo: Option<crate::logo::Logo>, name: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    let y = rect.center().y + 2.0;
    let mut x = rect.min.x + 10.0;
    if let Some(logo) = logo {
        brand_logo(ui, logo, pos2(x + 7.0, y));
        x += 20.0;
    }
    let at = pos2(x, y);
    let font = FontId::proportional(11.5);
    (ui.painter()).text(at, egui::Align2::LEFT_CENTER, name, font, faint_text());
}

/// Un CLI plegado del planificador: su logo, su nombre y una flecha; un clic lo abre.
fn provider_row(ui: &mut Ui, logo: crate::logo::Logo, name: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 8.0, tint(0.05));
    }
    let y = rect.center().y;
    brand_logo(ui, logo, pos2(rect.min.x + 17.0, y));
    let name_rect = Rect::from_min_size(
        pos2(rect.min.x + 38.0, y - 9.0),
        vec2(rect.width() - 70.0, 18.0),
    );
    overlay::line_at(ui.painter(), name_rect, name, medium(13.0), theme().fg);
    let chevron = pos2(rect.max.x - 16.0, y);
    draw_icon_size(ui, Icon::ChevronRight, chevron, faint_text(), 13.0);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Una fila de modelo o agente: el nombre y, debajo, para qué sirve. Elegida, con fondo. Con
/// `logo` (en las secciones que mezclan proveedores) lo lleva a la izquierda, en su color.
/// `trail` reserva lugar a la derecha para el interruptor o el check. Devuelve la respuesta y el
/// rect de la fila.
fn agent_row(
    ui: &mut Ui,
    logo: Option<crate::logo::Logo>,
    name: &str,
    about: &str,
    on: bool,
    trail: f32,
) -> (egui::Response, Rect) {
    let indent = if logo.is_some() { 34.0 } else { 10.0 };
    let width = ui.available_width();
    let text_width = (width - indent - trail - 10.0).max(40.0);
    let about = ui.painter().layout(
        about.to_string(),
        FontId::proportional(11.5),
        faint_text(),
        text_width,
    );
    let height = 9.0 + 17.0 + about.size().y + 8.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.06);
    let fill = tint(if on { 0.07 } else { 0.0 } + 0.04 * hover);
    if fill.a() > 0 {
        ui.painter().rect_filled(rect, 8.0, fill);
    }
    let x = rect.min.x + indent;
    if let Some(logo) = logo {
        brand_logo(ui, logo, pos2(rect.min.x + 17.0, rect.min.y + 17.0));
    }
    let name_rect = Rect::from_min_size(pos2(x, rect.min.y + 8.0), vec2(text_width, 18.0));
    overlay::line_at(ui.painter(), name_rect, name, medium(13.0), theme().fg);
    ui.painter()
        .galley(pos2(x, rect.min.y + 27.0), about, faint_text());
    (response.on_hover_cursor(CursorIcon::PointingHand), rect)
}

/// Un interruptor de 30×18 a la derecha de `rect`, centrado en su alto, que se desliza al cambiar.
fn switch(ui: &Ui, rect: Rect, id: egui::Id, on: bool) {
    let at = ui.ctx().animate_bool_with_time(id.with("switch"), on, 0.1);
    let center = pos2(rect.max.x - 25.0, rect.center().y);
    let track = Rect::from_center_size(center, vec2(30.0, 18.0));
    ui.painter()
        .rect_filled(track, 9.0, mix(tint(0.16), theme().fg, at));
    let x = track.min.x + 9.0 + 12.0 * at;
    let knob = mix(dim_text(), panel_fill(), at);
    ui.painter()
        .circle_filled(pos2(x, track.center().y), 7.0, knob);
}

/// El logo de un planificador: el de su CLI.
fn planner_logo(i: usize) -> crate::logo::Logo {
    crate::agents::logo_for(all_planners()[i].binary)
}

/// «Planifica Opus 5.5»: quién arma el plan. Su menú tiene una sección por CLI: la del abierto
/// lista sus modelos con para qué sirve cada uno; las otras van plegadas y un clic las abre.
fn planner_pill(ui: &mut Ui, o: &mut Orchestrate) {
    // Solo los instalados: si el elegido desaparece, pasa al primero que haya.
    let available = crate::orchestrator::planners(&o.favorites);
    if !available.contains(&o.planner_model)
        && let Some(&first) = available.first()
    {
        o.planner_model = first;
    }
    let all = all_planners();
    let name = match available.is_empty() {
        true => t("ninguno"),
        false => all[o.planner_model].name.as_str(),
    };
    let response = pill(ui, None, t("Planifica"), name)
        .on_hover_text(t("Analiza el repo y arma el plan, sin cambiar código"));
    // El CLI desplegado: el del elegido, hasta que abras otro.
    let open_id = response.id.with("cli abierto");
    egui::Popup::menu(&response)
        .align(egui::RectAlign::BOTTOM_END)
        .gap(6.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(MENU_WIDTH);
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            let hint = t("analiza el repo y arma el plan, sin cambiar código");
            menu_header(ui, t("Planificador"), hint, "");
            if available.is_empty() {
                note(
                    ui,
                    t(
                        "No encuentro ningún planificador: instala Claude Code, Gemini CLI, Codex, Qwen Code o Antigravity CLI.",
                    ),
                );
                return;
            }
            let groups: Vec<&[usize]> = available
                .chunk_by(|&a, &b| all[a].group == all[b].group)
                .collect();
            let open: &str = ui
                .data(|d| d.get_temp::<&'static str>(open_id))
                .unwrap_or(all[o.planner_model].group);
            egui::ScrollArea::vertical()
                .max_height(MENU_LIST)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for group in &groups {
                        let cli = all[group[0]].group;
                        let logo = planner_logo(group[0]);
                        if cli != open {
                            if provider_row(ui, logo, cli).clicked() {
                                ui.data_mut(|d| d.insert_temp(open_id, cli));
                            }
                            continue;
                        }
                        provider_header(ui, Some(logo), cli);
                        for &i in group.iter() {
                            let on = o.planner_model == i;
                            let label = planner_name(i, group.len());
                            let (row, rect) = agent_row(ui, None, label, &all[i].about, on, 26.0);
                            if on {
                                let at = pos2(rect.max.x - 18.0, rect.center().y);
                                draw_icon_size(ui, Icon::Check, at, theme().fg, 15.0);
                            }
                            if row.clicked() {
                                o.planner_model = i;
                                o.chosen = Some(all[i].id.clone());
                                ui.close();
                            }
                        }
                        ui.add_space(4.0);
                    }
                });
        });
}

/// «Equipo · 4 agentes»: quiénes pueden recibir subtareas. Su menú tiene una sección por CLI con
/// cuántos tiene prendidos, y en cada una sus agentes con para qué sirven y un interruptor.
fn team_pill(ui: &mut Ui, o: &mut Orchestrate, team: &[Member], out: &mut Vec<Intent>) {
    let on = |o: &Orchestrate, m: &Member| m.1.is_none() && !o.excluded.contains(&m.0.id);
    let active = team.iter().filter(|m| on(o, m)).count();
    let count = match active {
        1 => t("1 agente").to_string(),
        n => tf("{n} agentes", &[("n", &n.to_string())]),
    };
    let response = pill(ui, Some(Icon::Robot), t("Equipo"), &count)
        .on_hover_text(t("Quiénes pueden recibir subtareas"));
    egui::Popup::menu(&response)
        .align(egui::RectAlign::BOTTOM_START)
        .gap(6.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(MENU_WIDTH);
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            let of = |on: usize, total: usize| {
                tf(
                    "{activos} de {total}",
                    &[("activos", &on.to_string()), ("total", &total.to_string())],
                )
            };
            let hint = t("quiénes pueden recibir subtareas");
            menu_header(ui, t("Equipo"), hint, &of(active, team.len()));
            if team.is_empty() {
                note(
                    ui,
                    t("No hay ningún agente instalado: agrégalos en Configuración → Agentes."),
                );
            }
            egui::ScrollArea::vertical()
                .max_height(MENU_LIST)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (group, members) in &team_groups(team) {
                        let logos: Vec<crate::logo::Logo> = (members.iter())
                            .map(|m| crate::agents::logo_for(&m.0.command))
                            .collect();
                        // «Otros» y «Tus agentes» mezclan proveedores: el logo va en cada fila.
                        let shared = logos.iter().all(|&l| l == logos[0]);
                        provider_header(ui, shared.then_some(logos[0]), &group_name(group));
                        for (member, &logo) in members.iter().zip(&logos) {
                            let (executor, _) = member;
                            let selected = on(o, member);
                            let label = member_label(&executor.id, members.len());
                            let use_for = use_for_of(&executor.id, &executor.use_for);
                            let (row, rect) = agent_row(ui, (!shared).then_some(logo), &label, &use_for, selected, 46.0);
                            switch(ui, rect, row.id, selected);
                            // El último que queda no se puede apagar: alguien tiene que hacer el trabajo.
                            let last = selected && active == 1;
                            let tip = if last {
                                t("Debe quedar al menos un agente activo.").to_string()
                            } else {
                                executor.command.clone()
                            };
                            if row.on_hover_text(tip).clicked() {
                                if !selected {
                                    o.excluded.remove(&executor.id);
                                } else if !last {
                                    o.excluded.insert(executor.id.clone());
                                }
                            }
                        }
                        ui.add_space(4.0);
                    }
                });
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
            ui.painter()
                .hline(line.x_range(), line.center().y, Stroke::new(1.0, border()));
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
                ui.close();
            }
        });
}

/// La flecha que crea el plan, apagada (y con el motivo) si todavía no se puede.
fn send_button(ui: &mut Ui, why: Option<&str>, out: &mut Vec<Intent>) {
    let sense = if why.is_none() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(34.0, 34.0), sense);
    let (fill, color) = match why {
        None if response.hovered() => (mix(theme().fg, panel_fill(), 0.12), panel_fill()),
        None => (theme().fg, panel_fill()),
        Some(_) => (tint(0.1), faint_text()),
    };
    ui.painter().rect_filled(rect, 9.0, fill);
    draw_icon_size(ui, Icon::ArrowUp, rect.center(), color, 17.0);
    let tip = match why {
        Some(why) => why.to_string(),
        None => format!("{} ({})", t("Crear plan"), keys!("+Enter")),
    };
    if response.on_hover_text(tip).clicked() {
        out.push(Intent::Plan);
    }
}

/// Bajo la caja: de qué rama saldrán las del plan y cómo se planifica (o qué falta).
fn below_box(ui: &mut Ui, o: &Orchestrate, team: &[Member]) {
    ui.horizontal(|ui| {
        ui.set_height(24.0);
        ui.add_space(6.0);
        if let Some(head) = &o.head {
            let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            draw_icon_size(ui, Icon::GitBranch, icon.center(), faint_text(), 14.0);
            let text = tf("desde {rama}", &[("rama", &head.branch)]);
            ui.label(RichText::new(text).size(12.5).color(dim_text()))
                .on_hover_text(t("Las ramas del plan salen de la rama actual del repo"));
        }
        right(ui, |ui| {
            ui.add_space(6.0);
            match plan_blocker(o, team) {
                Some(why) => note(ui, why),
                None => note(
                    ui,
                    &tf("{teclas} para planificar", &[("teclas", keys!("+Enter"))]),
                ),
            }
        });
    });
}

/// Puntos de partida para no empezar con la caja vacía, centrados.
fn examples(ui: &mut Ui, o: &mut Orchestrate) {
    let widths: f32 = (EXAMPLES.iter())
        .map(|(name, _)| overlay::chip_width(ui, t(name), false))
        .sum();
    let total = widths + CHIP_GAP * (EXAMPLES.len() - 1) as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = CHIP_GAP;
        ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
        for (name, text) in EXAMPLES {
            let (name, text) = (t(name), t(text));
            if overlay::chip(ui, name, false, true, false).clicked() {
                // Lo que ya escribiste no se pierde: va después del encabezado.
                if !o.task.starts_with(text) {
                    o.task = format!("{text}{}", o.task);
                }
                ui.memory_mut(|m| m.request_focus(egui::Id::unique("orquestador-tarea")));
            }
        }
    });
}

/// Los planes que se dejaron de seguir en este proyecto, el último primero.
fn history(ui: &mut Ui, o: &Orchestrate) {
    if o.history.is_empty() {
        return;
    }
    ui.add_space(28.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(
            RichText::new(t("Planes de este proyecto"))
                .size(12.0)
                .color(faint_text()),
        );
    });
    let line = Stroke::new(1.0, tint(0.08));
    ui.spacing_mut().item_spacing.y = 0.0;
    for past in &o.history {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        ui.painter().hline(rect.x_range(), rect.min.y, line);
        let finished = past.done == past.total;
        let dot = if finished {
            theme().ansi[2]
        } else {
            theme().ansi[3]
        };
        ui.painter()
            .circle_filled(pos2(rect.min.x + 16.0, rect.center().y), 4.0, dot);
        let mut meta = tf(
            "{hechas} de {total} listas",
            &[
                ("hechas", &past.done.to_string()),
                ("total", &past.total.to_string()),
            ],
        );
        if let Some(branch) = &past.branch {
            meta += &tf(" · integrado en {rama}", &[("rama", branch)]);
        }
        let galley = ui
            .painter()
            .layout_no_wrap(meta, FontId::proportional(12.5), dim_text());
        let at = rect.max.x - 12.0 - galley.size().x;
        ui.painter().galley(
            pos2(at, rect.center().y - galley.size().y / 2.0),
            galley,
            dim_text(),
        );
        let title = Rect::from_min_max(
            pos2(rect.min.x + 32.0, rect.min.y),
            pos2(at - 16.0, rect.max.y),
        );
        overlay::line_at(
            ui.painter(),
            title,
            &past.title,
            FontId::proportional(13.5),
            theme().fg,
        );
    }
    let end = ui.cursor().min.y;
    ui.painter().hline(ui.max_rect().x_range(), end, line);
}

/// Mientras se planifica: quién lo hace, la tarea y dónde van a aparecer las subtareas.
fn planning_page(ui: &mut Ui, o: &Orchestrate, out: &mut Vec<Intent>) {
    let height = ui.max_rect().height();
    let id = egui::Id::unique(("orquestador-planificando", &o.dir));
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Centrada con el alto del frame anterior: el de este se sabe recién al dibujarla.
            let key = id.with("alto");
            let last = ui.ctx().data(|d| d.get_temp::<f32>(key)).unwrap_or(height);
            ui.add_space(((height - last) / 2.0).max(28.0));
            let top = ui.cursor().min.y;
            column(ui, 1000.0, |ui| planning(ui, o, out));
            let used = ui.cursor().min.y - top;
            ui.ctx().data_mut(|d| d.insert_temp(key, used));
        });
}

/// Por qué no se puede planificar todavía; None = se puede.
fn plan_blocker(o: &Orchestrate, team: &[Member]) -> Option<&'static str> {
    if o.task.trim().is_empty() && o.attachments.is_empty() {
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

/// Mientras se planifica: quién y desde cuándo, la tarea entera y, debajo, el plan por venir con
/// la forma que va a tener (rondas, líneas y tarjetas) latiendo.
fn planning(ui: &mut Ui, o: &Orchestrate, out: &mut Vec<Intent>) {
    let time = ui.input(|i| i.time);
    let seconds = o.started.map_or(0, |s| s.elapsed().as_secs());
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
        spinner(ui, rect.center(), 11.0, theme().accent(), time);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let planner = &all_planners()[o.planner_model].name;
            let title = tf("{planner} está analizando el repo", &[("planner", planner)]);
            ui.label(RichText::new(title).font(medium(14.0)).color(theme().fg));
            note(
                ui,
                &tf(
                    "{min}:{seg} · Suele tardar un par de minutos. Puedes cerrar esta pestaña; seguirá en curso.",
                    &[
                        ("min", &(seconds / 60).to_string()),
                        ("seg", &format!("{:02}", seconds % 60)),
                    ],
                ),
            );
        });
        right(ui, |ui| {
            if Button::new(t("Cancelar"), Kind::Secondary).show(ui).clicked() {
                out.push(Intent::Back);
            }
        });
    });
    ui.add_space(6.0);
    card(ui, None, |ui| {
        ui.label(RichText::new(o.task.trim()).size(13.0).color(theme().fg));
    });
    ui.add_space(14.0);
    skeleton(ui, time);
    ui.ctx().request_repaint_after(SPINNER_FRAME);
}

/// El plan que viene, sin datos: tarjetas vacías con sus líneas, en el mismo `Board` que el plan.
/// Cada tarjeta late un poco después que la de arriba, y las de abajo van más tenues.
fn skeleton(ui: &mut Ui, time: f64) {
    let plan: Vec<Subtask> = [vec![], vec![], vec![1], vec![0, 2]]
        .into_iter()
        .map(|after| Subtask {
            after,
            ..Subtask::default()
        })
        .collect();
    let board = Board::new(ui, &plan.iter().collect::<Vec<_>>());
    board.lines(ui, None, |_| Line::Solid(tint(0.10)));
    let painter = ui.painter();
    let bar = |min: Pos2, width: f32, color: Color32| {
        painter.rect_filled(Rect::from_min_size(min, vec2(width, 10.0)), 5.0, color);
    };
    for round in &board.rounds {
        bar(round.min + vec2(0.0, 14.0), 64.0, tint(0.07));
        bar(round.min + vec2(0.0, 36.0), 96.0, tint(0.05));
    }
    for (i, (card, node)) in board.cards.iter().zip(&board.nodes).enumerate() {
        let wave = ((time * 2.4 - i as f64 * 0.5).sin() * 0.5 + 0.5) as f32;
        let fade = 1.0 - i as f32 * 0.18;
        let ghost = tint((0.06 + 0.05 * wave) * fade);
        painter.rect(
            *card,
            10.0,
            tint((0.02 + 0.015 * wave) * fade),
            Stroke::new(1.0, tint(0.08 * fade)),
            StrokeKind::Inside,
        );
        painter.circle_filled(*node, NODE, ghost);
        for cell in columns(*card, &PLAN_COLUMNS, LAST).iter() {
            let min = pos2(cell.min.x, cell.center().y - 5.0);
            bar(min, cell.width() * 0.6, ghost);
        }
    }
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

/// El tablero del plan y del seguimiento. El ancho de la columna de las rondas, el de cada carril
/// del costado, el radio de los círculos y lo que queda entre ellos y las tarjetas.
const ROUND: f32 = 140.0;
const LANE: f32 = 20.0;
const NODE: f32 = 11.0;
const NODE_GAP: f32 = 20.0;
/// El alto de los títulos de las columnas, de cada tarjeta y del recuadro de «Integrar», y lo que
/// queda entre dos tarjetas de una ronda y entre dos rondas.
const HEADINGS: f32 = 30.0;
const CARD: f32 = 72.0;
const FOOT_BOX: f32 = 44.0;
const CARD_GAP: f32 = 8.0;
const ROUND_GAP: f32 = 24.0;
/// El ancho de las columnas de en medio del plan y del seguimiento, y el de la última.
const PLAN_COLUMNS: [f32; 2] = [160.0, 170.0];
const RUN_COLUMNS: [f32; 3] = [215.0, 76.0, 64.0];
const LAST: f32 = 130.0;

/// Cómo se dibuja una línea del grafo.
enum Line {
    /// Ya se cumplió (o el plan todavía no se lanza).
    Solid(Color32),
    /// Punteada: todavía se espera.
    Dashed(Color32),
    /// Punteada y en movimiento: la dependencia está trabajando.
    Moving(Color32),
}

/// Dónde va cada cosa del plan y del seguimiento, que comparten la forma: la ronda a la
/// izquierda, los círculos en una sola vertical con las líneas de dependencia entre ellos y una
/// tarjeta por fila, todas iguales.
struct Board {
    edges: Vec<Edge>,
    /// Los títulos de las columnas, alineados con las tarjetas.
    headings: Rect,
    /// Por ronda, a la altura de su primera tarjeta.
    rounds: Vec<Rect>,
    /// Por subtarea: el centro de su círculo y su tarjeta.
    nodes: Vec<Pos2>,
    cards: Vec<Rect>,
    /// El recuadro de «Integrar», debajo de todas.
    foot: Rect,
}

impl Board {
    /// Reserva el lugar en `ui` y pinta lo que separa las rondas.
    fn new(ui: &mut Ui, subtasks: &[&Subtask]) -> Self {
        let round_of = rounds(subtasks);
        let order = graph::screen_order(&round_of);
        let (edges, lanes) = graph::edges(subtasks, &order);
        let total = round_of.iter().copied().max().unwrap_or(0);
        let height = HEADINGS
            + subtasks.len() as f32 * (CARD + CARD_GAP)
            + total as f32 * (ROUND_GAP - CARD_GAP)
            + FOOT_BOX;
        ui.add_space(8.0);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let node = area.min.x + ROUND + 10.0 + lanes as f32 * LANE + NODE;
        let left = node + NODE + NODE_GAP;
        let row = |top: f32, height: f32| {
            Rect::from_x_y_ranges(left..=area.max.x.max(left), top..=top + height)
        };
        let mut board = Self {
            edges,
            headings: row(area.min.y, HEADINGS - 6.0),
            rounds: Vec::new(),
            nodes: vec![Pos2::ZERO; subtasks.len()],
            cards: vec![Rect::NOTHING; subtasks.len()],
            foot: Rect::NOTHING,
        };
        let mut y = area.min.y + HEADINGS;
        for i in order {
            if round_of[i] > board.rounds.len() {
                if !board.rounds.is_empty() {
                    y += ROUND_GAP - CARD_GAP;
                    ui.painter().hline(
                        area.min.x..=area.min.x + ROUND,
                        y - ROUND_GAP / 2.0,
                        Stroke::new(1.0, border()),
                    );
                }
                let min = pos2(area.min.x, y);
                (board.rounds).push(Rect::from_min_size(min, vec2(ROUND, CARD)));
            }
            board.cards[i] = row(y, CARD);
            board.nodes[i] = pos2(node, y + CARD / 2.0);
            y += CARD + CARD_GAP;
        }
        board.foot = row(y + ROUND_GAP - CARD_GAP, FOOT_BOX);
        board
    }

    /// Las líneas entre los círculos. Las de `lit` van al final, encima de las demás.
    fn lines(&self, ui: &Ui, lit: Option<usize>, style: impl Fn(&Edge) -> Line) {
        let painter = ui.painter();
        let time = ui.input(|i| i.time) as f32;
        let touches = |e: &Edge| lit.is_some_and(|i| i == e.from || i == e.to);
        let (front, back): (Vec<&Edge>, Vec<&Edge>) = self.edges.iter().partition(|e| touches(e));
        for e in back.into_iter().chain(front) {
            let (a, b) = (self.nodes[e.from], self.nodes[e.to]);
            let (points, tip, along) = if e.lane == 0 {
                let tip = b - vec2(0.0, NODE + 1.0);
                (vec![a + vec2(0.0, NODE), tip], tip, vec2(0.0, 1.0))
            } else {
                let points = path(a, b, a.x - 4.0 - e.lane as f32 * LANE);
                (points, b - vec2(NODE + 1.0, 0.0), vec2(1.0, 0.0))
            };
            // La línea termina donde empieza la punta.
            let mut points = points;
            if let Some(last) = points.last_mut() {
                *last = tip - along * 6.0;
            }
            let (color, dash) = match style(e) {
                Line::Solid(color) => (color, None),
                Line::Dashed(color) => (color, Some(0.0)),
                Line::Moving(color) => {
                    ui.ctx().request_repaint_after(SPINNER_FRAME);
                    (color, Some((time * 16.0).rem_euclid(8.0)))
                }
            };
            let stroke = Stroke::new(1.5, color);
            match dash {
                None => {
                    painter.add(egui::Shape::line(points, stroke));
                }
                Some(offset) => {
                    painter.extend(egui::Shape::dashed_line_with_offset(
                        &points,
                        stroke,
                        &[4.0],
                        &[4.0],
                        offset,
                    ));
                }
            }
            let side = along.rot90() * 4.5;
            let back = tip - along * 7.0;
            painter.add(egui::Shape::convex_polygon(
                vec![tip, back + side, back - side],
                color,
                Stroke::NONE,
            ));
        }
    }

    /// El recuadro de «Integrar», que va cuando están todas.
    fn integrate(&self, ui: &Ui) {
        let r = self.foot;
        let corners = [
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
            r.left_top(),
        ];
        (ui.painter()).extend(egui::Shape::dashed_line(
            &corners,
            Stroke::new(1.0, tint(0.14)),
            4.0,
            4.0,
        ));
        let text = t(
            "Al final, «Integrar» fusiona las ramas en una feat/… nueva: no toca tu rama principal.",
        );
        cell(ui, r.shrink2(vec2(16.0, 0.0)), text, 12.0, faint_text());
    }
}

/// Las columnas de una tarjeta: la primera ocupa lo que dejan las de en medio (`middle`) y la
/// última (`last`). Las de en medio se achican con la tarjeta y, si es muy angosta, quedan en cero.
fn columns(card: Rect, middle: &[f32], last: f32) -> Vec<Rect> {
    let scale = match card.width() {
        w if w < 640.0 => 0.0,
        w => (w / 880.0).min(1.0),
    };
    let mut right = card.max.x - 16.0;
    let mut found = Vec::new();
    for width in [last]
        .into_iter()
        .chain(middle.iter().rev().map(|w| w * scale))
    {
        found.push(Rect::from_x_y_ranges(right - width..=right, card.y_range()));
        if width > 0.0 {
            right -= width + 16.0;
        }
    }
    let left = card.min.x + 16.0;
    let first = Rect::from_x_y_ranges(left..=right.max(left), card.y_range());
    found.push(first);
    found.reverse();
    found
}

/// Un texto de una línea centrado en vertical en su columna; nada si la columna no entró.
fn cell(ui: &Ui, rect: Rect, text: &str, size: f32, color: Color32) {
    if rect.width() >= 1.0 {
        overlay::line_at(ui.painter(), rect, text, FontId::proportional(size), color);
    }
}

/// Los títulos de las columnas.
fn headings(ui: &Ui, columns: &[Rect], titles: &[&str]) {
    for (rect, title) in columns.iter().zip(titles) {
        cell(ui, *rect, title, 11.5, faint_text());
    }
}

/// El fondo de la tarjeta de una subtarea.
fn row_card(ui: &Ui, rect: Rect, selected: bool) {
    let accent = theme().accent();
    let (fill, stroke) = if selected {
        let stroke = Stroke::new(1.5, mix(panel_fill(), accent, 0.75));
        (mix(tint(0.028), accent, 0.08), stroke)
    } else {
        let over = ui.rect_contains_pointer(rect);
        (
            tint(0.028),
            Stroke::new(1.0, tint(if over { 0.20 } else { 0.11 })),
        )
    };
    (ui.painter()).rect(rect, 10.0, fill, stroke, StrokeKind::Inside);
}

/// Una ronda, a la izquierda de sus tarjetas: su nombre, cuándo va y «Aprobar sola».
fn round_cell(
    ui: &mut Ui,
    rect: Rect,
    round: usize,
    hint: &str,
    auto: bool,
    out: &mut Vec<Intent>,
) {
    let mut ui = region(ui, rect);
    ui.spacing_mut().item_spacing.y = 3.0;
    let title = tf("Ronda {n}", &[("n", &round.to_string())]);
    ui.label(RichText::new(title).font(medium(13.0)).color(theme().fg));
    let hint = RichText::new(hint).size(11.5).color(faint_text());
    ui.add(egui::Label::new(hint).truncate());
    auto_chip(&mut ui, round, auto, out);
}

/// El círculo de una subtarea que terminó bien.
fn done_node(ui: &Ui, center: Pos2) {
    (ui.painter()).circle(center, 10.5, tint(0.06), Stroke::new(1.0, tint(0.16)));
    draw_icon_size(ui, Icon::Check, center, dim_text(), 12.0);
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
        .desired_rows(9)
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
}

/// «Las ramas salen de develop fa62b45 …» y el atajo al Grafo, arriba de las subtareas.
fn head_line(ui: &mut Ui, o: &Orchestrate, out: &mut Vec<Intent>) {
    ui.horizontal(|ui| {
        ui.set_height(26.0);
        note(ui, t("Las ramas salen de"));
        match &o.head {
            Some(head) => {
                overlay::badge(ui, &head.branch, theme().fg);
                let hash = RichText::new(&head.hash)
                    .monospace()
                    .size(11.5)
                    .color(dim_text());
                ui.label(hash);
            }
            None => note(ui, t("la rama actual")),
        }
        right(ui, |ui| {
            if Button::new(t("Ver historial en el Grafo"), Kind::Ghost)
                .icon(Icon::ExternalLink)
                .small()
                .show(ui)
                .clicked()
            {
                out.push(Intent::OpenGraph);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(head) = &o.head {
                    let subject = RichText::new(&head.subject).size(12.0).color(faint_text());
                    ui.add(egui::Label::new(subject).truncate());
                }
            });
        });
    });
}

/// "#1 #2": los números de unas subtareas, como se ven en sus círculos.
fn numbers(list: impl IntoIterator<Item = usize>) -> String {
    let list: Vec<String> = list.into_iter().map(|j| format!("#{}", j + 1)).collect();
    list.join(" ")
}

/// El plan a revisar, a la izquierda: de dónde salen las ramas, los choques entre subtareas y
/// las tarjetas por ronda, con el grafo de dependencias a su izquierda.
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
    head_line(ui, o, out);
    match o.linking {
        Some(a) => note(
            ui,
            &tf(
                "Elige otro círculo para unirlo con #{a} (Esc cancela).",
                &[("a", &(a + 1).to_string())],
            ),
        ),
        None => note(
            ui,
            t(
                "Cada subtarea abre una pestaña con su propia rama. Haz clic en una para editarla, o en un círculo y luego en otro para poner o quitar una dependencia.",
            ),
        ),
    }

    let rows = clashes(subtasks, files);
    let board = plan_board(ui, o, subtasks, offered, team, &rows, out);
    files_table(ui, &board, subtasks, &rows, out);
    ui.add_space(4.0);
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
    if !availability.is_empty() {
        note(ui, availability);
    }
}

/// Las subtareas del plan, una por fila: cuándo empieza cada una, con cuáles puede chocar y su
/// agente. Un clic en una tarjeta la abre a la derecha; en su círculo, la une con otra.
#[allow(clippy::too_many_arguments)]
fn plan_board(
    ui: &mut Ui,
    o: &mut Orchestrate,
    subtasks: &[Subtask],
    offered: &[String],
    team: &[Member],
    rows: &[(String, Vec<usize>)],
    out: &mut Vec<Intent>,
) -> Board {
    let refs: Vec<&Subtask> = subtasks.iter().collect();
    let round_of = rounds(&refs);
    let board = Board::new(ui, &refs);
    headings(
        ui,
        &columns(board.headings, &PLAN_COLUMNS, LAST),
        &[
            t("Subtarea"),
            t("Empieza"),
            t("Puede chocar con"),
            t("Agente"),
        ],
    );
    for (r, rect) in board.rounds.iter().enumerate() {
        let members = || (0..subtasks.len()).filter(|&i| round_of[i] == r + 1);
        let hint = match (r, members().count()) {
            (0, 1) => t("empieza al lanzar"),
            (0, _) => t("empiezan juntas"),
            (_, 1) => t("empieza sola"),
            _ => t("empiezan solas"),
        };
        let auto = members().all(|i| subtasks[i].auto);
        round_cell(ui, *rect, r + 1, hint, auto, out);
    }
    let lit = o.linking.or(o.expanded);
    board.lines(ui, lit, |e| {
        let on = lit.is_some_and(|i| i == e.from || i == e.to);
        Line::Solid(if on { theme().accent() } else { tint(0.24) })
    });
    let waits = waits(subtasks);
    for (i, s) in subtasks.iter().enumerate() {
        let (card, node) = (board.cards[i], board.nodes[i]);
        let selected = o.expanded == Some(i);
        row_card(ui, card, selected);
        let at = columns(card, &PLAN_COLUMNS, LAST);
        let title = medium(13.5);
        overlay::line_at(ui.painter(), at[0], &s.title, title, theme().fg);
        let when = match s.after.is_empty() {
            true => t("al lanzar").to_string(),
            false => tf(
                "después de {lista}",
                &[("lista", &numbers(s.after.iter().copied()))],
            ),
        };
        cell(ui, at[1], &when, 12.5, dim_text());
        // Con quién choca de verdad: en la fila del archivo también están las que ya van en orden.
        let clash = (0..subtasks.len()).filter(|&j| {
            let parallel = j != i && !waits[i].contains(&j) && !waits[j].contains(&i);
            parallel && (rows.iter()).any(|(_, who)| who.contains(&i) && who.contains(&j))
        });
        let clash = numbers(clash);
        if clash.is_empty() {
            cell(ui, at[2], t("nadie"), 12.5, tint(0.35));
        } else if at[2].width() >= 1.0 {
            let dot = at[2].left_center() + vec2(3.0, 0.0);
            ui.painter().circle_filled(dot, 3.0, theme().ansi[3]);
            let text = at[2].with_min_x(at[2].min.x + 14.0);
            cell(ui, text, &clash, 12.5, dim_text());
        }
        let size = vec2(at[3].width(), 28.0);
        let menu = Rect::from_center_size(at[3].center(), size);
        executor_menu(&mut region(ui, menu), i, &s.executor, offered, team, out);
        let circle = Rect::from_center_size(node, vec2(2.0 * NODE, 2.0 * NODE));
        link_circle(&mut region(ui, circle), o, subtasks, i, out);
        if clicked_card(ui, card) && !selected {
            o.open_editor(Some(i));
        }
    }
    board.integrate(ui);
    board
}

/// Los archivos que tocan subtareas que irían en paralelo, alineados con las tarjetas del plan:
/// qué archivos, quiénes los cambian a la vez y «Encadenar», para que vayan una después de otra.
fn files_table(
    ui: &mut Ui,
    board: &Board,
    subtasks: &[Subtask],
    rows: &[(String, Vec<usize>)],
    out: &mut Vec<Intent>,
) {
    // Los archivos que cambian las mismas subtareas van juntos: encadenarlas los resuelve todos.
    let mut groups: Vec<(Vec<&str>, &Vec<usize>)> = Vec::new();
    for (file, who) in rows {
        match groups.iter_mut().find(|(_, w)| *w == who) {
            Some((files, _)) => files.push(file),
            None => groups.push((vec![file], who)),
        }
    }
    if groups.is_empty() {
        return;
    }
    let refs: Vec<&Subtask> = subtasks.iter().collect();
    let rounds = rounds(&refs);
    ui.add_space(16.0);
    let (top, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    (ui.painter()).hline(top.x_range(), top.center().y, Stroke::new(1.0, border()));
    ui.add_space(8.0);
    for (n, (files, who)) in groups.iter().enumerate() {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        if n == 0 {
            let label = row.with_max_x(row.min.x + ROUND);
            overlay::line_at(
                ui.painter(),
                label,
                t("Pueden chocar"),
                medium(13.0),
                theme().fg,
            );
        }
        let at = columns(row.with_min_x(board.foot.min.x), &PLAN_COLUMNS, LAST);
        // Quiénes chocan va desde la columna «Empieza»; si la tarjeta es angosta, bajo el archivo.
        let wide = at[1].width() >= 1.0;
        let (left, right) = (at[0], at[1].with_max_x(at[2].max.x));
        let half = |r: Rect| r.shrink2(vec2(0.0, 5.0)).split_top_bottom_at_fraction(0.5);
        let (name, (up, down)) = match wide {
            true => (left, half(right)),
            false => (half(left).0, (half(left).1, Rect::ZERO)),
        };
        let files = files.join(" · ");
        let mono = FontId::monospace(12.0);
        overlay::line_at(ui.painter(), name, &files, mono, theme().fg);
        ui.interact(name, ui.scope_id().with(("choque", n)), Sense::hover())
            .on_hover_text(files);
        let list = numbers(who.iter().copied());
        let text = tf("lo cambian {lista} a la vez", &[("lista", &list)]);
        cell(ui, up, &text, 12.5, dim_text());
        // En el orden en que ya irían, así no se forma un ciclo.
        let mut order = (*who).clone();
        order.sort_by_key(|&i| (rounds[i], i));
        let list: Vec<String> = order.iter().map(|i| format!("#{}", i + 1)).collect();
        let then = tf(
            "encadenadas quedan {orden}",
            &[("orden", &list.join(" → "))],
        );
        cell(ui, down, &then, 11.5, faint_text());
        let button = Rect::from_center_size(at[3].center(), vec2(at[3].width(), 28.0));
        let chain = region(ui, button)
            .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                Button::new(t("Encadenar"), Kind::Secondary)
                    .small()
                    .show(ui)
            })
            .inner;
        let tip = t(
            "Estas subtareas cambian el mismo archivo al mismo tiempo. Encadenar hace que cada una espere a la anterior.",
        );
        if chain.on_hover_text(tip).clicked() {
            out.push(Intent::Chain(order));
        }
    }
    ui.add_space(8.0);
}

/// El panel de la derecha del plan: la subtarea elegida, para editarla.
fn review_side(
    ui: &mut Ui,
    o: &mut Orchestrate,
    subtasks: &[Subtask],
    offered: &[String],
    team: &[Member],
    out: &mut Vec<Intent>,
) {
    if o.expanded.is_none_or(|i| i >= subtasks.len()) && !subtasks.is_empty() {
        o.open_editor(Some(0));
    }
    let Some(i) = o.expanded else {
        return;
    };
    let s = &subtasks[i];
    let refs: Vec<&Subtask> = subtasks.iter().collect();
    let round = rounds(&refs)[i];
    note(
        ui,
        &tf(
            "Subtarea {n} · Ronda {r}",
            &[("n", &(i + 1).to_string()), ("r", &round.to_string())],
        ),
    );
    editor(ui, o.editor, i, subtasks, out);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        note(ui, t("Agente"));
        right(ui, |ui| {
            executor_menu(ui, i, &s.executor, offered, team, out)
        });
    });
    let branch = o.head.as_ref().map_or("", |h| h.branch.as_str());
    let base = match s.after.split_first() {
        None => tf(
            "Arranca en su propio worktree desde {rama}.",
            &[("rama", branch)],
        ),
        Some((first, [])) => tf(
            "Arranca en su propio worktree desde la rama de #{n}: ve su código.",
            &[("n", &(first + 1).to_string())],
        ),
        Some((first, _)) => tf(
            "Arranca en su propio worktree desde la rama de #{n} y le fusiona las de las demás que necesita: ve el código de todas.",
            &[("n", &(first + 1).to_string())],
        ),
    };
    let text = RichText::new(base).size(12.0).color(dim_text());
    ui.add(egui::Label::new(text).wrap());
    ui.add_space(8.0);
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
            let text = RichText::new(line).size(11.0).color(dim_text()).monospace();
            ui.add(egui::Label::new(text).truncate());
        }
        if summary.dirty {
            note(
                ui,
                t("Tiene cambios sin commitear: no entran en lo que se aprueba"),
            );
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
    ui.horizontal_wrapped(|ui| {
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

/// El seguimiento, a la izquierda: el avance, el consumo, lo que te necesita y las subtareas en el
/// mismo tablero que el plan (una línea punteada es una dependencia que todavía se espera). Un
/// clic en una tarjeta la abre en el panel de la derecha, con sus acciones.
fn running(ui: &mut Ui, o: &mut Orchestrate, spend: &Spend, out: &mut Vec<Intent>) {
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
    attention(ui, o, out);

    let refs: Vec<&Subtask> = o.plan.iter().map(|(s, _)| s).collect();
    let runs: Vec<&Run> = o.plan.iter().map(|(_, run)| run).collect();
    let round_of = rounds(&refs);
    let active = active_round(&round_of, &runs);
    let board = Board::new(ui, &refs);
    headings(
        ui,
        &columns(board.headings, &RUN_COLUMNS, LAST),
        &[
            t("Subtarea"),
            t("Ahora"),
            t("Cambios"),
            t("Tiempo"),
            t("Estado"),
        ],
    );
    for (r, rect) in board.rounds.iter().enumerate() {
        let hint = match active {
            Some(active) if r + 1 == active => t("en curso"),
            Some(active) if r + 1 > active => t("a continuación"),
            _ => t("terminada"),
        };
        let auto = (refs.iter().zip(&round_of)).all(|(s, &of)| of != r + 1 || s.auto);
        round_cell(ui, *rect, r + 1, hint, auto, out);
    }
    board.lines(ui, o.expanded, |e| {
        let run = runs[e.from];
        let (_, color, why) = status(run, &refs[e.from].title);
        let lit = o.expanded.is_some_and(|i| i == e.from || i == e.to);
        let color = match run {
            _ if why.is_some() => color,
            _ if lit => theme().accent(),
            _ => tint(0.28),
        };
        match run {
            Run::Working { .. } => Line::Moving(color),
            _ if run.succeeded() => Line::Solid(color),
            _ => Line::Dashed(color),
        }
    });

    let mut working = false;
    let mut picked = None;
    for (i, (s, run)) in o.plan.iter().enumerate() {
        let (card, node) = (board.cards[i], board.nodes[i]);
        let (label, color, why) = status(run, &s.title);
        row_card(ui, card, o.expanded == Some(i));
        if matches!(run, Run::Working { .. }) {
            working = true;
            spinner(ui, node, 10.0, theme().accent(), time);
        } else if run.succeeded() {
            done_node(ui, node);
        } else {
            let circle = Rect::from_center_size(node, vec2(2.0 * NODE, 2.0 * NODE));
            number(&mut region(ui, circle), i + 1);
        }
        let at = columns(card, &RUN_COLUMNS, LAST);
        // El título y, debajo, su agente.
        let (up, down) = at[0].split_top_bottom_at_y(card.center().y + 2.0);
        let up = up.with_min_y(up.max.y - 20.0);
        region(ui, up)
            .add(title_label(&s.title, run, time).truncate())
            .on_hover_text(&s.prompt);
        let agent = down.with_max_y(down.min.y + 18.0);
        cell(ui, agent, &display_name(&s.executor), 11.5, faint_text());
        let now = now(o, i, why.as_deref());
        cell(ui, at[1], &now, 12.5, dim_text());
        if at[1].width() >= 1.0 {
            ui.interact(at[1], ui.scope_id().with(("ahora", i)), Sense::hover())
                .on_hover_text(now);
        }
        let review = run.branch().and_then(|branch| o.reviews.get(branch));
        if let Some(changed) = review.and_then(|r| changed_lines(&r.stat)) {
            cell(ui, at[2], &changed, 12.5, dim_text());
        }
        if let Some(time) = working_time(o, run) {
            cell(ui, at[3], &elapsed(time), 12.5, dim_text());
        }
        // Un punto solo si te necesita: lo demás se lee sin llamar la atención.
        let mut state = at[4];
        if needs_you(run, &s.title) {
            (ui.painter()).circle_filled(state.left_center() + vec2(3.0, 0.0), 3.0, color);
            state.min.x += 14.0;
        }
        let color = match run {
            Run::Review { .. } => theme().fg,
            _ if run.succeeded() => dim_text(),
            _ => color,
        };
        cell(ui, state, label, 12.5, color);
        if clicked_card(ui, card) {
            picked = Some(i);
        }
    }
    board.integrate(ui);
    if picked.is_some() {
        o.expanded = picked;
    }
    if working {
        ui.ctx().request_repaint_after(SPINNER_FRAME);
    }
}

/// Arriba del seguimiento: la primera subtarea que te necesita, con el botón para ir a ella; si
/// ninguna, qué hacer cuando un agente termine.
fn attention(ui: &mut Ui, o: &mut Orchestrate, out: &mut Vec<Intent>) {
    let first = (o.plan.iter()).position(|(s, run)| needs_you(run, &s.title));
    let Some(i) = first else {
        note(
            ui,
            t(
                "Cuando un agente acabe, revisa su trabajo, confirma que hizo commit y escribe /exit. Las que dependen de él empiezan solas.",
            ),
        );
        return;
    };
    let (s, run) = &o.plan[i];
    let (_, color, _) = status(run, &s.title);
    let args = [("n", &*(i + 1).to_string()), ("titulo", s.title.as_str())];
    let text = match run {
        Run::Review { .. } => tf("#{n} {titulo} espera tu revisión", &args),
        _ => tf("#{n} {titulo} necesita atención", &args),
    };
    let inspect = matches!(run, Run::Review { .. } | Run::CheckFailed { .. });
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let stroke = Stroke::new(1.0, tint(0.14));
    (ui.painter()).rect(rect, 10.0, tint(0.028), stroke, StrokeKind::Inside);
    (ui.painter()).circle_filled(rect.left_center() + vec2(18.0, 0.0), 4.0, color);
    let inner = rect.shrink2(vec2(8.0, 0.0));
    let clicked = region(ui, inner)
        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if inspect {
                t("Revisar cambios")
            } else {
                t("Ver")
            };
            let button = Button::new(label, Kind::Secondary).small().show(ui);
            let left = ui.available_rect_before_wrap();
            let text_rect = left.with_min_x(left.min.x + 24.0);
            overlay::line_at(ui.painter(), text_rect, &text, medium(13.0), theme().fg);
            button.clicked()
        })
        .inner;
    if clicked {
        if inspect {
            out.push(Intent::Inspect(i));
        } else {
            o.expanded = Some(i);
        }
    }
}

/// Si una subtarea lanzada espera algo de ti: revisarla o resolver un problema.
fn needs_you(run: &Run, title: &str) -> bool {
    matches!(run, Run::Review { .. }) || run.label(title).1
}

/// Cuánto lleva trabajando su agente.
fn working_time(o: &Orchestrate, run: &Run) -> Option<Duration> {
    let Run::Working { pane, .. } = run else {
        return None;
    };
    o.since.get(pane).map(|since| since.elapsed())
}

/// En qué está una subtarea lanzada: el problema si lo hay, a quién espera, o su rama.
fn now(o: &Orchestrate, i: usize, why: Option<&str>) -> String {
    let (s, run) = &o.plan[i];
    match run {
        _ if why.is_some() => (why.unwrap_or_default().lines().next())
            .unwrap_or_default()
            .to_string(),
        Run::Waiting => waiting_on(o, s),
        Run::Working { branch, .. } if o.committed.contains(branch) => t("Ya hizo commit").into(),
        _ => run.branch().unwrap_or_default().to_string(),
    }
}

/// «+38 −4», del resumen con que termina un `git diff --stat`.
fn changed_lines(stat: &str) -> Option<String> {
    let last = stat.lines().last()?;
    let count = |what: &str| {
        (last.split(", ").find(|part| part.contains(what)))
            .and_then(|part| part.split_whitespace().next())
            .unwrap_or("0")
    };
    (last.contains("changed")).then(|| format!("+{} −{}", count("insertion"), count("deletion")))
}

/// El título de una subtarea lanzada. Mientras su agente trabaja, un destello lo recorre: es lo
/// que se le pidió, y se ve que sigue en marcha sin leer el estado.
fn title_label(title: &str, run: &Run, time: f64) -> egui::Label {
    let font = medium(13.5);
    if matches!(run, Run::Working { .. }) {
        let phase = chrome::sweep(time, SWEEP);
        let job = chrome::shimmer_job(title, font, theme().fg, theme().accent(), phase);
        egui::Label::new(job)
    } else {
        egui::Label::new(RichText::new(title).font(font).color(theme().fg))
    }
}

/// Lo que se dice de una subtarea lanzada bajo su título: ejecutor · tiempo · qué espera.
fn second_line(o: &Orchestrate, i: usize) -> String {
    let (s, run) = &o.plan[i];
    let mut parts = vec![display_name(&s.executor)];
    if let Some(time) = working_time(o, run) {
        parts.push(elapsed(time));
    }
    if let Run::Waiting = run
        && !s.after.is_empty()
    {
        parts.push(waiting_on(o, s));
    }
    parts.join("  ·  ")
}

/// A quiénes espera todavía la subtarea `s`, y cómo va cada una.
fn waiting_on(o: &Orchestrate, s: &Subtask) -> String {
    waiting_text(s.after.iter().map(|&j| {
        let run = &o.plan[j].1;
        (j, run, working_time(o, run))
    }))
}

/// La subtarea que el panel muestra si no elegiste ninguna: la primera que te necesita (por
/// revisar o con un problema), si no la primera que trabaja, si no la primera.
fn first_to_show(o: &Orchestrate) -> usize {
    (o.plan.iter().position(|(s, run)| needs_you(run, &s.title)))
        .or_else(|| (o.plan.iter()).position(|(_, run)| matches!(run, Run::Working { .. })))
        .unwrap_or(0)
}

/// El panel de la derecha del seguimiento: la subtarea elegida, cómo va, lo que hizo y qué hacer
/// con ella.
fn running_side(ui: &mut Ui, o: &mut Orchestrate, spend: &Spend, out: &mut Vec<Intent>) {
    if o.expanded.is_none_or(|i| i >= o.plan.len()) {
        o.expanded = Some(first_to_show(o));
    }
    let Some(i) = o.expanded else {
        return;
    };
    let o = &*o;
    let (s, run) = &o.plan[i];
    let refs: Vec<&Subtask> = o.plan.iter().map(|(s, _)| s).collect();
    let round = rounds(&refs)[i];
    let mut where_ = tf(
        "Subtarea {n} · Ronda {r}",
        &[("n", &(i + 1).to_string()), ("r", &round.to_string())],
    );
    if let Some(branch) = run.branch() {
        where_ = format!("{where_} · {branch}");
    }
    note(ui, &where_);
    let title = RichText::new(&s.title).font(medium(16.0)).color(theme().fg);
    ui.add(egui::Label::new(title).wrap());
    let (label, color, why) = status(run, &s.title);
    ui.horizontal(|ui| {
        overlay::badge(ui, label, color);
        if let Run::Working { branch, .. } = run
            && o.committed.contains(branch)
        {
            overlay::badge(ui, t("Ya hizo commit"), theme().ansi[3]);
        }
        let detail = RichText::new(second_line(o, i))
            .size(12.0)
            .color(dim_text());
        ui.add(egui::Label::new(detail).truncate());
    });
    if let Some(branch) = run.branch() {
        let dir = crate::agents::worktree_path(&o.dir, branch);
        subtask_spend(ui, &dir, spend);
    }
    if let Some(why) = &why {
        ui.add(egui::Label::new(RichText::new(why).size(12.5).color(color)).wrap());
    }
    egui::Frame::new()
        .fill(panel_fill())
        .stroke(Stroke::new(1.0, border()))
        .corner_radius(8.0)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let prompt = RichText::new(&s.prompt).size(12.5).color(dim_text());
            ui.add(egui::Label::new(prompt).wrap());
        });

    // Las acciones de cómo va: «Reintentar» solo vuelve a lanzar una bloqueada. A una que ya
    // terminó o se cerró no la ejecuta de nuevo: mira otra vez sus commits, y así se llama.
    let retry = run.can_retry();
    let test =
        run.branch().is_some() && !matches!(run, Run::Review { .. } | Run::CheckFailed { .. });
    if retry || test || matches!(run, Run::Working { .. }) {
        ui.horizontal_wrapped(|ui| {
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
        ui.add_space(4.0);
        review_card(ui, i, o.reviews.get(branch), failed, out);
        let unlocks: Vec<usize> = (0..o.plan.len())
            .filter(|&j| o.plan[j].0.after.contains(&i))
            .collect();
        if !unlocks.is_empty() && !failed {
            let text = tf(
                "Esperan por ella: {lista}.",
                &[("lista", &numbers(unlocks))],
            );
            note(ui, &text);
        }
    }
}

fn footer(ui: &mut Ui, o: &Orchestrate, step: &Step, out: &mut Vec<Intent>) {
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
                    return;
                }
                let Step::Ready(subtasks, ..) = step else {
                    return;
                };
                if Button::new(t("Volver"), Kind::Ghost)
                    .icon(Icon::ArrowBackUp)
                    .show(ui)
                    .on_hover_text(t("Descarta este plan y tus cambios"))
                    .clicked()
                {
                    out.push(Intent::Back);
                }
                let full = subtasks.len() >= MAX_SUBTASKS;
                let add = Button::new(t("Agregar subtarea"), Kind::Secondary)
                    .icon(Icon::Plus)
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
    fn the_changed_lines_come_from_the_diff_stat() {
        let stat = " a.py | 5 +++--\n 2 files changed, 38 insertions(+), 4 deletions(-)";
        assert_eq!(changed_lines(stat).as_deref(), Some("+38 −4"));
        let stat = " 1 file changed, 1 insertion(+)";
        assert_eq!(changed_lines(stat).as_deref(), Some("+1 −0"));
        assert_eq!(changed_lines(""), None);
    }

    #[test]
    fn the_columns_fit_in_the_card_at_any_width() {
        for width in [300.0, 639.0, 640.0, 900.0, 1600.0] {
            let card = Rect::from_min_size(Pos2::ZERO, vec2(width, CARD));
            let at = columns(card, &RUN_COLUMNS, LAST);
            assert_eq!(at.len(), 5);
            assert!(at[0].width() > 80.0, "{width}: {at:?}");
            assert!(at.windows(2).all(|w| w[0].max.x <= w[1].min.x + 0.01));
        }
    }

    #[test]
    fn model_names_read_like_names() {
        assert_eq!(display_name("claude-opus"), "Opus");
        assert_eq!(display_name("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(display_name("claude-fable-5-2"), "Fable 5.2");
        assert_eq!(display_name("deepseek-pro"), "deepseek-pro");
        // Un agente del catálogo, aunque su id empiece como el de un modelo de Claude.
        assert_eq!(display_name("claude-code"), "Claude Code");
        assert_eq!(display_name("gemini-cli"), "Gemini CLI");
    }

    #[test]
    fn an_own_agent_goes_with_the_cli_it_runs() {
        let member = |id: &str, command: &str| -> Member {
            let (id, command) = (id.into(), command.into());
            (
                Executor {
                    id,
                    use_for: String::new(),
                    command,
                },
                None,
            )
        };
        let team = [
            member(
                "opencode-deepseek-deepseek-v4-pro",
                "opencode -m deepseek/v4",
            ),
            member(
                "deepseek-pro",
                "opencode -m deepseek/deepseek-v4-pro --prompt {prompt}",
            ),
            member("junie", "junie --prompt={prompt}"),
        ];
        let groups = team_groups(&team);
        let ids = |g: &[&Member]| g.iter().map(|m| m.0.id.clone()).collect::<Vec<_>>();
        assert_eq!(groups[0].0, "OpenCode");
        assert_eq!(
            ids(&groups[0].1),
            ["opencode-deepseek-deepseek-v4-pro", "deepseek-pro"]
        );
        assert_eq!(
            (groups[1].0.as_str(), ids(&groups[1].1)),
            ("Tus agentes", vec!["junie".to_string()])
        );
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
