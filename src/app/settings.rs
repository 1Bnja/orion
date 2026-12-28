//! Ventana de configuración: una barra de secciones a la izquierda y los ajustes de la elegida a la derecha.

use super::MAC;
use super::Orion;
use super::chrome::{
    Icon, RADIUS, draw_icon, draw_icon_size, icon_button, medium, paint_icon_turned,
    row_background, selectable_row, toggle,
};
use super::menu::{self, SettingsMenu, color_table};
use super::motion::{self, Highlight};
use super::{settings_agents, settings_assistant, settings_usage};
use crate::backdrop::BACKDROPS;
use crate::colors::{THEMES, theme};
use crate::config::{Settings, config_path};
use crate::i18n::{Lang, system_lang, t, tf};
use crate::links::{Link, open};
use crate::pty::{SHELLS, installed_shells};
use crate::renderer;
use eframe::egui;
use eframe::egui::{
    Sense, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId, pos2, vec2,
};

/// Una sección de la ventana de configuración.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Section {
    #[default]
    Apariencia,
    Colores,
    Fuente,
    Terminal,
    Agentes,
    Asistente,
    Consumo,
    Avanzado,
}

impl Section {
    /// Todas, en el orden en que se muestran.
    pub(crate) const ALL: [Self; 8] = [
        Self::Apariencia,
        Self::Colores,
        Self::Fuente,
        Self::Terminal,
        Self::Agentes,
        Self::Asistente,
        Self::Consumo,
        Self::Avanzado,
    ];

    /// El título que se ve en la barra izquierda y arriba a la derecha.
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Apariencia => t("Apariencia"),
            Self::Colores => t("Colores"),
            Self::Fuente => t("Fuente"),
            Self::Terminal => t("Terminal"),
            Self::Agentes => t("Agentes"),
            Self::Asistente => t("Asistente"),
            Self::Consumo => t("Consumo"),
            Self::Avanzado => t("Avanzado"),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Apariencia => Icon::Appearance,
            Self::Colores => Icon::Colors,
            Self::Fuente => Icon::Font,
            Self::Terminal => Icon::Terminal,
            Self::Agentes => Icon::Robot,
            // Destellos: lo que propone un modelo, distinto del ícono de Terminal.
            Self::Asistente => Icon::Sparkles,
            Self::Consumo => Icon::ChartBar,
            Self::Avanzado => Icon::Advanced,
        }
    }

    /// Para qué sirve la sección, en una línea: va debajo de su título.
    fn about(self) -> &'static str {
        match self {
            Self::Apariencia => {
                t("El tema, lo que se ve detrás de la terminal y el tamaño de todo.")
            }
            Self::Colores => t("Cambia colores sueltos del tema. Lo que no toques sigue al tema."),
            Self::Fuente => {
                t("La letra de la terminal: cuál, de qué tamaño y cuánto aire entre líneas.")
            }
            Self::Terminal => {
                t("Qué shell abren las pestañas nuevas y si Orion busca versiones nuevas.")
            }
            Self::Agentes => t(
                "Los agentes de código (Claude Code, Codex…) que Orion abre y entre los que \
                        reparte tareas.",
            ),
            Self::Asistente => {
                t("Un modelo que te explica por qué falló un comando y cómo arreglarlo.")
            }
            Self::Consumo => {
                t("Topes diarios de tokens y de costo, para que ningún agente gaste de más.")
            }
            Self::Avanzado => t("Ajustes que casi nunca hace falta tocar."),
        }
    }

    /// Palabras que también encuentran la sección en el buscador.
    pub(crate) fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::Apariencia => &[
                "idioma",
                "language",
                "appearance",
                "theme",
                "background",
                "acrylic",
                "window",
                "scale",
                "tema",
                "fondo",
                "mica",
                "acrilico",
                "ventana",
                "escala",
                "zoom",
                "4k",
                "dpi",
            ],
            Self::Colores => &[
                "colors", "palette", "color", "colores", "hex", "paleta", "ansi",
            ],
            Self::Fuente => &[
                "font",
                "typeface",
                "monospace",
                "size",
                "line height",
                "letra",
                "letras",
                "fuente",
                "fuentes",
                "tipografia",
                "monoespaciada",
                "tamaño",
                "interlineado",
                "ttf",
                "otf",
            ],
            Self::Terminal => &[
                "updates",
                "shell",
                "terminal",
                "actualizaciones",
                "powershell",
                "cmd",
                "zsh",
                "wsl",
            ],
            Self::Agentes => &[
                "agents",
                "executors",
                "orchestrator",
                "model",
                "agentes",
                "ejecutores",
                "orquestador",
                "ollama",
                "codex",
                "opencode",
                "deepseek",
                "modelo",
            ],
            Self::Asistente => &[
                "assistant",
                "ai",
                "suggestion",
                "key",
                "asistente",
                "ia",
                "llm",
                "sugerencia",
                "sugerir",
                "error",
                "api",
                "clave",
            ],
            Self::Consumo => &[
                "usage",
                "limits",
                "budget",
                "cost",
                "dollars",
                "tope",
                "límites",
                "presupuesto",
                "tokens",
                "costo",
                "usd",
                "dólares",
            ],
            Self::Avanzado => &[
                "advanced",
                "file",
                "engine",
                "graphics",
                "avanzado",
                "config",
                "config.toml",
                "archivo",
                "motor",
                "grafico",
                "gpu",
                "directx",
                "metal",
                "vulkan",
                "opengl",
            ],
        }
    }
}

/// Las secciones cuyo título o palabras clave contienen `query` (sin mayúsculas ni acentos
/// básicos). Una consulta vacía las devuelve todas.
pub(crate) fn sections_matching(query: &str) -> Vec<Section> {
    let query = normalize(query.trim());
    if query.is_empty() {
        return Section::ALL.to_vec();
    }
    Section::ALL
        .into_iter()
        .filter(|section| {
            normalize(section.title()).contains(&query)
                || section
                    .keywords()
                    .iter()
                    .any(|keyword| normalize(keyword).contains(&query))
        })
        .collect()
}

