//! La sección «Asistente» de Configuración: qué modelo sugiere arreglos cuando un comando falla,
//! dónde está (Ollama o una API compatible con OpenAI) y un botón para probarlo.

use super::chrome::toggle;
use super::settings::{dropdown, how_to, setting_row, viewport_id};
use crate::assistant::{AssistantSettings, PRESETS, Protocol};
use crate::colors::theme;
use crate::config::Settings;
use crate::i18n::{t, tf};
use eframe::egui;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Cada cuánto se vuelve a preguntar a Ollama qué modelos tiene (lo mismo que dura su caché).
const MODELS_REFRESH: Duration = Duration::from_secs(30);

/// Estado de la sección: se conserva mientras Orion siga abierto.
#[derive(Default)]
pub(super) struct AssistantPanel {
    /// Los llena un hilo aparte: `ollama list` puede tardar y trabaría la ventana.
    models: Arc<Mutex<Vec<String>>>,
    models_asked: Option<Instant>,
    /// «Probar» en curso.
    testing: Option<Receiver<Result<String, String>>>,
    /// Lo que contestó la última prueba, y con qué configuración (si cambia, ya no vale).
    tested: Option<(AssistantSettings, Result<String, String>)>,
}

pub(super) fn section(ui: &mut egui::Ui, new: &mut Settings, panel: &mut AssistantPanel) {
    let a = &mut new.assistant;
    // Cómo se usa, con las teclas dibujadas como teclas: se entiende de un vistazo.
    how_to(
        ui,
        &[
            (
                super::assist::SHORTCUT,
                t("Cuando un comando falla, pregúntale qué pasó"),
            ),
            ("→", t("Escribe el arreglo en la línea, sin ejecutarlo")),
            ("Esc", t("Descarta la sugerencia")),
        ],
    );
    ui.add_space(10.0);
    setting_row(
        ui,
        t("Activar el asistente"),
        t("Cuando un comando falla, te ofrece preguntarle a un modelo qué pasó. Viene apagado"),
        |ui| {
            toggle(ui, "", &mut a.enabled);
        },
    );
    ui.add_enabled_ui(a.enabled, |ui| {
        provider(ui, a);
        model(ui, a, panel);
        setting_row(
            ui,
            t("Preguntar sin que lo pidas"),
            &tf(
                "Al fallar un comando le pregunta enseguida, sin esperar a que aprietes {tecla}",
                &[("tecla", super::assist::SHORTCUT)],
            ),
            |ui| {
                toggle(ui, "", &mut a.auto_suggest);
            },
        );
        setting_row(
            ui,
            t("Líneas de salida"),
            t("Cuántas líneas del final del error ve el modelo: más contexto, más tokens"),
            |ui| {
                ui.add(egui::DragValue::new(&mut a.max_output_lines).range(5..=400));
            },
        );
        privacy(ui, a);
        test(ui, a, panel);
    });
}

/// El proveedor (un menú que llena la URL, el modelo y la variable) y su URL.
fn provider(ui: &mut egui::Ui, a: &mut AssistantSettings) {
    let current = PRESETS
        .iter()
        .find(|p| p.provider == a.provider && p.base_url == a.base_url.trim())
        .map_or(
            match a.provider {
                Protocol::Ollama => "Ollama",
                Protocol::OpenAi => t("Compatible con OpenAI"),
            },
            |p| p.name,
        );
    setting_row(
        ui,
        t("Proveedor"),
        t("Ollama corre en tu equipo; el resto, en la nube"),
        |ui| {
            dropdown(
                ui,
                egui::ComboBox::from_id_salt("assistant-provider").selected_text(current),
                |ui| {
                    for preset in &PRESETS {
                        if ui
                            .selectable_label(current == preset.name, preset.name)
                            .clicked()
                        {
                            a.provider = preset.provider;
                            a.base_url = preset.base_url.into();
                            a.model = preset.model.into();
                            a.api_key_env = preset.api_key_env.into();
                        }
                    }
                },
            );
        },
    );
    let (hint, description) = match a.provider {
        Protocol::Ollama => (
            crate::assistant::OLLAMA_URL,
            t("Vacía = Ollama en este equipo"),
        ),
        Protocol::OpenAi => (
            "https://api.deepseek.com",
            t("Sin /chat/completions: Orion lo agrega"),
        ),
    };
    setting_row(ui, t("URL de la API"), description, |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut a.base_url)
                .hint_text(hint)
                .desired_width(240.0),
        );
    });
    if a.provider == Protocol::OpenAi {
        let name = a.api_key_env.trim();
        let status = if name.is_empty() {
            t("Vacía = sin clave (servidores locales)").to_string()
        } else if std::env::var(name).is_ok_and(|v| !v.trim().is_empty()) {
            tf("{nombre} está definida", &[("nombre", name)])
        } else if cfg!(unix) {
            tf(
                "Se busca {nombre} en tu shell al preguntar",
                &[("nombre", name)],
            )
        } else {
            tf(
                "{nombre} no está definida: créala y reinicia Orion",
                &[("nombre", name)],
            )
        };
        setting_row(ui, t("Variable con la clave"), &status, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut a.api_key_env)
                    .hint_text("DEEPSEEK_API_KEY")
                    .desired_width(240.0),
            )
            .on_hover_text(
                t("La clave no se guarda en config.toml: va en una variable de entorno (ej. export DEEPSEEK_API_KEY=… en tu ~/.zshrc)."),
            );
        });
    }
}

