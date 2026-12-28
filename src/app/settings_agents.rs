//! La sección «Agentes» de Configuración: qué CLIs hay, cuáles usa el orquestador, los modelos de
//! Ollama y un formulario para sumar un agente sin editar config.toml a mano.

use super::Orion;
use super::chrome::{LOGO_SPACE, RADIUS, draw_logo, medium, search_field, toggle};
use super::motion;
use super::orchestrate::{display_name, group_name, member_group};
use super::settings::{disclosure, dropdown, group_heading, setting_row};
use crate::agents::{Located, PROVIDERS, Provider, locate, slug};
use crate::colors::theme;
use crate::config::{Agent, Executor, Settings};
use crate::i18n::{t, tf};
use crate::orchestrator::{ExecutorSource, agent_command, catalog_with_sources};
use crate::pty::ShellKind;
use eframe::egui;
use std::time::{Duration, Instant};

/// Lo que recibe el agente al probarlo: corto, y sin nada que una shell pueda interpretar.
const TEST_PROMPT: &str = "Responde solo con OK";

/// Estado de la sección: se conserva mientras Orion siga abierto, así no se pierde lo escrito.
#[derive(Default)]
pub(super) struct AgentsPanel {
    form: Form,
    ollama: super::settings::OllamaModels,
    /// El último programa buscado y qué se encontró, para no recorrer el PATH en cada frame.
    located: Option<(String, Instant, Option<Located>)>,
    /// El nombre del último agente guardado, para confirmarlo.
    saved: Option<String>,
    /// Pulsaste «Probar»: lo recoge `settings_window`, que puede abrir pestañas.
    pub(super) test: Option<TestRun>,
    /// La lista de agentes que no están instalados, abierta.
    show_missing: bool,
    /// Lo escrito en el buscador de modelos de OpenCode.
    search: String,
}

/// Lo que se va a lanzar al probar un agente.
pub(super) struct TestRun {
    name: String,
    command: String,
    /// Es la plantilla del orquestador: el prompt se pone igual que en una subtarea.
    template: bool,
}

/// El formulario «Agregar agente».
#[derive(Default, Clone, PartialEq)]
struct Form {
    /// Índice en `PROVIDERS` de la plantilla elegida; None = personalizado.
    from: Option<usize>,
    name: String,
    command: String,
    worktree: bool,
    orchestrate: bool,
    use_for: String,
    template: String,
}

impl Form {
    /// El formulario relleno con un provider, o vacío.
    fn from_provider(from: Option<usize>) -> Self {
        let Some(provider) = from.and_then(|i| PROVIDERS.get(i)) else {
            return Self::default();
        };
        Self {
            from,
            name: provider.name.into(),
            command: provider.command.into(),
            worktree: true,
            orchestrate: provider.executor.is_some(),
            use_for: provider.use_for.into(),
            template: provider.executor.unwrap_or_default().into(),
        }
    }

    /// El `[[agent]]` que se guarda. Sin «usar en el orquestador», queda solo como acceso.
    fn to_agent(&self) -> Agent {
        let optional = |text: &str| self.orchestrate.then(|| text.trim().to_string());
        Agent {
            name: self.name.trim().into(),
            id: None,
            use_for: optional(&self.use_for),
            executor: optional(&self.template),
            command: self.command.trim().into(),
            worktree: self.worktree,
        }
    }

    /// «Probar» usa la plantilla del orquestador si está activa; si no, el comando.
    fn test_run(&self) -> Option<TestRun> {
        let template = self.orchestrate && !self.template.trim().is_empty();
        let command = if template {
            &self.template
        } else {
            &self.command
        };
        let command = command.trim();
        let name = match self.name.trim() {
            "" => t("prueba"),
            name => name,
        };
        (!command.is_empty()).then(|| TestRun {
            name: name.into(),
            command: command.into(),
            template,
        })
    }
}

/// Lo que impide guardar (errores) y lo que conviene saber antes (avisos).
#[derive(Default, Debug)]
struct Check {
    errors: Vec<String>,
    warnings: Vec<String>,
}