/// Minúsculas y sin los acentos que se escriben en español (á, é, ñ…).
fn normalize(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// La ventana del sistema donde vive la configuración.
/// Los modelos de Ollama descargados, para las secciones que los ofrecen. Se vuelven a pedir cada
/// tanto, en un hilo.
#[derive(Default)]
pub(super) struct OllamaModels {
    list: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    asked: Option<std::time::Instant>,
}

impl OllamaModels {
    pub(super) fn get(&mut self, ctx: &egui::Context) -> Vec<String> {
        const REFRESH: std::time::Duration = std::time::Duration::from_secs(30);
        if self.asked.is_none_or(|at| at.elapsed() >= REFRESH) {
            self.asked = Some(std::time::Instant::now());
            let (list, ctx) = (self.list.clone(), ctx.clone());
            std::thread::spawn(move || {
                let found = crate::local_models::ollama_models();
                *list.lock().unwrap_or_else(|e| e.into_inner()) = found;
                // La ventana de ajustes es inmediata: se redibuja junto con la principal.
                ctx.request_repaint_of(egui::ViewportId::ROOT);
                ctx.request_repaint_of(viewport_id());
            });
        }
        self.list.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

pub(super) fn viewport_id() -> ViewportId {
    ViewportId::from_hash_of("orion-settings")
}

impl Orion {
    /// Settings in its own OS window (Cmd/Ctrl+,), so it can leave the terminal.
    pub(crate) fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.menu.open {
            return;
        }
        // Child window title bar follows the theme (light title on a dark bar).
        crate::backdrop::apply_chrome(!theme().is_light());

        let mut new = self.settings.clone();
        let mut still_open = true;
        let mut builder = ViewportBuilder::default()
            .with_title(t("Configuración — Orion"))
            .with_inner_size([760.0, 520.0])
            .with_min_inner_size([560.0, 400.0])
            .with_resizable(true);
        // Own title strip: the system title was unreadable on a dark bar.
        if MAC {
            builder = builder
                .with_fullsize_content_view(true)
                .with_titlebar_shown(false)
                .with_title_shown(false);
        } else {
            builder = builder.with_decorations(false);
        }
        {
            let menu = &mut self.menu;
            ctx.show_viewport_immediate(viewport_id(), builder, |ui, class| {
                if ui.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape))
                {
                    still_open = false;
                }
                let dark = !theme().is_light();
                if menu.theme_sent != Some(dark) {
                    menu.theme_sent = Some(dark);
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::SetTheme(if dark {
                            egui::SystemTheme::Dark
                        } else {
                            egui::SystemTheme::Light
                        }));
                }

                let mut body = |ui: &mut egui::Ui| {
                    settings_title_bar(ui, &mut still_open);
                    ui.add_space(8.0);
                    settings_body(ui, &mut new, menu);
                };
                if class == ViewportClass::EmbeddedWindow {
                    egui::Window::new(t("Configuración"))
                        .id(egui::Id::unique("ventana-ajustes"))
                        .collapsible(false)
                        .default_size([760.0, 520.0])
                        .show(ui.ctx(), |ui| body(ui));
                } else {
                    egui::CentralPanel::default()
                        .frame(
                            egui::Frame::new()
                                // Opaco: esta ventana no lleva Mica ni acrílico detrás, así que
                                // el alfa de `surface()` dejaría ver lo que haya debajo sin desenfocar.
                                .fill(theme().sidebar())
                                .inner_margin(egui::Margin::symmetric(12, 8)),
                        )
                        .show(ui, body);
                }
            });
        }
        self.menu.open = still_open;
        if new.daily_limits != self.settings.daily_limits {
            match self.save_config(&new) {
                Ok(()) => {
                    self.menu.usage.saved(&new.daily_limits);
                    self.apply_settings(ctx, new);
                }
                Err(error) => self.menu.usage.save_failed(error),
            }
        } else if new != self.settings {
            self.change_settings(ctx, new);
        }
        // «Probar» se pide desde la ventana de ajustes, pero la pestaña se abre aquí.
        if let Some(test) = self.menu.agents.test.take() {
            self.test_agent(ctx, test);
        }
    }
}

/// La navegación se pliega antes de que las columnas del contenido se queden sin espacio.
fn settings_body(ui: &mut egui::Ui, new: &mut Settings, menu: &mut SettingsMenu) {
    let width = ui.available_width();
    if width < 230.0 {
        dropdown(
            ui,
            egui::ComboBox::from_id_salt("sección-mínima")
                .width((width - 14.0).max(60.0))
                .selected_text(menu.section.title()),
            |ui| {
                search_field(ui, &mut menu.filter);
                let matches = sections_matching(&menu.filter);
                if matches.is_empty() {
                    ui.weak(t("Sin resultados"));
                }
                for section in matches {
                    if ui
                        .selectable_value(&mut menu.section, section, section.title())
                        .clicked()
                    {
                        ui.close();
                    }
                }
            },
        );
        ui.add_space(6.0);
        section_content(ui, menu.section, new, menu);
        return;
    }
    if width < 490.0 {
        ui.horizontal(|ui| {
            let search_width = (width * 0.47).min(180.0);
            ui.allocate_ui(vec2(search_width, 28.0), |ui| {
                ui.set_width(search_width);
                search_field(ui, &mut menu.filter);
            });
            let matches = matching_sections(menu);
            if matches.is_empty() {
                ui.weak(t("Sin resultados"));
            } else {
                dropdown(
                    ui,
                    egui::ComboBox::from_id_salt("sección-compacta")
                        .width((ui.available_width() - 14.0).max(60.0))
                        .selected_text(menu.section.title()),
                    |ui| {
                        for section in matches {
                            ui.selectable_value(&mut menu.section, section, section.title());
                        }
                    },
                );
            }
        });
        ui.add_space(8.0);
        if !sections_matching(&menu.filter).is_empty() {
            section_content(ui, menu.section, new, menu);
        }
        return;
    }

    let height = ui.available_height();
    let nav_width = (width * 0.27).clamp(144.0, 200.0);
    ui.horizontal_top(|ui| {
        let matches = ui
            .allocate_ui_with_layout(
                vec2(nav_width, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    search_field(ui, &mut menu.filter);
                    ui.add_space(8.0);
                    let matches = matching_sections(menu);
                    egui::ScrollArea::vertical()
                        .id_salt("secciones de configuración")
                        .show(ui, |ui| {
                            if matches.is_empty() {
                                ui.weak(t("Sin resultados"));
                            }
                            let highlight = Highlight::new(ui, egui::Id::unique("ajustes"));
                            let mut chosen = None;
                            for &section in &matches {
                                let selected = section == menu.section;
                                let (rect, clicked) = section_nav(ui, section, selected);
                                if selected {
                                    chosen = Some((section as u64, rect));
                                }
                                if clicked {
                                    menu.section = section;
                                }
                            }
                            highlight.paint(chosen, |rect| {
                                egui::Shape::rect_filled(rect, RADIUS, theme().hover())
                            });
                        });
                    matches
                },
            )
            .inner;
        // Sin línea: el aire y el fondo de la fila elegida ya separan la navegación.
        ui.add_space(16.0);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                if !matches.is_empty() {
                    section_content(ui, menu.section, new, menu);
                }
            },
        );
    });
}

