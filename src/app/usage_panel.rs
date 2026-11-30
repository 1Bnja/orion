//! Vista del consumo de hoy. El resumen abre vistas acotadas por herramienta y modelo.

use super::chrome::{Icon, RADIUS, draw_icon, icon_image, inset_scrollbar, label, medium};
use crate::colors::theme;
use crate::config::{LimitTool, Price};
use crate::usage::{self, LimitLevel, LimitProgress, Tally, Tokens, Totals, count, dollars};
use eframe::egui::{self, Align, FontId, Layout, RichText, Sense, pos2, vec2};

#[derive(Clone, Default)]
enum Page {
    #[default]
    Summary,
    Tool(LimitTool),
    Model(LimitTool, String),
}

pub(super) fn show(
    ui: &mut egui::Ui,
    today: Option<&Tally>,
    prices: &[Price],
    limits: &[LimitProgress],
    reopened: bool,
) -> bool {
    let id = ui.scope_id().with("consumo-página");
    let page = if reopened {
        ui.data_mut(|data| data.remove::<Page>(id));
        Page::Summary
    } else {
        ui.data(|data| data.get_temp::<Page>(id))
            .unwrap_or_default()
    };
    let viewport = ui.ctx().content_rect();
    // El espacio depende de la ventana, no de la página. Así el anclaje no salta al volver.
    ui.set_width((viewport.width() - 48.0).clamp(125.0, 420.0));
    ui.set_height((viewport.height() - 90.0).clamp(80.0, 385.0));
    inset_scrollbar(ui);
    ui.spacing_mut().item_spacing.y = 4.0;

    let next = match page {
        Page::Summary => {
            let (configure, tool) = overview(ui, today, prices, limits);
            if configure {
                ui.close();
                return true;
            }
            tool.map(Page::Tool)
        }
        Page::Tool(tool) => tool_page(ui, today, prices, tool),
        Page::Model(tool, name) => model_page(ui, today, prices, tool, &name),
    };
    if let Some(next) = next {
        ui.data_mut(|data| data.insert_temp(id, next));
        ui.request_repaint();
    }
    false
}

fn overview(
    ui: &mut egui::Ui,
    today: Option<&Tally>,
    prices: &[Price],
    limits: &[LimitProgress],
) -> (bool, Option<LimitTool>) {
    let configure = if ui.available_width() >= 304.0 {
        ui.horizontal(|ui| {
            panel_title(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), configure_button)
                .inner
        })
        .inner
    } else {
        panel_title(ui);
        configure_button(ui)
    };
    if configure {
        return (true, None);
    }

    ui.add_space(8.0);
    let recorded = today.filter(|tally| !tally.is_empty());
    let fixed_summary = ui.ctx().content_rect().height() >= 350.0;
    if fixed_summary {
        summary(ui, today, prices);
    }
    if fixed_summary && recorded.is_none() && limits.is_empty() {
        return (false, None);
    }
    let tool = scroll_body(ui, "consumo-resumen", |ui| {
        if !fixed_summary {
            summary(ui, today, prices);
        }
        if !limits.is_empty() {
            section_heading(ui, "Topes diarios");
            for limit in limits {
                budget(ui, limit);
            }
        }
        let today = recorded?;
        section_heading(ui, "Por herramienta");
        let mut selected = None;
        for tool in [LimitTool::Claude, LimitTool::Codex] {
            let models = tool_models(Some(today), tool);
            if models.clone().next().is_some() {
                let amounts = amounts(&usage::totals(models, prices));
                if detail_row(ui, tool.title(), &amounts) {
                    selected = Some(tool);
                }
            }
        }
        selected
    });
    (false, tool)
}

fn scroll_body<R>(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let height = ui.available_height().max(0.0);
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, true])
        .min_scrolled_height(0.0)
        .max_height(height)
        .show(ui, |ui| {
            ui.add_space(4.0);
            body(ui)
        })
        .inner
}

fn back_button(ui: &mut egui::Ui, destination: &str) -> bool {
    let chevron = icon_image(ui, Icon::ChevronRight).rotate(std::f32::consts::PI, vec2(0.5, 0.5));
    ui.add(egui::Button::image_and_text(chevron, destination).min_size(vec2(0.0, 27.0)))
        .clicked()
}