fn check(form: &Form, settings: &Settings) -> Check {
    let mut check = Check::default();
    let name = form.name.trim();
    let id = slug(name);
    if name.is_empty() {
        check.errors.push(t("Ponle un nombre.").into());
    } else if let Some(other) = settings.agents.iter().find(|a| {
        a.name.trim().to_lowercase() == name.to_lowercase()
            || a.id.clone().unwrap_or_else(|| slug(&a.name)) == id
    }) {
        check.errors.push(tf(
            "Ya tienes un agente con ese nombre o id: «{nombre}».",
            &[("nombre", &other.name)],
        ));
    }
    if form.command.trim().is_empty() {
        check
            .errors
            .push(t("Escribe el comando que abre el agente.").into());
    }
    // En la paleta, un agente con el nombre de uno detectado y otro comando se vería dos veces.
    if PROVIDERS
        .iter()
        .any(|p| p.name.eq_ignore_ascii_case(name) && p.command != form.command.trim())
    {
        check.warnings.push(
            t("Hay un agente conocido con ese nombre: otro nombre evita confundirlos.").into(),
        );
    }
    if !form.orchestrate {
        return check;
    }
    if form.use_for.trim().is_empty() {
        check
            .errors
            .push(t("Di para qué tareas conviene: con eso elige el planificador.").into());
    }
    if form.template.trim().is_empty() {
        check
            .errors
            .push(t("Escribe la plantilla para el orquestador.").into());
    } else if !form.template.contains("{prompt}") {
        check
            .warnings
            .push(t("La plantilla no tiene {prompt}: el prompt se agregará al final.").into());
    }
    if !name.is_empty() {
        if settings.executors.iter().any(|e| e.id == id) {
            check.errors.push(tf(
                "Ya tienes un [[executor]] con el id «{id}», que taparía a este agente.",
                &[("id", &id)],
            ));
        } else if catalog_with_sources(settings).iter().any(|(e, source)| {
            e.id == id && matches!(source, ExecutorSource::Claude | ExecutorSource::Detected)
        }) {
            check.warnings.push(tf(
                "Reemplazará al ejecutor «{id}» que Orion ya ofrece.",
                &[("id", &id)],
            ));
        }
    }
    check
}

/// Lo que se escribe en la pestaña de prueba.
fn test_command(shell: &ShellKind, run: &TestRun) -> String {
    if !run.template {
        return run
            .command
            .replace("{prompt}", &shell.quote_path(TEST_PROMPT));
    }
    let executor = Executor {
        id: "prueba".into(),
        use_for: String::new(),
        command: run.command.clone(),
    };
    agent_command(shell, "prueba", &[executor], TEST_PROMPT)
}

impl Orion {
    /// Abre una pestaña con el agente del formulario. Cierra Configuración: con ella abierta, el
    /// teclado no llega a la terminal. Lo escrito en el formulario se conserva.
    pub(super) fn test_agent(&mut self, ctx: &egui::Context, run: TestRun) {
        let cwd = self
            .tabs
            .get(self.active)
            .and_then(|t| t.focused()?.cwd.clone());
        let name = run.name.clone();
        if self.launch_agent(ctx, cwd, &name, false, |shell| test_command(shell, &run)) {
            self.menu.open = false;
            self.show_toast(tf(
                "Probando {name}. Para guardarlo, vuelve a Configuración → Agentes.",
                &[("name", &name)],
            ));
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        }
        ctx.request_repaint();
    }
}

/// El contenido de la sección. Los cambios van a `new`: la ventana los aplica y los guarda.
pub(super) fn section(ui: &mut egui::Ui, new: &mut Settings, panel: &mut AgentsPanel) {
    known_agents(ui, new, panel);
    difficulty(ui, new);
    local_models(ui, new, panel);
    add_form(ui, new, panel);
    own_entries(ui, new);
}

fn heading(ui: &mut egui::Ui, text: &str) {
    group_heading(ui, text);
}

/// Texto secundario que se ajusta al ancho.
fn quiet(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(11.5).color(theme().muted())).wrap());
}

fn copy_button(ui: &mut egui::Ui, text: &str) {
    if ui.button(t("Copiar")).on_hover_text(text).clicked() {
        ui.ctx().copy_text(text.into());
    }
}