fn matching_sections(menu: &mut SettingsMenu) -> Vec<Section> {
    let matches = sections_matching(&menu.filter);
    if !matches.contains(&menu.section)
        && let Some(first) = matches.first()
    {
        menu.section = *first;
    }
    matches
}

/// El título de la sección y sus ajustes, dentro de un ScrollArea que ocupa el alto disponible.
fn section_content(
    ui: &mut egui::Ui,
    section: Section,
    new: &mut Settings,
    menu: &mut SettingsMenu,
) {
    motion::enter(ui, egui::Id::unique(("ajustes", section.title())));
    // Como el título de las demás ventanas: sin ícono (ya está en la navegación) y sin el
    // tamaño de `heading`, que gritaba al lado del resto.
    ui.label(
        egui::RichText::new(section.title())
            .font(medium(15.0))
            .color(theme().fg),
    );
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(section.about())
            .size(12.0)
            .color(theme().muted()),
    );
    ui.add_space(14.0);
    // En todas las secciones la barra de scroll tiene su propio carril: flotando encima, los
    // desplegables, campos e interruptores del borde derecho quedaban pegados a ella.
    super::chrome::inset_scrollbar(ui);
    egui::ScrollArea::vertical()
        .min_scrolled_height(0.0)
        .id_salt(("ajustes", section.title()))
        .auto_shrink([false, false])
        .show(ui, |ui| match section {
            Section::Apariencia => {
                menu::theme_preview(ui, new);
                ui.add_space(10.0);
                language_row(ui, new);
                let about = t("Los colores de la terminal y de todas las ventanas de Orion");
                setting_row(ui, t("Tema"), about, |ui| {
                    let combo = egui::ComboBox::from_id_salt("tema")
                        .width(160.0)
                        .selected_text(&new.theme);
                    // Por `switch_theme`: los colores cambiados se guardan en vez de arrastrarse.
                    let mut pick = None;
                    dropdown(ui, combo, |ui| {
                        let mut item = |ui: &mut egui::Ui, name: &str| {
                            if ui.selectable_label(new.theme == name, name).clicked() {
                                pick = Some(name.to_string());
                            }
                        };
                        for t in &THEMES {
                            item(ui, t.name);
                        }
                        if !new.custom_themes.is_empty() {
                            ui.separator();
                            for t in &new.custom_themes {
                                item(ui, &t.name);
                            }
                        }
                    });
                    if let Some(name) = pick {
                        menu::switch_theme(new, &name);
                    }
                });
                let about = t("Guarda los colores de ahora con un nombre, para volver a ellos");
                setting_row(ui, t("Guardar como tema"), about, |ui| {
                    // De derecha a izquierda: el botón queda al borde y el nombre antes.
                    let ready = !menu.theme_name.trim().is_empty();
                    let save = ui.add_enabled(ready, egui::Button::new(t("Guardar")));
                    ui.add(
                        egui::TextEdit::singleline(&mut menu.theme_name)
                            .hint_text(t("Nombre del tema"))
                            .desired_width(130.0),
                    );
                    if save.clicked() {
                        let name = menu.theme_name.clone();
                        match menu::save_as_theme(new, &name) {
                            Ok(()) => {
                                menu.theme_name.clear();
                                menu.theme_error = None;
                            }
                            Err(e) => menu.theme_error = Some(e),
                        }
                    }
                });
                if let Some(err) = &menu.theme_error {
                    ui.colored_label(ui.visuals().error_fg_color, err);
                }
                if new.custom_themes.iter().any(|t| t.name == new.theme) {
                    let about = t("Quita de la lista este tema que guardaste");
                    setting_row(ui, t("Borrar tema"), about, |ui| {
                        if ui.button(t("Borrar")).clicked() {
                            new.custom_themes.retain(|t| t.name != new.theme);
                            new.theme = THEMES[0].name.into();
                            new.colors.clear(); // eran cambios sobre el tema borrado
                        }
                    });
                }
                let about = t("Sólido, o translúcido para que se adivine lo que hay detrás");
                setting_row(ui, t("Fondo"), about, |ui| {
                    let combo = egui::ComboBox::from_id_salt("fondo")
                        .width(160.0)
                        .selected_text(backdrop_label(&new.backdrop));
                    let response = dropdown(ui, combo, |ui| {
                        for (name, _) in BACKDROPS {
                            ui.selectable_value(&mut new.backdrop, name.to_string(), t(name));
                        }
                    })
                    .response;
                    let _ = response.on_hover_text(t(
                        "Mica: un tinte suave, casi sólido. Acrílico: desenfoca lo \
                        de atrás. En Windows 11 y macOS.",
                    ));
                });
                let about = t("Agranda o achica todo Orion: textos, botones y terminal");
                setting_row(ui, t("Escala"), about, |ui| {
                    // Una lista y no un slider: al arrastrar, la ventana cambiaría de tamaño bajo el mouse.
                    let percent = |scale: f32| format!("{:.0} %", scale * 100.0);
                    let combo = egui::ComboBox::from_id_salt("escala")
                        .width(160.0)
                        .selected_text(percent(new.ui_scale));
                    dropdown(ui, combo, |ui| {
                        for scale in [0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
                            ui.selectable_value(&mut new.ui_scale, scale, percent(scale));
                        }
                    })
                    .response
                    .on_hover_text(tf(
                        "También con {mas} y {menos} ({cero} vuelve a 100 %)",
                        &[
                            ("mas", keys!("", "+=", "")),
                            ("menos", keys!("", "+-", "")),
                            ("cero", keys!("", "+0", "")),
                        ],
                    ));
                });
                let about = t("En la barra lateral, un punto de color en vez de «Trabajando», \
                        «Te espera»… Ocupa menos, si ya sabes qué dice cada color");
                setting_row(ui, t("Estado de los agentes solo con color"), about, |ui| {
                    toggle(ui, "", &mut new.status_dots).on_hover_text(t(
                        "Morado: trabajando · Amarillo: te espera · Verde: terminó · Rojo: falló",
                    ));
                });
            }
            Section::Colores => {
                menu::theme_preview(ui, new);
                ui.add_space(8.0);
                ui.weak(tf(
                    "Cambios sobre {tema}. Lo que no cambies sigue al tema; si eliges otro, se guardan como tema propio.",
                    &[("tema", &new.theme)],
                ));
                ui.add_space(8.0);
                let basic = ["fg", "bg", "selection", "accent"];
                color_table(
                    ui,
                    "colores-basicos",
                    new.colors
                        .fields_mut()
                        .into_iter()
                        .filter(|(key, _)| basic.contains(key)),
                );
                ui.add_space(4.0);
                if more_colors_header(ui, menu.more_colors) {
                    menu.more_colors = !menu.more_colors;
                }
                let id = ui.scope_id().with("más-colores");
                let shown = motion::openness(ui.ctx(), id, menu.more_colors);
                motion::reveal(ui, id, shown, |ui| {
                    ui.add_space(4.0);
                    color_table(
                        ui,
                        "colores-mas",
                        new.colors
                            .fields_mut()
                            .into_iter()
                            .filter(|(key, _)| !basic.contains(key)),
                    );
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(0.0);
                    if ui
                        .add(egui::Button::new(t("Restablecer")).frame(false))
                        .on_hover_text(t("Volver todos los colores al tema"))
                        .clicked()
                    {
                        new.colors.clear();
                    }
                });
            }
            Section::Fuente => {
                font_preview(ui, new);
                let current = menu.fonts.iter().find(|f| f.family == new.font.family);
                if current.is_some_and(|f| !f.monospace) {
                    // En una terminal todas las letras deben medir lo mismo, o la grilla se descuadra.
                    ui.add_space(8.0);
                    warning(
                        ui,
                        t("Esta fuente no es monoespaciada: en la terminal las \
                        letras pueden encimarse."),
                    );
                }

                group_heading(ui, t("Tamaño y espaciado"));
                ui.spacing_mut().slider_width = 160.0;
                let about = t("Qué tan grande se ve la letra de la terminal");
                setting_row(ui, t("Tamaño"), about, |ui| {
                    let size = egui::Slider::new(&mut new.font.size, 8.0..=48.0);
                    ui.add(size.step_by(1.0).fixed_decimals(0).suffix(" pt"));
                });
                setting_row(
                    ui,
                    t("Interlineado"),
                    t("Cuánto aire queda entre una línea y la siguiente"),
                    |ui| {
                        let line_height = egui::Slider::new(&mut new.font.line_height, 1.0..=2.0);
                        ui.add(line_height.step_by(0.05).fixed_decimals(2).suffix(" ×"));
                    },
                );

                group_heading(ui, t("Familia"));
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 28.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let label = t("Incluir proporcionales");
                        toggle(ui, label, &mut menu.show_all).on_hover_text(t(
                            "Muestra también las fuentes de ancho variable, que no \
                        suelen cuadrar en una terminal",
                        ));
                        ui.add_space(8.0);
                        search_field_hint(ui, &mut menu.search, t("Buscar fuente…"));
                    },
                );
                ui.add_space(6.0);
                let shown = font_list(ui, new, menu);
                ui.add_space(6.0);
                let count = match shown {
                    1 => t("1 fuente").to_string(),
                    n => tf("{n} fuentes", &[("n", &n.to_string())]),
                };
                let hint = tf(
                    "{cuantas} · Para agregar otra, arrastra un archivo .ttf u .otf a la \
                     ventana.",
                    &[("cuantas", &count)],
                );
                ui.label(egui::RichText::new(hint).size(11.5).color(theme().muted()));
            }
            Section::Terminal => {
                let about = t("El programa que recibe tus comandos en cada pestaña nueva");
                setting_row(ui, t("Shell por defecto"), about, |ui| {
                    let combo = egui::ComboBox::from_id_salt("shell").selected_text(&new.shell);
                    let response = dropdown(ui, combo, |ui| {
                        for &i in installed_shells() {
                            let name = SHELLS[i].name;
                            ui.selectable_value(&mut new.shell, name.to_string(), name);
                        }
                    })
                    .response;
                    let atajo = keys!("", "+Shift+T", "");
                    let text = tf("Abre una pestaña nueva con {atajo}", &[("atajo", atajo)]);
                    let _ = response.on_hover_text(text);
                });
                let about = t("Al abrir Orion, revisa en GitHub si hay una \
                        versión nueva y te avisa");
                setting_row(ui, t("Buscar actualizaciones"), about, |ui| {
                    toggle(ui, "", &mut new.check_updates);
                });
            }
            Section::Agentes => settings_agents::section(ui, new, &mut menu.agents),
            Section::Asistente => settings_assistant::section(ui, new, &mut menu.assistant),
            Section::Consumo => settings_usage::section(ui, &mut new.daily_limits, &mut menu.usage),
            Section::Avanzado => {
                // Lo que hace primero, y después qué se usa ahora: así se entiende sin saber qué es
                // Metal o DirectX.
                let motor = renderer::describe().replace("Automático", t("Automático"));
                let active = tf(
                    "Cómo dibuja Orion en la pantalla. Déjalo en Automático salvo que algo se vea \
                        mal. Ahora: {motor}. Se aplica al reiniciar.",
                    &[("motor", &motor)],
                );
                setting_row(ui, t("Motor gráfico"), &active, |ui| {
                    let combo = egui::ComboBox::from_id_salt("renderer")
                        .selected_text(renderer_label(&new.renderer));
                    dropdown(ui, combo, |ui| {
                        for (name, gpu) in renderer::GPUS {
                            if gpu.available() {
                                ui.selectable_value(&mut new.renderer, name.to_string(), t(name));
                            }
                        }
                    })
                    .response
                    .on_hover_text(t(
                        "Automático usa el nativo del sistema (DirectX 12 en \
                        Windows, Metal en macOS) y, si no arranca, prueba los \
                        demás. Cambia a OpenGL si algo se ve mal.",
                    ));
                });
                // La grilla: se aplica al instante, así que sirve para comparar las dos formas en
                // la app real (con el diagnóstico de egui o el monitor de actividad al lado).
                let now = if renderer::grid_wants_gpu() && super::render::gpu::healthy() {
                    t("en la GPU")
                } else {
                    t("con egui, en la CPU")
                };
                let about = tf(
                    "Con qué se dibuja el texto de la terminal. En la GPU, repintar casi no usa \
                        la CPU. Ahora: {forma}. Se aplica al instante.",
                    &[("forma", now)],
                );
                setting_row(ui, t("Grilla de la terminal"), &about, |ui| {
                    let combo = egui::ComboBox::from_id_salt("grid")
                        .selected_text(grid_label(&new.grid));
                    dropdown(ui, combo, |ui| {
                        for (name, _) in renderer::GRIDS {
                            ui.selectable_value(&mut new.grid, name.to_string(), t(name));
                        }
                    })
                    .response
                    .on_hover_text(t(
                        "Automático usa la GPU si el motor es wgpu y hay una tarjeta de \
                        verdad. egui dibuja como siempre, con la CPU.",
                    ));
                });
                if let Some(path) = config_path() {
                    let about = t("Todos estos ajustes en texto (config.toml), \
                        para editarlos a mano");
                    setting_row(ui, t("Archivo de configuración"), about, |ui| {
                        if ui.button(t("Abrir")).clicked() {
                            open(Link::File {
                                path: path.clone(),
                                line: None,
                                col: None,
                            });
                        }
                    });
                } else {
                    ui.weak(t("No encuentro la carpeta de configuración."));
                }
            }
        });
}

