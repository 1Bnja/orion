//! Ventana de configuración: una barra de secciones a la izquierda y los ajustes de la elegida a la derecha.

use super::MAC;
use super::Orion;
use super::chrome::{
    Icon, RADIUS, draw_icon, draw_icon_size, icon_button, medium, selectable_row, toggle,
};
use super::menu::{self, SettingsMenu, color_table};
use super::{settings_agents, settings_assistant, settings_usage};
use crate::backdrop::BACKDROPS;
use crate::colors::{THEMES, theme};
use crate::config::{Settings, config_path};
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
            Self::Apariencia => "Apariencia",
            Self::Colores => "Colores",
            Self::Fuente => "Fuente",
            Self::Terminal => "Terminal",
            Self::Agentes => "Agentes",
            Self::Asistente => "Asistente",
            Self::Consumo => "Consumo",
            Self::Avanzado => "Avanzado",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Apariencia => Icon::Appearance,
            Self::Colores => Icon::Colors,
            Self::Fuente => Icon::Font,
            Self::Terminal => Icon::Terminal,
            // Columnas: varios agentes trabajando en paralelo.
            Self::Agentes => Icon::Split,
            // El prompt: el asistente sugiere ahí.
            Self::Asistente => Icon::Palette,
            Self::Consumo => Icon::ChartBar,
            Self::Avanzado => Icon::Advanced,
        }
    }

    /// Palabras que también encuentran la sección en el buscador.
    pub(crate) fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::Apariencia => &[
                "tema", "fondo", "mica", "acrilico", "ventana", "escala", "zoom", "4k", "dpi",
            ],
            Self::Colores => &["color", "colores", "hex", "paleta", "ansi"],
            Self::Fuente => &[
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
                "shell",
                "terminal",
                "actualizaciones",
                "powershell",
                "cmd",
                "zsh",
                "wsl",
            ],
            Self::Agentes => &[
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
                "tope",
                "límites",
                "presupuesto",
                "tokens",
                "costo",
                "usd",
                "dólares",
            ],
            Self::Avanzado => &[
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
            .with_title("Configuración — Orion")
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
                    egui::Window::new("Configuración")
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
        egui::ComboBox::from_id_salt("sección-mínima")
            .width((width - 14.0).max(60.0))
            .selected_text(menu.section.title())
            .show_ui(ui, |ui| {
                search_field(ui, &mut menu.filter);
                let matches = sections_matching(&menu.filter);
                if matches.is_empty() {
                    ui.weak("Sin resultados");
                }
                for section in matches {
                    if ui
                        .selectable_value(&mut menu.section, section, section.title())
                        .clicked()
                    {
                        ui.close();
                    }
                }
            });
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
                ui.weak("Sin resultados");
            } else {
                egui::ComboBox::from_id_salt("sección-compacta")
                    .width((ui.available_width() - 14.0).max(60.0))
                    .selected_text(menu.section.title())
                    .show_ui(ui, |ui| {
                        for section in matches {
                            ui.selectable_value(&mut menu.section, section, section.title());
                        }
                    });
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
                                ui.weak("Sin resultados");
                            }
                            for &section in &matches {
                                if section_nav(ui, section, section == menu.section) {
                                    menu.section = section;
                                }
                            }
                        });
                    matches
                },
            )
            .inner;
        ui.separator();
        ui.add_space(6.0);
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
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 22.0), egui::Sense::hover());
        draw_icon(ui, section.icon(), rect.center(), theme().fg);
        ui.heading(section.title());
    });
    ui.add_space(6.0);
    if section == Section::Consumo {
        super::chrome::inset_scrollbar(ui);
    }
    egui::ScrollArea::vertical()
        .min_scrolled_height(0.0)
        .id_salt(("ajustes", section.title()))
        .auto_shrink([false, false])
        .show(ui, |ui| match section {
            Section::Apariencia => {
                menu::theme_preview(ui, new);
                ui.add_space(10.0);
                setting_row(ui, "Tema", "Los colores de la terminal y de las ventanas", |ui| {
                    egui::ComboBox::from_id_salt("tema")
                        .width(160.0)
                        .selected_text(&new.theme)
                        .show_ui(ui, |ui| {
                            for t in &THEMES {
                                ui.selectable_value(&mut new.theme, t.name.to_string(), t.name);
                            }
                            if !new.custom_themes.is_empty() {
                                ui.separator();
                                for t in &new.custom_themes {
                                    ui.selectable_value(
                                        &mut new.theme,
                                        t.name.clone(),
                                        t.name.as_str(),
                                    );
                                }
                            }
                        });
                });
                setting_row(ui, "Guardar", "Guarda los colores actuales con un nombre", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut menu.theme_name)
                            .hint_text("Nombre…")
                            .desired_width(110.0),
                    );
                    ui.add_space(4.0);
                    let save = ui
                        .add_sized(egui::vec2(28.0, 24.0), egui::Button::new(""))
                        .on_hover_text("Guardar como tema");
                    let center = save.rect.center();
                    draw_icon(ui, Icon::Save, center, theme().secondary());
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
                    setting_row(ui, "Borrar tema", "Quita el tema propio seleccionado", |ui| {
                        if ui.button("Borrar").clicked() {
                            new.custom_themes.retain(|t| t.name != new.theme);
                            new.theme = THEMES[0].name.into();
                        }
                    });
                }
                setting_row(ui, "Fondo", "El material detrás de la terminal", |ui| {
                    let response = egui::ComboBox::from_id_salt("fondo")
                        .width(160.0)
                        .selected_text(&new.backdrop)
                        .show_ui(ui, |ui| {
                            for (name, _) in BACKDROPS {
                                ui.selectable_value(&mut new.backdrop, name.to_string(), name);
                            }
                        })
                        .response;
                    let _ = response.on_hover_text(
                        "Mica: tinte suave y casi sólido. Acrílico: desenfoca lo de atrás. En Windows 11 y macOS.",
                    );
                });
                setting_row(ui, "Escala", "Tamaño de toda la interfaz, sobre el del sistema", |ui| {
                    // Una lista y no un slider: al arrastrar, la ventana cambiaría de tamaño bajo el mouse.
                    let percent = |scale: f32| format!("{:.0} %", scale * 100.0);
                    egui::ComboBox::from_id_salt("escala")
                        .width(160.0)
                        .selected_text(percent(new.ui_scale))
                        .show_ui(ui, |ui| {
                            for scale in [0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
                                ui.selectable_value(&mut new.ui_scale, scale, percent(scale));
                            }
                        })
                        .response
                        .on_hover_text(if MAC {
                            "También con Cmd+= y Cmd+- (Cmd+0 vuelve a 100 %)"
                        } else {
                            "También con Ctrl+= y Ctrl+- (Ctrl+0 vuelve a 100 %)"
                        });
                });
            }
            Section::Colores => {
                menu::theme_preview(ui, new);
                ui.add_space(8.0);
                ui.weak("Lo que no cambies sigue al tema.");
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
                if menu.more_colors {
                    ui.add_space(4.0);
                    color_table(
                        ui,
                        "colores-mas",
                        new.colors
                            .fields_mut()
                            .into_iter()
                            .filter(|(key, _)| !basic.contains(key)),
                    );
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(0.0);
                    if ui
                        .add(egui::Button::new("Restablecer").frame(false))
                        .on_hover_text("Volver todos los colores al tema")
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
                        "Esta fuente no es monoespaciada: en la terminal las letras pueden encimarse.",
                    );
                }

                group_heading(ui, "Tamaño y espaciado");
                ui.spacing_mut().slider_width = 160.0;
                setting_row(ui, "Tamaño", "Alto de la letra, en puntos", |ui| {
                    let size = egui::Slider::new(&mut new.font.size, 8.0..=48.0);
                    ui.add(size.step_by(1.0).fixed_decimals(0).suffix(" pt"));
                });
                setting_row(
                    ui,
                    "Interlineado",
                    "Alto de cada línea respecto de la letra",
                    |ui| {
                        let line_height = egui::Slider::new(&mut new.font.line_height, 1.0..=2.0);
                        ui.add(line_height.step_by(0.05).fixed_decimals(2).suffix(" ×"));
                    },
                );

                group_heading(ui, "Familia");
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 28.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        toggle(ui, "Incluir proporcionales", &mut menu.show_all).on_hover_text(
                            "Muestra también las fuentes de ancho variable, que no suelen \
                             cuadrar en una terminal",
                        );
                        ui.add_space(8.0);
                        search_field_hint(ui, &mut menu.search, "Buscar fuente…");
                    },
                );
                ui.add_space(6.0);
                let shown = font_list(ui, new, menu);
                ui.add_space(6.0);
                let count = match shown {
                    1 => "1 fuente".to_string(),
                    n => format!("{n} fuentes"),
                };
                ui.label(
                    egui::RichText::new(format!(
                        "{count} · Para agregar otra, arrastra un archivo .ttf u .otf a la ventana."
                    ))
                    .size(11.5)
                    .color(theme().muted()),
                );
            }
            Section::Terminal => {
                setting_row(
                    ui,
                    "Shell por defecto",
                    "La de las pestañas nuevas",
                    |ui| {
                        let response = egui::ComboBox::from_id_salt("shell")
                            .selected_text(&new.shell)
                            .show_ui(ui, |ui| {
                                for &i in installed_shells() {
                                    let name = SHELLS[i].name;
                                    ui.selectable_value(&mut new.shell, name.to_string(), name);
                                }
                            })
                            .response;
                        let _ = response.on_hover_text(keys!(
                            "La de las pestañas nuevas (",
                            "+Shift+T",
                            ")"
                        ));
                    },
                );
                setting_row(
                    ui,
                    "Buscar actualizaciones al abrir",
                    "Revisa si hay una versión nueva en GitHub",
                    |ui| {
                        ui.checkbox(&mut new.check_updates, "");
                    },
                );
            }
            Section::Agentes => settings_agents::section(ui, new, &mut menu.agents),
            Section::Asistente => settings_assistant::section(ui, new, &mut menu.assistant),
            Section::Consumo => settings_usage::section(ui, &mut new.daily_limits, &mut menu.usage),
            Section::Avanzado => {
                let active = format!("En uso: {}. Se aplica al reiniciar.", renderer::describe());
                setting_row(ui, "Motor gráfico", &active, |ui| {
                    egui::ComboBox::from_id_salt("renderer")
                        .selected_text(&new.renderer)
                        .show_ui(ui, |ui| {
                            for (name, gpu) in renderer::GPUS {
                                if gpu.available() {
                                    ui.selectable_value(&mut new.renderer, name.to_string(), name);
                                }
                            }
                        })
                        .response
                        .on_hover_text(
                            "Automático usa el nativo del sistema (DirectX 12 en Windows, Metal en \
                             macOS) y, si no arranca, prueba los demás. Cambia a OpenGL si algo se ve mal.",
                        );
                });
                if let Some(path) = config_path() {
                    setting_row(
                        ui,
                        "Archivo de configuración",
                        "Se abre con tu editor predeterminado",
                        |ui| {
                            if ui.button("Abrir config.toml").clicked() {
                                open(Link::File {
                                    path: path.clone(),
                                    line: None,
                                    col: None,
                                });
                            }
                        },
                    );
                } else {
                    ui.weak("No encuentro la carpeta de configuración.");
                }
            }
        });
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
        "Configuración",
        medium(14.0),
        theme().fg,
    );
    if !MAC {
        let close = egui::Rect::from_center_size(
            pos2(rect.max.x - 16.0, rect.center().y),
            vec2(24.0, 24.0),
        );
        if icon_button(ui, close, ui.scope_id().with("cerrar-ajustes"), Icon::Close)
            .on_hover_text("Cerrar")
            .clicked()
        {
            *open = false;
        }
    }
}