/// Si el orquestador suma solo los agentes instalados, y qué ejecutor preselecciona para cada
/// dificultad. La lista se agrupa por CLI, con el nombre de cada modelo.
fn difficulty(ui: &mut egui::Ui, new: &mut Settings) {
    const PLANNER: &str = "Lo elige el planificador";
    heading(ui, t("Orquestador"));
    setting_row(
        ui,
        t("Sumar los agentes instalados"),
        t("El orquestador también reparte tareas entre los agentes que ya tienes instalados"),
        |ui| {
            toggle(ui, "", &mut new.auto_executors);
        },
    );
    let catalog = catalog_with_sources(new);
    let label = |id: &str| format!("{} · {}", group_name(&member_group(id)), display_name(id));
    for (name, description, value) in [
        (
            t("Subtareas simples"),
            t("Textos, tests puntuales y cambios acotados"),
            &mut new.simple_executor,
        ),
        (
            t("Subtareas complejas"),
            t("Diseño, arquitectura y problemas difíciles"),
            &mut new.complex_executor,
        ),
    ] {
        setting_row(ui, name, description, |ui| {
            let selected = if value.is_empty() {
                t(PLANNER).to_string()
            } else {
                label(value)
            };
            dropdown(
                ui,
                egui::ComboBox::from_id_salt(name)
                    .width(200.0)
                    .selected_text(selected),
                |ui| {
                    ui.selectable_value(value, String::new(), t(PLANNER));
                    let mut last = String::new();
                    for (e, _) in &catalog {
                        let group = member_group(&e.id);
                        if group != last {
                            ui.separator();
                            ui.label(
                                egui::RichText::new(group_name(&group))
                                    .size(11.0)
                                    .color(theme().muted()),
                            );
                            last = group;
                        }
                        ui.selectable_value(value, e.id.clone(), display_name(&e.id));
                    }
                },
            );
        });
    }
}

/// Los agentes que Orion conoce. Los instalados, en una tarjeta con su interruptor y sus modelos;
/// los que faltan, en una lista plegada con el enlace para instalarlos.
fn known_agents(ui: &mut egui::Ui, new: &mut Settings, panel: &mut AgentsPanel) {
    heading(ui, t("Agentes instalados"));
    let installed = crate::agents::installed();
    let broken = crate::agents::broken();
    let catalog = catalog_with_sources(new);
    let mut missing = Vec::new();
    for (i, provider) in PROVIDERS.iter().enumerate() {
        let broken = broken.iter().find(|(j, _)| *j == i).map(|(_, path)| path);
        if installed.contains(&i) || broken.is_some() {
            let broken = broken.map(|p| p.as_path());
            agent_card(ui, new, &catalog, provider, broken, &mut panel.search);
        } else {
            missing.push(provider);
        }
    }
    if missing.len() == PROVIDERS.len() {
        quiet(ui, t("No encontré ningún agente instalado."));
    }
    if missing.is_empty() {
        return;
    }
    ui.add_space(2.0);
    let title = tf(
        "Otros agentes compatibles ({n})",
        &[("n", &missing.len().to_string())],
    );
    if disclosure(ui, &title, panel.show_missing) {
        panel.show_missing = !panel.show_missing;
    }
    let id = ui.scope_id().with("otros-agentes");
    let shown = motion::openness(ui.ctx(), id, panel.show_missing);
    motion::reveal(ui, id, shown, |ui| {
        ui.add_space(4.0);
        for provider in missing {
            setting_row(ui, provider.name, t(provider.about), |ui| {
                copy_button(ui, provider.install);
            });
        }
    });
}