fn tool_models(
    today: Option<&Tally>,
    tool: LimitTool,
) -> impl Iterator<Item = (&str, &Tokens)> + Clone {
    today
        .into_iter()
        .flat_map(usage::models)
        .filter_map(move |((source, model), tokens)| {
            (source == tool.title()).then_some((model, tokens))
        })
}

fn amounts(totals: &Totals) -> String {
    format!("{} tokens · {}", count(totals.tokens), cost_text(totals))
}

fn tool_page(
    ui: &mut egui::Ui,
    today: Option<&Tally>,
    prices: &[Price],
    tool: LimitTool,
) -> Option<Page> {
    if back_button(ui, "Consumo de hoy") {
        return Some(Page::Summary);
    }
    ui.add_space(6.0);
    ui.label(RichText::new(tool.title()).font(medium(17.0)));

    let models = tool_models(today, tool);
    if models.clone().next().is_none() {
        ui.colored_label(
            theme().secondary(),
            "Todavía no hay consumo registrado hoy.",
        );
        return None;
    }
    ui.colored_label(
        theme().secondary(),
        amounts(&usage::totals(models.clone(), prices)),
    );
    ui.add_space(4.0);
    scroll_body(ui, ("consumo-modelos", tool), |ui| {
        section_heading(ui, "Modelos");
        let mut next = None;
        for (name, tokens) in models {
            let totals = usage::totals(std::iter::once((name, tokens)), prices);
            if detail_row(ui, name, &amounts(&totals)) {
                next = Some(Page::Model(tool, name.to_owned()));
            }
        }
        next
    })
}

fn model_page(
    ui: &mut egui::Ui,
    today: Option<&Tally>,
    prices: &[Price],
    tool: LimitTool,
    name: &str,
) -> Option<Page> {
    if back_button(ui, tool.title()) {
        return Some(Page::Tool(tool));
    }
    scroll_body(ui, ("consumo-modelo", tool, name), |ui| {
        ui.label(RichText::new(name).font(medium(17.0)));
        if let Some((_, tokens)) = tool_models(today, tool).find(|(model, _)| *model == name) {
            let totals = usage::totals(std::iter::once((name, tokens)), prices);
            ui.colored_label(theme().secondary(), amounts(&totals));
            section_heading(ui, "Desglose de tokens");
            for (caption, value) in usage::token_details(tokens) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(caption).font(medium(12.0)));
                    ui.colored_label(theme().secondary(), count(value));
                });
            }
        } else {
            ui.colored_label(
                theme().secondary(),
                "Este modelo no tiene consumo registrado hoy.",
            );
        }
    });
    None
}

fn panel_title(ui: &mut egui::Ui) {
    ui.label(RichText::new("Consumo de hoy").font(medium(17.0)));
}

fn configure_button(ui: &mut egui::Ui) -> bool {
    ui.add(
        egui::Button::image_and_text(icon_image(ui, Icon::Gear), "Configurar topes")
            .min_size(vec2(0.0, 27.0))
            .stroke(egui::Stroke::new(1.0, theme().frame_line())),
    )
    .clicked()
}

fn summary(ui: &mut egui::Ui, today: Option<&Tally>, prices: &[Price]) {
    let Some(tally) = today.filter(|tally| !tally.is_empty()) else {
        ui.colored_label(
            theme().secondary(),
            if today.is_some() {
                "Todavía no hay consumo registrado hoy."
            } else {
                "Leyendo el consumo de hoy…"
            },
        );
        return;
    };

    let totals = usage::totals(
        usage::models(tally).map(|((_, model), t)| (model, t)),
        prices,
    );
    let tokens = count(totals.tokens);
    let cost = cost_text(&totals);
    egui::Frame::new()
        .fill(theme().hover().gamma_multiply(0.55))
        .corner_radius(RADIUS)
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if ui.available_width() >= 266.0 {
                ui.columns(2, |columns| {
                    metric(&mut columns[0], "Tokens registrados", &tokens);
                    metric(&mut columns[1], "Costo estimado", &cost);
                });
            } else {
                metric(ui, "Tokens registrados", &tokens);
                ui.add_space(5.0);
                metric(ui, "Costo estimado", &cost);
            }
        });
    if totals.missing_prices {
        ui.add_space(2.0);
        ui.colored_label(
            theme().secondary(),
            "El costo solo incluye los modelos con precio.",
        );
    }
}

fn metric(ui: &mut egui::Ui, caption: &str, value: &str) {
    ui.colored_label(theme().secondary(), caption);
    ui.label(RichText::new(value).font(medium(21.0)));
}