/// "Más colores" with a Tabler chevron (right when closed, down when open).
fn more_colors_header(ui: &mut egui::Ui, open: bool) -> bool {
    disclosure(ui, "Más colores", open)
}

/// A clickable header that opens and closes what is under it. True when clicked.
pub(super) fn disclosure(ui: &mut egui::Ui, text: &str, open: bool) -> bool {
    let height = 28.0;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    if response.hovered() {
        ui.painter().rect_filled(rect, RADIUS, theme().hover());
    }
    let icon = if open {
        Icon::Chevron
    } else {
        Icon::ChevronRight
    };
    let color = if response.hovered() {
        theme().fg
    } else {
        theme().secondary()
    };
    draw_icon(
        ui,
        icon,
        egui::pos2(rect.min.x + 10.0, rect.center().y),
        color,
    );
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
    search_field_hint(ui, filter, "Buscar…");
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
fn section_nav(ui: &mut egui::Ui, section: Section, selected: bool) -> bool {
    let height = 32.0;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, section.title())
    });
    if selected || response.has_focus() {
        ui.painter().rect_filled(rect, RADIUS, theme().hover());
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, RADIUS, theme().hover().gamma_multiply(0.5));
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
    response.clicked()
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
            egui::RichText::new(format!(
                "{} · {:.0} pt · interlineado {:.2}",
                settings.font.family, settings.font.size, settings.font.line_height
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
    let t = theme();
    let search = menu.search.trim().to_lowercase();
    let fonts: Vec<_> = menu
        .fonts
        .iter()
        .filter(|f| f.monospace || menu.show_all)
        .filter(|f| f.label.to_lowercase().contains(&search))
        .collect();
    egui::Frame::new()
        .fill(t.bg)
        .stroke(egui::Stroke::new(1.0, t.line()))
        .corner_radius(RADIUS + 1.0)
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if fonts.is_empty() {
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    let text = if search.is_empty() {
                        "No encontré fuentes instaladas.".to_string()
                    } else {
                        format!("Ninguna fuente coincide con «{}».", menu.search.trim())
                    };
                    ui.label(egui::RichText::new(text).color(t.muted()));
                });
                ui.add_space(14.0);
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt("lista de fuentes")
                .max_height(240.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for font in &fonts {
                        let selected = new.font.family == font.family;
                        let (rect, response) = selectable_row(ui, 28.0, selected);
                        let y = rect.center().y;
                        let color = if selected || response.hovered() {
                            t.fg
                        } else {
                            t.secondary()
                        };
                        let mut right = rect.max.x - 12.0;
                        if selected {
                            draw_icon_size(ui, Icon::Check, pos2(right - 2.0, y), t.fg, 14.0);
                            right -= 22.0;
                        }
                        if !font.monospace {
                            let tag = ui.painter().text(
                                pos2(right, y),
                                egui::Align2::RIGHT_CENTER,
                                "Proporcional",
                                egui::FontId::proportional(11.0),
                                t.muted(),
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
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2((full * 0.48).clamp(180.0, 260.0), 40.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.label(egui::RichText::new(name).strong());
                ui.label(
                    egui::RichText::new(description)
                        .size(11.5)
                        .color(theme().muted()),
                );
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.set_min_width(160.0);
            control(ui);
        });
    });
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(2.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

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