/// Una tarjeta por agente instalado: logo, nombre, de dónde es y si recibe tareas del orquestador.
/// Debajo, sus modelos: los de Claude siempre están; los de Codex se prenden y apagan de a uno;
/// de OpenCode se marcan los favoritos.
fn agent_card(
    ui: &mut egui::Ui,
    new: &mut Settings,
    catalog: &[(Executor, ExecutorSource)],
    provider: &Provider,
    broken: Option<&std::path::Path>,
    search: &mut String,
) {
    let t = theme();
    let id = slug(provider.name);
    egui::Frame::new()
        .fill(t.bg)
        .stroke(egui::Stroke::new(1.0, t.line()))
        .corner_radius(RADIUS + 1.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (logo, _) =
                    ui.allocate_exact_size(egui::vec2(LOGO_SPACE, 34.0), egui::Sense::hover());
                draw_logo(ui, provider.logo, logo.left_center(), t.fg);
                let text = (ui.available_width() - 170.0).max(120.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(text, 34.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(egui::RichText::new(provider.name).font(medium(13.5)));
                        quiet(ui, crate::i18n::t(provider.about));
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    agent_switch(ui, new, catalog, provider, broken.is_some());
                });
            });
            if let Some(path) = broken {
                ui.add_space(6.0);
                ui.colored_label(
                    t.ansi[3],
                    tf(
                        "Instalación rota: falta {ruta}",
                        &[("ruta", &path.display().to_string())],
                    ),
                );
            }
            match provider.command {
                "claude" => {
                    let models: Vec<String> = (catalog.iter())
                        .filter(|(_, source)| *source == ExecutorSource::Claude)
                        .map(|(e, _)| display_name(&e.id))
                        .collect();
                    if !models.is_empty() {
                        models_divider(ui);
                        quiet(
                            ui,
                            &tf("Modelos: {modelos}", &[("modelos", &models.join(" · "))]),
                        );
                    }
                }
                "codex" if broken.is_none() => cli_models(
                    ui,
                    new,
                    &id,
                    &crate::cli_models::codex_models(),
                    crate::cli_models::codex_executor_id,
                    crate::i18n::t(
                        "Codex todavía no guardó su lista de modelos: ábrelo una vez y vuelve. Mientras tanto, el orquestador usa el modelo de su config.toml.",
                    ),
                ),
                "opencode" if broken.is_none() => favorite_models(
                    ui,
                    new,
                    &crate::cli_models::opencode_models(),
                    search,
                ),
                "agy" if broken.is_none() => cli_models(
                    ui,
                    new,
                    &id,
                    &crate::cli_models::antigravity_models(),
                    crate::cli_models::antigravity_executor_id,
                    crate::i18n::t(
                        "Antigravity CLI no devolvió modelos: verifica tu sesión con `agy login`.",
                    ),
                ),
                _ => {}
            }
        });
    ui.add_space(8.0);
}

/// Lo que va a la derecha de la tarjeta: el interruptor del orquestador, o por qué no lo hay.
fn agent_switch(
    ui: &mut egui::Ui,
    new: &mut Settings,
    catalog: &[(Executor, ExecutorSource)],
    provider: &Provider,
    broken: bool,
) {
    let muted = |ui: &mut egui::Ui, text: &str| {
        ui.label(egui::RichText::new(text).size(11.5).color(theme().muted()))
    };
    if broken {
        copy_button(ui, provider.install);
        return;
    }
    if provider.command == "claude" {
        muted(ui, t("Siempre en el orquestador"));
        return;
    }
    if provider.executor.is_none() {
        muted(ui, t("Solo desde la paleta")).on_hover_text(t(
            "Se abre desde la paleta, pero no recibe tareas del orquestador",
        ));
        return;
    }
    let id = slug(provider.name);
    let overridden = catalog.iter().any(|(e, source)| {
        e.id == id && matches!(source, ExecutorSource::Profile | ExecutorSource::Executor)
    });
    let was = overridden || !new.disabled_executors.contains(&id);
    let mut on = was;
    let enabled = new.auto_executors && !overridden;
    ui.add_enabled_ui(enabled, |ui| toggle(ui, t("Orquestador"), &mut on))
        .inner
        .on_disabled_hover_text(if overridden {
            t("Tu configuración ya define este ejecutor: quítalo abajo para usar el detectado")
        } else {
            t("Activa primero «Sumar los agentes instalados»")
        });
    if enabled && on != was {
        set_disabled(new, &id, !on);
    }
}

fn set_disabled(new: &mut Settings, id: &str, off: bool) {
    new.disabled_executors.retain(|d| d != id);
    if off {
        new.disabled_executors.push(id.to_string());
    }
}