/// El modelo: con Ollama, un menú con los que tienes descargados; si no, el nombre a mano.
fn model(ui: &mut egui::Ui, a: &mut AssistantSettings, panel: &mut AssistantPanel) {
    if a.provider == Protocol::Ollama
        && panel
            .models_asked
            .is_none_or(|at| at.elapsed() >= MODELS_REFRESH)
    {
        panel.models_asked = Some(Instant::now());
        let (models, ctx) = (panel.models.clone(), ui.ctx().clone());
        std::thread::spawn(move || {
            let found = crate::local_models::ollama_models();
            *models.lock().unwrap_or_else(|e| e.into_inner()) = found;
            ctx.request_repaint_of(egui::ViewportId::ROOT);
            ctx.request_repaint_of(viewport_id());
        });
    }
    let models = panel
        .models
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let description = match a.provider {
        Protocol::Ollama if models.is_empty() => t("Descarga uno con: ollama pull qwen2.5-coder"),
        Protocol::Ollama => t("Uno de los que tienes descargados"),
        Protocol::OpenAi => t("El nombre que usa la API (ej. deepseek-chat)"),
    };
    setting_row(ui, t("Modelo"), description, |ui| {
        if a.provider == Protocol::Ollama && !models.is_empty() {
            let selected = if a.model.is_empty() {
                t("Elige uno")
            } else {
                &a.model
            };
            dropdown(
                ui,
                egui::ComboBox::from_id_salt("assistant-model").selected_text(selected.to_string()),
                |ui| {
                    for m in &models {
                        ui.selectable_value(&mut a.model, m.clone(), m);
                    }
                },
            );
        } else {
            ui.add(egui::TextEdit::singleline(&mut a.model).desired_width(240.0));
        }
    });
}

/// Con un proveedor remoto, qué sale del equipo.
fn privacy(ui: &mut egui::Ui, a: &AssistantSettings) {
    if !a.is_remote() {
        return;
    }
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(tf(
            "Con un proveedor en la nube, el comando que falló, tu carpeta y las últimas {lineas} líneas de su salida salen de tu equipo. Orion tapa los secretos obvios (API_KEY=…, tokens, Authorization), pero no todos.",
            &[("lineas", &a.max_output_lines.to_string())],
        ))
        .size(11.5)
        .color(theme().ansi[3]),
    );
    ui.add_space(6.0);
}

/// «Probar»: una pregunta corta para confirmar la URL, la clave y el modelo.
fn test(ui: &mut egui::Ui, a: &AssistantSettings, panel: &mut AssistantPanel) {
    if let Some(rx) = &panel.testing
        && let Ok(result) = rx.try_recv()
    {
        panel.testing = None;
        panel.tested = Some((a.clone(), result));
    }
    // Si cambiaste algo después de probar, el resultado ya no dice nada.
    if panel.tested.as_ref().is_some_and(|(s, _)| s != a) {
        panel.tested = None;
    }
    let status = match (&panel.testing, &panel.tested) {
        (Some(_), _) => t("Preguntando…").to_string(),
        (None, Some((_, Ok(text)))) => format!("✓ {text}"),
        (None, Some((_, Err(e)))) => e.clone(),
        (None, None) => a
            .missing()
            .map_or(t("Manda una pregunta corta al modelo").into(), Into::into),
    };
    setting_row(ui, t("Probar"), &status, |ui| {
        let ready = panel.testing.is_none() && a.missing().is_none();
        if ui
            .add_enabled(ready, egui::Button::new(t("Probar")))
            .clicked()
        {
            let ctx = ui.ctx().clone();
            panel.testing = Some(crate::assistant::test(a.clone(), move || {
                ctx.request_repaint_of(egui::ViewportId::ROOT);
                ctx.request_repaint_of(viewport_id());
            }));
        }
    });
}