/// El selector de idioma. «Sistema» no guarda ninguno y sigue al del sistema operativo.
fn language_row(ui: &mut egui::Ui, new: &mut Settings) {
    let system = tf("Sistema ({idioma})", &[("idioma", system_lang().name())]);
    let selected = (new.language.as_deref())
        .and_then(Lang::from_code)
        .map_or_else(|| system.clone(), |lang| lang.name().to_string());
    setting_row(ui, t("Idioma"), t("El de los textos de Orion"), |ui| {
        let combo = egui::ComboBox::from_id_salt("idioma")
            .width(160.0)
            .selected_text(selected);
        dropdown(ui, combo, |ui| {
            ui.selectable_value(&mut new.language, None, system);
            for lang in Lang::ALL {
                let code = Some(lang.code().to_string());
                ui.selectable_value(&mut new.language, code, lang.name());
            }
        });
    });
}

/// El nombre traducido de un fondo; en config.toml sigue en español.
fn backdrop_label(name: &str) -> &str {
    (BACKDROPS.iter().find(|b| b.0 == name)).map_or(name, |b| t(b.0))
}

/// Lo mismo para el motor gráfico.
fn grid_label(name: &str) -> &str {
    (renderer::GRIDS.iter().find(|g| g.0 == name)).map_or(name, |g| t(g.0))
}