fn models_divider(ui: &mut egui::Ui) {
    ui.add_space(8.0);
    let (line, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(line, 0.0, theme().line());
    ui.add_space(8.0);
}

/// Los modelos de un CLI (Codex) dentro de su tarjeta, cada uno con su interruptor.
/// Apagar el CLI entero (`cli_id`) los deja a todos fuera. `none` es lo que se dice sin modelos.
fn cli_models(
    ui: &mut egui::Ui,
    new: &mut Settings,
    cli_id: &str,
    models: &[crate::cli_models::CliModel],
    executor_id: fn(&crate::cli_models::CliModel) -> String,
    none: &str,
) {
    models_divider(ui);
    if models.is_empty() {
        quiet(ui, none);
        return;
    }
    let enabled = new.auto_executors && !new.disabled_executors.iter().any(|d| d == cli_id);
    quiet(ui, t("Modelos que recibe el orquestador"));
    ui.add_space(4.0);
    for model in models {
        let id = executor_id(model);
        let was = !new.disabled_executors.contains(&id);
        let mut on = was;
        ui.horizontal(|ui| {
            let text = (ui.available_width() - 44.0).max(120.0);
            ui.allocate_ui_with_layout(
                egui::vec2(text, 30.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(egui::RichText::new(&model.name).font(medium(12.5)));
                    if !model.about.is_empty() {
                        quiet(ui, &model.about);
                    }
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(enabled, |ui| toggle(ui, "", &mut on))
                    .inner
                    .on_hover_text(tf("Ejecutor «{id}»", &[("id", &id)]));
            });
        });
        if enabled && on != was {
            set_disabled(new, &id, !on);
        }
    }
}

/// Cuántos resultados del buscador se dibujan: OpenCode lista más de cien modelos.
const MATCHES: usize = 15;

/// Las filas a mostrar: siempre los favoritos y, al buscar, hasta `MATCHES` de los demás que
/// contengan todas las palabras. El número es cuántos coinciden y no caben.
fn model_rows<'a>(
    models: &'a [crate::cli_models::CliModel],
    favorites: &[String],
    search: &str,
) -> (Vec<&'a crate::cli_models::CliModel>, usize) {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    let (mut rows, rest): (Vec<_>, Vec<_>) = (models.iter())
        .partition(|m| favorites.contains(&crate::cli_models::opencode_executor_id(m)));
    if words.is_empty() {
        return (rows, 0);
    }
    let found: Vec<_> = (rest.into_iter())
        .filter(|m| {
            // Por el nombre que muestra OpenCode y por el slug que va en `-m`.
            let name = format!("{} {}", m.name, m.slug).to_lowercase();
            words.iter().all(|w| name.contains(w))
        })
        .collect();
    let hidden = found.len().saturating_sub(MATCHES);
    rows.extend(found.into_iter().take(MATCHES));
    (rows, hidden)
}

/// El botón de favorito: una estrella llena o solo su contorno. Dibujada, porque las fuentes no
/// traen ★ ni ☆.
fn star(ui: &mut egui::Ui, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    let label = if on {
        t("Quitar de favoritos")
    } else {
        t("Marcar como favorito")
    };
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    let center = rect.center();
    let points: Vec<egui::Pos2> = (0..10)
        .map(|i| {
            let angle = std::f32::consts::PI * (i as f32 / 5.0 - 0.5);
            let radius = if i % 2 == 0 { 7.0 } else { 3.0 };
            center + egui::vec2(angle.cos(), angle.sin()) * radius
        })
        .collect();
    let lit = on || response.hovered() || response.has_focus();
    let color = if lit { theme().fg } else { theme().muted() };
    if on {
        // La estrella no es convexa: se rellena en triángulos desde el centro.
        for i in 0..10 {
            ui.painter().add(egui::Shape::convex_polygon(
                vec![center, points[i], points[(i + 1) % 10]],
                color,
                egui::Stroke::NONE,
            ));
        }
    }
    ui.painter().add(egui::Shape::closed_line(
        points,
        egui::Stroke::new(1.0, color),
    ));
    response
}

/// Los modelos de OpenCode dentro de su tarjeta: se buscan y se marcan con una estrella.
fn favorite_models(
    ui: &mut egui::Ui,
    new: &mut Settings,
    models: &[crate::cli_models::CliModel],
    search: &mut String,
) {
    models_divider(ui);
    if models.is_empty() {
        quiet(
            ui,
            t(
                "OpenCode no listó ningún modelo: configura un provider en él (`opencode providers`) y vuelve. Mientras tanto, el orquestador usa el modelo que tenga elegido.",
            ),
        );
        return;
    }
    quiet(ui, t("Modelos favoritos: el orquestador recibe solo estos"));
    ui.add_space(4.0);
    let hint = tf(
        "Busca entre {n} modelos",
        &[("n", &models.len().to_string())],
    );
    let width = ui.available_width();
    search_field(ui, search, &hint, width);
    ui.add_space(4.0);
    let (rows, hidden) = model_rows(models, &new.favorite_models, search);
    if rows.is_empty() {
        quiet(
            ui,
            if search.trim().is_empty() {
                t("Sin favoritos, el orquestador usa el modelo que OpenCode tenga elegido.")
            } else {
                t("Ningún modelo coincide.")
            },
        );
    }
    for model in rows {
        let id = crate::cli_models::opencode_executor_id(model);
        let on = new.favorite_models.contains(&id);
        ui.horizontal(|ui| {
            let tip = if on {
                t("Quitar de favoritos")
            } else {
                t("Marcar como favorito")
            };
            if star(ui, on).on_hover_text(tip).clicked() {
                if on {
                    new.favorite_models.retain(|f| *f != id);
                } else {
                    new.favorite_models.push(id.clone());
                }
            }
            ui.label(egui::RichText::new(&model.name).font(medium(12.5)));
            if model.name != model.slug {
                ui.label(egui::RichText::new(&model.slug).color(theme().muted()));
            }
        });
    }
    if hidden > 0 {
        quiet(
            ui,
            &tf(
                "{n} más: escribe algo más para acotar.",
                &[("n", &hidden.to_string())],
            ),
        );
    }
}