fn section_heading(ui: &mut egui::Ui, title: &str) {
    ui.add_space(5.0);
    ui.separator();
    ui.add_space(4.0);
    ui.label(RichText::new(title).font(medium(13.0)));
    ui.add_space(2.0);
}

fn cost_text(totals: &Totals) -> String {
    totals.usd.map_or_else(
        || "Sin precio".into(),
        |cost| {
            let prefix = if totals.missing_prices { "≥ " } else { "" };
            format!("{prefix}{}", dollars(cost))
        },
    )
}

fn budget(ui: &mut egui::Ui, limit: &LimitProgress) {
    let (color, status) = match limit.level() {
        LimitLevel::Below => (theme().accent(), ""),
        LimitLevel::Warning => (theme().ansi[3], "Cerca del tope"),
        LimitLevel::Reached => (theme().ansi[1], "Tope alcanzado"),
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(limit.label()).font(medium(12.0)));
        if !status.is_empty() {
            ui.colored_label(color, status);
        }
    });
    ui.horizontal_wrapped(|ui| {
        let prefix = if limit.missing_prices && limit.fraction.is_some() {
            "≥ "
        } else {
            ""
        };
        ui.colored_label(theme().secondary(), format!("{prefix}{}", limit.amount));
        if let Some(fraction) = limit.fraction {
            let percent = if fraction >= 10.0 {
                "≥ 1.000 %".into()
            } else {
                format!("{prefix}{:.0} %", (fraction * 100.0).floor())
            };
            ui.colored_label(theme().secondary(), format!("· {percent}"));
        }
    });
    if let Some(fraction) = limit.fraction {
        ui.add(
            egui::ProgressBar::new(fraction.min(1.0) as f32)
                .desired_height(6.0)
                .fill(color),
        );
    }
    ui.add_space(7.0);
}