fn renderer_label(name: &str) -> &str {
    (renderer::GPUS.iter().find(|g| g.0 == name)).map_or(name, |g| t(g.0))
}

/// Title strip of the settings window: readable label, drag to move, close on Windows.
fn settings_title_bar(ui: &mut egui::Ui, open: &mut bool) {
    const HEIGHT: f32 = 28.0;
    let width = ui.available_width();
    let (rect, drag) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click_and_drag());
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let left = if MAC { 72.0 } else { 4.0 };
    ui.painter().text(
        pos2(rect.min.x + left, rect.center().y),
        egui::Align2::LEFT_CENTER,
        t("Configuración"),
        medium(14.0),
        theme().fg,
    );
    if !MAC {
        let close = egui::Rect::from_center_size(
            pos2(rect.max.x - 16.0, rect.center().y),
            vec2(24.0, 24.0),
        );
        if icon_button(ui, close, ui.scope_id().with("cerrar-ajustes"), Icon::Close)
            .on_hover_text(t("Cerrar"))
            .clicked()
        {
            *open = false;
        }
    }
}

/// "Más colores" with a Tabler chevron (right when closed, down when open).
fn more_colors_header(ui: &mut egui::Ui, open: bool) -> bool {
    disclosure(ui, t("Más colores"), open)
}

/// A clickable header that opens and closes what is under it. True when clicked.
pub(super) fn disclosure(ui: &mut egui::Ui, text: &str, open: bool) -> bool {
    let height = 28.0;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    let lit = motion::hover(ui.ctx(), response.id, response.hovered());
    row_background(ui, rect, false, lit);
    let color = super::overlay::mix(theme().secondary(), theme().fg, lit);
    let turn = motion::openness(ui.ctx(), response.id, open);
    let arrow = egui::pos2(rect.min.x + 10.0, rect.center().y);
    motion::chevron(ui, arrow, color, 16.0, turn);
    ui.painter().text(
        egui::pos2(rect.min.x + 28.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional(13.0),
        color,
    );
    response.clicked()
}

/// Search field with a Tabler icon on the left.
fn search_field(ui: &mut egui::Ui, filter: &mut String) {
    search_field_hint(ui, filter, t("Buscar…"));
}

/// `search_field` with its own placeholder text.
fn search_field_hint(ui: &mut egui::Ui, filter: &mut String, hint: &str) {
    let height = 28.0;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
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
        egui::pos2(rect.min.x + 14.0, rect.center().y),
        theme().muted(),
    );
    let edit = egui::Rect::from_min_max(
        egui::pos2(rect.min.x + 28.0, rect.min.y),
        rect.max - egui::vec2(6.0, 0.0),
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(edit));
    child.add(
        egui::TextEdit::singleline(filter)
            .hint_text(hint)
            .frame(egui::Frame::NONE)
            .desired_width(f32::INFINITY),
    );
}