/// Un botón por modelo de Ollama. Sin modelos (o sin Ollama) no se muestra nada.
fn local_models(ui: &mut egui::Ui, new: &mut Settings, panel: &mut AgentsPanel) {
    let models = panel.ollama.get(ui.ctx());
    if models.is_empty() {
        return;
    }
    heading(ui, t("Modelos locales de Ollama"));
    let installed = crate::agents::installed();
    let provider = |name: &str| PROVIDERS.iter().position(|p| p.name == name);
    let has = |name: &str| provider(name).is_some_and(|i| installed.contains(&i));
    let (opencode, aider) = (has("OpenCode"), has("Aider"));
    if !opencode {
        let text = if aider {
            t(
                "Tienes Aider, pero no puede recibir la tarea y seguir interactivo. Para usar estos modelos como ejecutores, instala OpenCode.",
            )
        } else {
            t("Para usar estos modelos como ejecutores, instala OpenCode.")
        };
        ui.weak(text);
        if let Some(i) = provider("OpenCode") {
            let install = PROVIDERS[i].install;
            ui.horizontal_wrapped(|ui| {
                ui.monospace(install);
                copy_button(ui, install);
            });
        }
        ui.add_space(4.0);
    } else {
        ui.weak(t(
            "Usan OpenCode: configura en él el provider «ollama» y el modelo, y deja Ollama en marcha.",
        ));
        ui.add_space(4.0);
    }
    for model in &models {
        let offered = crate::local_models::executors_for(model, opencode, aider);
        let added = !offered.is_empty()
            && offered
                .iter()
                .all(|e| new.executors.iter().any(|old| old.id == e.id));
        let description = match offered.first() {
            Some(e) => tf("Ejecutor «{id}»", &[("id", &e.id)]),
            None if opencode => t("Su nombre tiene caracteres que no se admiten").into(),
            None => t("Falta OpenCode").into(),
        };
        setting_row(ui, model, &description, |ui| {
            let label = if added {
                t("Agregado")
            } else {
                t("Agregar como ejecutor")
            };
            let enabled = !added && !offered.is_empty();
            if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                for executor in &offered {
                    if !new.executors.iter().any(|old| old.id == executor.id) {
                        new.executors.push(executor.clone());
                    }
                }
            }
        });
    }
}

fn text_row(
    ui: &mut egui::Ui,
    name: &'static str,
    description: &'static str,
    value: &mut String,
    hint: &'static str,
) {
    setting_row(ui, t(name), t(description), |ui| {
        let width = ui.available_width().min(300.0);
        ui.add(
            egui::TextEdit::singleline(value)
                .hint_text(t(hint))
                .desired_width(width),
        );
    });
}