fn detail_row(ui: &mut egui::Ui, title_text: &str, subtitle: &str) -> bool {
    let title_font = medium(13.0);
    let subtitle_font = FontId::proportional(12.0);
    let width = ui.available_width();
    let metrics = ui.painter().layout_no_wrap(
        subtitle.to_owned(),
        subtitle_font.clone(),
        theme().secondary(),
    );
    let title_width = ui
        .painter()
        .layout_no_wrap(title_text.into(), title_font.clone(), theme().fg)
        .size()
        .x;
    let fits = title_width + metrics.size().x + 54.0 <= width;
    let metrics = if fits {
        metrics
    } else {
        ui.painter().layout(
            subtitle.to_owned(),
            subtitle_font,
            theme().secondary(),
            (width - 31.0).max(1.0),
        )
    };
    let wrapped_title = (!fits).then(|| {
        ui.painter().layout(
            title_text.into(),
            title_font.clone(),
            theme().fg,
            (width - 31.0).max(1.0),
        )
    });
    let title_height = wrapped_title.as_ref().map_or(0.0, |title| title.size().y);
    let height = if fits {
        30.0
    } else {
        15.0 + title_height + metrics.size().y
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            format!("Ver {title_text}. {subtitle}"),
        )
    });
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, RADIUS, theme().hover());
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            RADIUS,
            egui::Stroke::new(1.0, theme().accent()),
            egui::StrokeKind::Inside,
        );
    }
    let center_y = if fits {
        rect.center().y
    } else {
        rect.min.y + 6.0 + title_height / 2.0
    };
    draw_icon(
        ui,
        Icon::ChevronRight,
        pos2(rect.min.x + 11.0, center_y),
        theme().secondary(),
    );
    let text = rect
        .with_min_x(rect.min.x + 24.0)
        .with_max_x(rect.max.x - 7.0);
    if let Some(title) = wrapped_title {
        ui.painter()
            .galley(pos2(text.min.x, rect.min.y + 6.0), title, theme().fg);
    } else {
        let title_rect = text.with_max_x(text.max.x - metrics.size().x - 9.0);
        label(ui.painter(), title_rect, title_text, title_font, theme().fg);
    }
    let metrics_pos = if fits {
        pos2(
            text.max.x - metrics.size().x,
            text.center().y - metrics.size().y / 2.0,
        )
    } else {
        pos2(text.min.x, rect.min.y + 9.0 + title_height)
    };
    ui.painter()
        .galley(metrics_pos, metrics, theme().secondary());

    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navegar_al_modelo_reemplaza_el_resumen_y_permite_volver() {
        let tally = Tally::from([
            (("Claude Code", "claude-opus-5-5".into()), Tokens::default()),
            (("Codex", "codex-review".into()), Tokens::default()),
            (("Codex", "codex-solver".into()), Tokens::default()),
        ]);
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(720.0, 480.0));
        let ctx = egui::Context::default();
        let bounds = std::cell::Cell::new(None);
        let expected_bounds = std::cell::Cell::new(None);
        let frame = |events| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let row = ui.button("Hoy");
                let popup = egui::Popup::menu(&row)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| assert!(!show(ui, Some(&tally), &[], &[], row.clicked())));
                bounds.set(popup.map(|popup| popup.response.rect));
            });
            output.textures_delta.clear();
            if let Some(expected) = expected_bounds.get() {
                assert_eq!(bounds.get(), Some(expected));
            }
            output
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Text(text) => {
                        let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
                        Some((text.galley.text().to_owned(), rect, shape.clip_rect))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let click = |label: &str, shapes: &[(String, egui::Rect, egui::Rect)]| {
            let (_, rect, _) = shapes
                .iter()
                .find(|(text, _, _)| text == label)
                .unwrap_or_else(|| panic!("no se encontró {label}"));
            let pos = rect.center();
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(pos), button(true)]);
            frame(vec![button(false)]);
            frame(Vec::new())
        };
        let sidebar = frame(Vec::new());
        let summary = click("Hoy", &sidebar);
        expected_bounds.set(bounds.get());
        assert!(expected_bounds.get().is_some());
        let tool = click("Codex", &summary);
        assert!(tool.iter().any(|(text, _, _)| text == "codex-review"));
        assert!(!tool.iter().any(|(text, _, _)| text == "Tokens registrados"));

        let model = click("codex-solver", &tool);
        for caption in ["Entrada", "Salida", "Caché leída", "Caché escrita"] {
            let (_, rect, clip) = model.iter().find(|(text, _, _)| text == caption).unwrap();
            assert!(
                clip.expand(1.0).contains_rect(*rect),
                "{caption}: {rect:?}, recorte {clip:?}"
            );
        }
        assert!(!model.iter().any(|(text, _, _)| text == "codex-review"));
        let tool = click("Codex", &model);
        let summary = click("Consumo de hoy", &tool);
        assert!(summary.iter().any(|(text, _, _)| text == "Claude Code"));

        let tool = click("Codex", &summary);
        expected_bounds.set(None);
        let closed = click("Hoy", &tool);
        let reopened = click("Hoy", &closed);
        assert!(
            reopened
                .iter()
                .any(|(text, _, _)| text == "Tokens registrados")
        );
    }

    #[test]
    fn los_totales_y_desgloses_caben_en_el_ancho_del_panel() {
        let tally = Tally::from([(
            ("Claude Code", "claude-opus-5-5".into()),
            Default::default(),
        )]);
        for [width, height] in [[190.0, 220.0], [315.0, 480.0], [720.0, 480.0]] {
            let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height));
            let ctx = egui::Context::default();
            let frame = |events| {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    assert!(!show(ui, Some(&tally), &[], &[], false));
                });
                output.textures_delta.clear();
                output.shapes
            };
            let shapes = frame(Vec::new());
            let assert_label = |shapes: &[egui::epaint::ClippedShape], expected| {
                let (text, clip) = shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text().trim() == expected => {
                            Some((text, shape.clip_rect))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("no se dibujó {expected} a {width} pt"));
                assert!(
                    text.pos.x >= clip.min.x - 1.0,
                    "{expected} empieza fuera del panel a {width} pt"
                );
                assert!(
                    text.pos.x + text.galley.size().x <= clip.max.x + 1.0,
                    "{expected} se sale del panel a {width} pt"
                );
                assert!(
                    text.pos.y >= clip.min.y - 1.0,
                    "{expected} está recortado arriba a {width} pt"
                );
            };
            assert_label(&shapes, "Consumo de hoy");
            assert_label(&shapes, "Tokens registrados");
            if height >= 350.0 {
                assert_label(&shapes, "Costo estimado");
                assert_label(&shapes, "Claude Code");
            } else {
                frame(vec![
                    egui::Event::PointerMoved(pos2(60.0, 120.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Trackpad,
                        delta: vec2(0.0, -140.0),
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
                let scrolled = frame(Vec::new());
                assert_label(&scrolled, "Claude Code");
            }
        }
    }
}