/// One section in the settings rail: icon + title, highlighted when selected.
/// El fondo de la elegida lo pinta la lista (`Highlight`): por eso devuelve también su lugar.
fn section_nav(ui: &mut egui::Ui, section: Section, selected: bool) -> (egui::Rect, bool) {
    let height = 32.0;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, section.title())
    });
    let lit = motion::hover(ui.ctx(), response.id, response.hovered());
    if response.has_focus() && !selected {
        row_background(ui, rect, false, 1.0);
    } else if !selected {
        row_background(ui, rect, false, 0.5 * lit);
    }
    let color = if selected {
        theme().fg
    } else {
        theme().secondary()
    };
    draw_icon(
        ui,
        section.icon(),
        egui::pos2(rect.min.x + 14.0, rect.center().y),
        color,
    );
    let text = egui::Rect::from_min_max(egui::pos2(rect.min.x + 32.0, rect.min.y), rect.max);
    ui.painter().text(
        text.left_center(),
        egui::Align2::LEFT_CENTER,
        section.title(),
        if selected {
            medium(13.0)
        } else {
            egui::FontId::proportional(13.0)
        },
        color,
    );
    (rect, response.clicked())
}

/// A few terminal-like lines in the chosen font, size and line height, with the theme's colors,
/// and below them what is in use.
fn font_preview(ui: &mut egui::Ui, settings: &Settings) {
    use egui::text::{LayoutJob, TextFormat};
    let t = theme();
    let frame = egui::Frame::new()
        .fill(t.bg)
        .stroke(egui::Stroke::new(1.0, t.line()))
        .corner_radius(RADIUS + 1.0)
        .inner_margin(egui::Margin::symmetric(14, 12));
    frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let font = egui::FontId::new(settings.font.size, egui::FontFamily::Monospace);
        let line_height = Some(settings.font.size * settings.font.line_height);
        let mut job = LayoutJob::default();
        let mut add = |text: &str, color: egui::Color32| {
            let mut format = TextFormat::simple(font.clone(), color);
            format.line_height = line_height;
            job.append(text, 0.0, format);
        };
        add("~/orion ", t.ansi[4]);
        add("❯ ", t.ansi[2]);
        add("cargo build --release\n", t.fg);
        add("fn ", t.ansi[5]);
        add("main() { println!(", t.fg);
        add("\"¡Hola, Orion!\"", t.ansi[2]);
        add("); }\n", t.fg);
        add("0O 1lI {} [] => != -> ", t.fg);
        add("// Aa Bb Cc", t.muted());
        job.wrap.max_width = ui.available_width();
        ui.label(job);

        ui.add_space(8.0);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(line, 0.0, t.line());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(tf(
                "{familia} · {tamano} pt · interlineado {alto}",
                &[
                    ("familia", &settings.font.family),
                    ("tamano", &format!("{:.0}", settings.font.size)),
                    ("alto", &format!("{:.2}", settings.font.line_height)),
                ],
            ))
            .size(11.5)
            .color(t.muted()),
        );
    });
}

/// The name of a group of settings, quieter than the section title.
pub(super) fn group_heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(16.0);
    ui.label(
        egui::RichText::new(text)
            .font(medium(12.5))
            .color(theme().secondary()),
    );
    ui.add_space(6.0);
}

/// A notice with a warning icon on a tinted band.
fn warning(ui: &mut egui::Ui, text: &str) {
    let t = theme();
    let color = t.ansi[3];
    egui::Frame::new()
        .fill(color.gamma_multiply(0.12))
        .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.45)))
        .corner_radius(RADIUS)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                draw_icon(ui, Icon::AlertTriangle, icon.center(), color);
                ui.add_space(2.0);
                ui.add(egui::Label::new(egui::RichText::new(text).color(t.fg)).wrap());
            });
        });
}

/// The fonts that match the search, in a framed list with its own scroll. A click chooses one.
/// Returns how many it shows.
fn font_list(ui: &mut egui::Ui, new: &mut Settings, menu: &SettingsMenu) -> usize {
    let th = theme();
    let search = menu.search.trim().to_lowercase();
    let fonts: Vec<_> = menu
        .fonts
        .iter()
        .filter(|f| f.monospace || menu.show_all)
        .filter(|f| f.label.to_lowercase().contains(&search))
        .collect();
    egui::Frame::new()
        .fill(th.bg)
        .stroke(egui::Stroke::new(1.0, th.line()))
        .corner_radius(RADIUS + 1.0)
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if fonts.is_empty() {
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    let text = if search.is_empty() {
                        t("No encontré fuentes instaladas.").to_string()
                    } else {
                        {
                            let search = [("busqueda", menu.search.trim())];
                            tf("Ninguna fuente coincide con «{busqueda}».", &search)
                        }
                    };
                    ui.label(egui::RichText::new(text).color(th.muted()));
                });
                ui.add_space(14.0);
                return;
            }
            // Hasta ocho fuentes a la vista, y si hay menos, justo las que hay. Dentro del scroll
            // de la sección egui le da a este solo lo que queda visible debajo (y como mínimo
            // 64 pt, dos filas): sin `min_scrolled_height` la lista se veía de dos en dos.
            let rows = fonts.len().min(8) as f32;
            let height = rows * (28.0 + ui.spacing().item_spacing.y);
            egui::ScrollArea::vertical()
                .id_salt("lista de fuentes")
                .min_scrolled_height(height)
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for font in &fonts {
                        let selected = new.font.family == font.family;
                        let (rect, response) = selectable_row(ui, 28.0, selected);
                        let y = rect.center().y;
                        let color = if selected || response.hovered() {
                            th.fg
                        } else {
                            th.secondary()
                        };
                        let mut right = rect.max.x - 12.0;
                        if selected {
                            draw_icon_size(ui, Icon::Check, pos2(right - 2.0, y), th.fg, 14.0);
                            right -= 22.0;
                        }
                        if !font.monospace {
                            let tag = ui.painter().text(
                                pos2(right, y),
                                egui::Align2::RIGHT_CENTER,
                                t("Proporcional"),
                                egui::FontId::proportional(11.0),
                                th.muted(),
                            );
                            right = tag.min.x - 10.0;
                        }
                        let name = egui::Rect::from_min_max(
                            pos2(rect.min.x + 10.0, rect.min.y),
                            pos2(right, rect.max.y),
                        );
                        ui.painter().with_clip_rect(name).text(
                            name.left_center(),
                            egui::Align2::LEFT_CENTER,
                            &font.label,
                            if selected {
                                medium(13.0)
                            } else {
                                egui::FontId::proportional(13.0)
                            },
                            color,
                        );
                        if response.clicked() {
                            new.font.family = font.family.clone();
                        }
                    }
                });
        });
    fonts.len()
}