fn add_form(ui: &mut egui::Ui, new: &mut Settings, panel: &mut AgentsPanel) {
    heading(ui, t("Agregar agente"));
    let before = panel.form.clone();
    setting_row(
        ui,
        t("Plantilla"),
        t("Parte de un agente conocido y completa los campos por ti"),
        |ui| {
            let name = |from: Option<usize>| from.map_or(t("Personalizado"), |i| PROVIDERS[i].name);
            let mut from = panel.form.from;
            dropdown(
                ui,
                egui::ComboBox::from_id_salt("plantilla-agente")
                    .width(180.0)
                    .selected_text(name(from)),
                |ui| {
                    for choice in (0..PROVIDERS.len()).map(Some).chain([None]) {
                        ui.selectable_value(&mut from, choice, name(choice));
                    }
                },
            );
            if from != panel.form.from {
                panel.form = Form::from_provider(from);
            }
        },
    );
    let form = &mut panel.form;
    text_row(
        ui,
        "Nombre",
        "Como se verá en la paleta y el menú",
        &mut form.name,
        "Mi agente",
    );
    text_row(
        ui,
        "Comando",
        "Lo que se escribe en la shell para abrirlo",
        &mut form.command,
        "mi-agente",
    );
    setting_row(
        ui,
        t("Worktree propio"),
        t("Trabaja en su propia rama y carpeta, sin tocar la tuya"),
        |ui| {
            toggle(ui, "", &mut form.worktree);
        },
    );
    setting_row(
        ui,
        t("Usar en el orquestador"),
        t("El orquestador puede darle partes de una tarea"),
        |ui| {
            toggle(ui, "", &mut form.orchestrate);
        },
    );
    if form.orchestrate {
        text_row(
            ui,
            "Para qué sirve",
            "Le llega al planificador (use_for)",
            &mut form.use_for,
            "programar y escribir tests",
        );
        text_row(
            ui,
            "Plantilla con {prompt}",
            "Modo interactivo; que termine con commit",
            &mut form.template,
            "mi-agente --prompt {prompt}",
        );
    }
    if *form != before {
        panel.saved = None;
    }

    let form = panel.form.clone();
    if let Some(program) = form.command.split_whitespace().next() {
        program_status(ui, panel, program);
    }
    // La plantilla puede arrancar otro programa que el comando: ese es el que mira el orquestador.
    if form.orchestrate
        && let Some(program) = form.template.split_whitespace().next()
        && form.command.split_whitespace().next() != Some(program)
        && !matches!(locate(program), Some(Located::Ready(_)))
    {
        ui.colored_label(
            theme().ansi[3],
            tf(
                "⚠ El orquestador no encuentra `{programa}` (el de la plantilla).",
                &[("programa", program)],
            ),
        );
    }
    let check = check(&form, new);
    // Con el formulario sin tocar no se reclama nada.
    if form != Form::default() {
        for error in &check.errors {
            ui.colored_label(theme().ansi[1], error);
        }
        for warning in &check.warnings {
            ui.colored_label(theme().ansi[3], format!("⚠ {warning}"));
        }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let run = form.test_run();
        if ui
            .add_enabled(run.is_some(), egui::Button::new(t("Probar")))
            .on_hover_text(tf(
                "Abre una pestaña en la carpeta actual y cierra esta ventana. Donde diga {prompt} va «{texto}».",
                &[("texto", TEST_PROMPT)],
            ))
            .clicked()
        {
            panel.test = run;
        }
        if ui
            .add_enabled(check.errors.is_empty(), egui::Button::new(t("Guardar")))
            .clicked()
        {
            let agent = form.to_agent();
            panel.saved = Some(agent.name.clone());
            new.agents.push(agent);
            panel.form = Form::default();
        }
        if let Some(name) = &panel.saved {
            ui.colored_label(theme().ansi[2], tf("«{name}» guardado", &[("name", name.as_str())]));
        }
    });
}

/// Si la primera palabra del comando es un programa que se puede ejecutar.
fn program_status(ui: &mut egui::Ui, panel: &mut AgentsPanel, program: &str) {
    let fresh = panel
        .located
        .as_ref()
        .is_some_and(|(name, at, _)| name == program && at.elapsed() < Duration::from_secs(3));
    if !fresh {
        panel.located = Some((program.into(), Instant::now(), locate(program)));
    }
    match panel
        .located
        .as_ref()
        .and_then(|(.., found)| found.as_ref())
    {
        Some(Located::Ready(path)) => ui.colored_label(
            theme().ansi[2],
            tf(
                "✔ Programa encontrado: {ruta}",
                &[("ruta", &path.display().to_string())],
            ),
        ),
        Some(Located::Broken { missing }) => ui.colored_label(
            theme().ansi[3],
            tf(
                "⚠ `{programa}` está roto: falta {ruta}",
                &[
                    ("programa", program),
                    ("ruta", &missing.display().to_string()),
                ],
            ),
        ),
        None => ui.colored_label(
            theme().ansi[3],
            tf("⚠ No encuentro `{programa}`.", &[("programa", program)]),
        ),
    };
}

/// Un botón «Quitar» por cada `[[agent]]` y `[[executor]]` de la configuración.
fn own_entries(ui: &mut egui::Ui, new: &mut Settings) {
    heading(ui, t("Tus agentes"));
    if new.agents.is_empty() {
        ui.weak(t("Todavía no agregaste ninguno."));
    }
    let mut remove = None;
    for (i, agent) in new.agents.iter().enumerate() {
        let mut description = agent.command.clone();
        if agent.use_for.is_some() && agent.executor.is_some() {
            description += t("\nTambién en el orquestador");
        }
        setting_row(ui, &agent.name, &description, |ui| {
            if ui.button(t("Quitar")).clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        new.agents.remove(i);
    }

    heading(ui, t("Tus ejecutores del orquestador"));
    if new.executors.is_empty() {
        ui.weak(t("Todavía no agregaste ninguno."));
    }
    let mut remove = None;
    for (i, executor) in new.executors.iter().enumerate() {
        setting_row(ui, &executor.id, &executor.command, |ui| {
            if ui
                .button(t("Quitar"))
                .on_hover_text(&executor.use_for)
                .clicked()
            {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        new.executors.remove(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_adds_matches_below_the_favorites() {
        let models = crate::cli_models::parse_opencode_models(
            "a/one
b/two
b/three",
        );
        let favorites = vec!["opencode-a-one".to_string()];
        let names = |search: &str| -> Vec<&str> {
            let (rows, _) = model_rows(&models, &favorites, search);
            rows.iter().map(|m| m.name.as_str()).collect()
        };
        assert_eq!(names(""), ["a/one"]);
        assert_eq!(names("B tw"), ["a/one", "b/two"]);
    }
    use crate::pty::SHELLS;

    fn custom() -> Form {
        Form {
            name: " Mi agente ".into(),
            command: "mi-agente".into(),
            orchestrate: true,
            use_for: "programar".into(),
            template: "mi-agente --prompt {prompt}".into(),
            ..Form::default()
        }
    }

    #[test]
    fn every_provider_fills_a_form_that_can_be_saved() {
        for (i, provider) in PROVIDERS.iter().enumerate() {
            let form = Form::from_provider(Some(i));
            let found = check(&form, &Settings::default());
            assert!(found.errors.is_empty(), "{}: {found:?}", provider.name);
            assert_eq!(form.orchestrate, provider.executor.is_some());
        }
        assert!(Form::from_provider(None) == Form::default());
    }

    #[test]
    fn names_and_ids_cannot_repeat() {
        let mut settings = Settings {
            agents: vec![custom().to_agent()],
            ..Settings::default()
        };
        for name in ["MI AGENTE", "mi-agente"] {
            let form = Form {
                name: name.into(),
                ..custom()
            };
            assert_eq!(check(&form, &settings).errors.len(), 1, "{name}");
        }
        settings.agents[0].id = Some("otro".into());
        let form = Form {
            name: "Otro".into(),
            ..custom()
        };
        assert_eq!(check(&form, &settings).errors.len(), 1);
        // Un [[executor]] con ese id taparía al agente, pero solo importa para el orquestador.
        settings.executors = vec![Executor {
            id: "nuevo".into(),
            use_for: "x".into(),
            command: "x {prompt}".into(),
        }];
        let mut form = Form {
            name: "Nuevo".into(),
            ..custom()
        };
        assert_eq!(check(&form, &settings).errors.len(), 1);
        form.orchestrate = false;
        assert!(check(&form, &settings).errors.is_empty());
    }

    #[test]
    fn a_template_without_prompt_is_only_a_warning() {
        let form = Form {
            template: "mi-agente".into(),
            ..custom()
        };
        let found = check(&form, &Settings::default());
        assert!(found.errors.is_empty());
        assert!(found.warnings.iter().any(|w| w.contains("{prompt}")));
    }

    #[test]
    fn the_orchestrator_fields_are_saved_only_when_enabled() {
        let agent = custom().to_agent();
        assert_eq!(agent.name, "Mi agente");
        assert_eq!(agent.use_for.as_deref(), Some("programar"));
        assert!(agent.executor.is_some());
        let plain = Form {
            orchestrate: false,
            ..custom()
        }
        .to_agent();
        assert_eq!((plain.use_for, plain.executor), (None, None));
    }

    #[test]
    fn testing_replaces_the_prompt() {
        let shell = &SHELLS[0];
        let quoted = shell.quote_path(TEST_PROMPT);
        let run = custom().test_run().unwrap();
        assert_eq!(
            test_command(shell, &run),
            format!("mi-agente --prompt {quoted}")
        );
        let plain = Form {
            orchestrate: false,
            ..custom()
        };
        assert_eq!(test_command(shell, &plain.test_run().unwrap()), "mi-agente");
        assert!(Form::default().test_run().is_none());
    }
}