/// A settings row: fixed-width label column on the left, control on the right.
pub(super) fn setting_row(
    ui: &mut egui::Ui,
    name: &str,
    description: &str,
    control: impl FnOnce(&mut egui::Ui),
) {
    let full = ui.available_width();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        // El texto se lleva lo que sobra del control y, si no entra, pasa a otra línea: una
        // descripción cortada no explica nada.
        ui.allocate_ui_with_layout(
            egui::vec2((full * 0.58).clamp(180.0, 380.0), 36.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(
                    egui::RichText::new(name)
                        .font(medium(13.0))
                        .color(theme().fg),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(description)
                            .size(12.0)
                            .color(theme().muted()),
                    )
                    .wrap(),
                );
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.set_min_width(160.0);
            control(ui);
        });
    });
    ui.add_space(8.0);
    // Una línea apenas visible entre ajustes: separa sin dibujar una tabla.
    let (line, _) = ui.allocate_exact_size(vec2(full, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(line, 0.0, theme().frame_line().gamma_multiply(0.6));
}

/// Las teclas de un atajo, una por tecla: «Ctrl+Shift+I» son tres, y «⌘I» son dos (en Mac los
/// modificadores van pegados, como en los menús del sistema). «Esc» o «→» son una sola.
fn key_caps(keys: &str) -> Vec<String> {
    let mut caps = Vec::new();
    for part in keys.split('+').filter(|p| !p.is_empty()) {
        let mut rest = part;
        while let Some(glyph) = rest.chars().next().filter(|c| "⌘⇧⌥⌃".contains(*c)) {
            caps.push(glyph.to_string());
            rest = &rest[glyph.len_utf8()..];
        }
        if !rest.is_empty() {
            caps.push(rest.to_string());
        }
    }
    caps
}

const CAP_H: f32 = 20.0;
const CAP_GAP: f32 = 3.0;

/// El ancho que ocupan las teclas de `keys` dibujadas con `draw_keys`.
fn keys_width(ui: &egui::Ui, keys: &str) -> f32 {
    let caps = key_caps(keys);
    let widths: f32 = caps.iter().map(|c| cap_width(ui, c)).sum();
    widths + CAP_GAP * caps.len().saturating_sub(1) as f32
}

fn cap_width(ui: &egui::Ui, cap: &str) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(cap.to_string(), medium(11.5), theme().fg);
    (galley.size().x + 12.0).max(CAP_H)
}

/// Dibuja las teclas de un atajo desde `left`, centradas en `y`: cajitas tenues con la letra,
/// para que se lean como teclas y no como texto.
fn draw_keys(ui: &egui::Ui, left: f32, y: f32, keys: &str) {
    let t = theme();
    let tone = |k: f32| super::overlay::mix(t.sidebar(), t.fg, k);
    let mut x = left;
    for cap in key_caps(keys) {
        let width = cap_width(ui, &cap);
        let rect = egui::Rect::from_min_size(pos2(x, y - CAP_H / 2.0), vec2(width, CAP_H));
        ui.painter().rect(
            rect,
            5.0,
            tone(0.07),
            egui::Stroke::new(1.0, tone(0.18)),
            egui::StrokeKind::Inside,
        );
        // Una sombra de un píxel abajo: el borde de la tecla.
        ui.painter().hline(
            rect.x_range().shrink(3.0),
            rect.max.y,
            egui::Stroke::new(1.0, tone(0.12)),
        );
        let galley = ui.painter().layout_no_wrap(cap, medium(11.5), t.fg);
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, t.fg);
        x += width + CAP_GAP;
    }
}

/// «Cómo se usa»: una tecla (o atajo) por línea y lo que hace al lado, con las teclas en una
/// columna para que los textos empiecen todos en el mismo lugar.
pub(super) fn how_to(ui: &mut egui::Ui, steps: &[(&str, &str)]) {
    let column = steps
        .iter()
        .map(|(keys, _)| keys_width(ui, keys))
        .fold(0.0, f32::max)
        + 14.0;
    for (keys, text) in steps {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
        draw_keys(ui, row.min.x, row.center().y, keys);
        let rest = egui::Rect::from_min_max(pos2(row.min.x + column, row.min.y), row.max);
        super::chrome::label(
            ui.painter(),
            rest,
            *text,
            egui::FontId::proportional(13.0),
            theme().secondary(),
        );
    }
}

/// Un desplegable con el aspecto de Orion: un relleno tenue con borde fino que se aclara bajo
/// el mouse, y un chevron en vez del triángulo de egui. Devuelve lo mismo que `show_ui`.
pub(super) fn dropdown<R>(
    ui: &mut egui::Ui,
    combo: egui::ComboBox,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    ui.scope(|ui| {
        let t = theme();
        let tone = |k: f32| super::overlay::mix(t.sidebar(), t.fg, k);
        let w = &mut ui.visuals_mut().widgets;
        for (state, fill, line) in [
            (&mut w.inactive, 0.05, 0.12),
            (&mut w.hovered, 0.09, 0.22),
            (&mut w.active, 0.11, 0.26),
            (&mut w.open, 0.09, 0.22),
        ] {
            state.weak_bg_fill = tone(fill);
            state.bg_fill = tone(fill);
            state.bg_stroke = egui::Stroke::new(1.0, tone(line));
            state.fg_stroke.color = t.fg;
            state.corner_radius = 7.into();
            state.expansion = 0.0;
        }
        ui.spacing_mut().button_padding = vec2(10.0, 5.0);
        combo
            .icon(|ui, rect, _, open| {
                // La flecha se da vuelta mientras la lista está abierta.
                let turn = motion::openness(ui.ctx(), ui.scope_id().with("flecha"), open);
                let color = super::overlay::mix(theme().muted(), theme().fg, turn);
                let angle = std::f32::consts::PI * turn;
                paint_icon_turned(
                    ui.painter(),
                    Icon::Chevron,
                    rect.center(),
                    color,
                    14.0,
                    angle,
                );
            })
            .show_ui(ui, contents)
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn un_atajo_se_dibuja_tecla_por_tecla() {
        assert_eq!(key_caps("⌘I"), ["⌘", "I"]);
        assert_eq!(key_caps("⇧⌘P"), ["⇧", "⌘", "P"]);
        assert_eq!(key_caps("Ctrl+Shift+I"), ["Ctrl", "Shift", "I"]);
        assert_eq!(key_caps("Esc"), ["Esc"]);
        assert_eq!(key_caps("→"), ["→"]);
    }

    #[test]
    fn consumo_y_agentes_caben_al_plegar_la_navegacion() {
        // Consumo se adapta a cualquier ancho; las filas de Agentes, desde el de la ventana mínima
        // (560 pt, que deja 485 pt o más de contenido al plegar la navegación).
        let consumo = [164.0, 235.0, 485.0, 540.0, 760.0].map(|w| (Section::Consumo, w));
        let agentes = [485.0, 540.0, 760.0].map(|w| (Section::Agentes, w));
        for (section, width) in consumo.into_iter().chain(agentes) {
            let mut settings = Settings::default();
            let mut menu = SettingsMenu {
                section,
                ..Default::default()
            };
            let mut used = 0.0;
            let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
                let rect = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 520.0));
                let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                settings_body(&mut panel, &mut settings, &mut menu);
                used = panel.min_rect().width();
            });
            output.textures_delta.clear();
            assert!(
                used <= width + 1.0,
                "{} usó {used} de {width} pt",
                section.title()
            );
        }
    }

    #[test]
    fn fuente_cabe_en_cada_ancho() {
        let font = |label: &str, monospace| crate::fonts::FontChoice {
            label: label.into(),
            family: label.into(),
            monospace,
        };
        for (search, show_all, family) in [
            ("", false, "Cascadia Mono"),
            ("", true, "Segoe UI"),
            ("zzz", false, "Cascadia Mono"),
        ] {
            // Desde el ancho de la ventana mínima, como Agentes.
            for width in [485.0, 540.0, 760.0] {
                let mut settings = Settings::default();
                settings.font.family = family.into();
                let mut menu = SettingsMenu {
                    section: Section::Fuente,
                    search: search.into(),
                    show_all,
                    fonts: vec![
                        font("Cascadia Mono", true),
                        font("Fira Code con un nombre bastante largo para la fila", true),
                        font("Segoe UI", false),
                    ],
                    ..Default::default()
                };
                let mut used = 0.0;
                let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
                    let rect = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 520.0));
                    let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    settings_body(&mut panel, &mut settings, &mut menu);
                    used = panel.min_rect().width();
                });
                output.textures_delta.clear();
                assert!(
                    used <= width + 1.0,
                    "Fuente usó {used} de {width} pt (búsqueda «{search}», todas: {show_all})"
                );
            }
        }
    }

    #[test]
    fn empty_query_returns_every_section() {
        assert_eq!(sections_matching(""), Section::ALL.to_vec());
        assert_eq!(sections_matching("   "), Section::ALL.to_vec());
    }

    #[test]
    fn finds_sections_by_title() {
        assert_eq!(sections_matching("apariencia"), vec![Section::Apariencia]);
        assert_eq!(sections_matching("colores"), vec![Section::Colores]);
        assert_eq!(sections_matching("terminal"), vec![Section::Terminal]);
        assert_eq!(sections_matching("avanzado"), vec![Section::Avanzado]);
    }

    #[test]
    fn finds_sections_by_keyword() {
        assert_eq!(sections_matching("letra"), vec![Section::Fuente]);
        assert_eq!(sections_matching("hex"), vec![Section::Colores]);
        assert_eq!(sections_matching("fondo"), vec![Section::Apariencia]);
        assert_eq!(sections_matching("shell"), vec![Section::Terminal]);
        for query in [
            "agentes",
            "ejecutores",
            "orquestador",
            "ollama",
            "codex",
            "opencode",
            "deepseek",
            "modelo",
        ] {
            assert_eq!(sections_matching(query), vec![Section::Agentes], "{query}");
        }
    }

    #[test]
    fn search_ignores_case_and_basic_accents() {
        assert_eq!(sections_matching("COLORES"), vec![Section::Colores]);
        assert_eq!(sections_matching("COLÓRES"), vec![Section::Colores]);
        assert_eq!(sections_matching("tamano"), vec![Section::Fuente]);
        assert_eq!(sections_matching("TAMAÑO"), vec![Section::Fuente]);
    }

    #[test]
    fn no_matches_gives_an_empty_list() {
        assert!(sections_matching("zzz").is_empty());
    }

    #[test]
    fn sections_have_unique_titles() {
        let titles: HashSet<&str> = Section::ALL.iter().map(|s| s.title()).collect();
        assert_eq!(titles.len(), Section::ALL.len());
    }
}
