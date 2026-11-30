//! Vista del consumo de hoy. Las herramientas se abren para ver el detalle de sus modelos.

use super::chrome::{Icon, RADIUS, draw_icon, icon_image, inset_scrollbar, label, medium};
use crate::colors::theme;
use crate::config::{LimitTool, Price};
use crate::usage::{self, LimitLevel, LimitProgress, Tally, Totals, count, dollars};
use eframe::egui::{self, Align, FontId, Layout, RichText, Sense, pos2, vec2};

pub(super) fn show(
    ui: &mut egui::Ui,
    today: Option<&Tally>,
    prices: &[Price],
    limits: &[LimitProgress],
) -> bool {
    let viewport = ui.ctx().content_rect();
    ui.set_width((viewport.width() - 48.0).clamp(125.0, 420.0));
    inset_scrollbar(ui);
    ui.spacing_mut().item_spacing.y = 4.0;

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
        ui.close();
        return true;
    }

    ui.add_space(8.0);
    let recorded = today.filter(|tally| !tally.is_empty());
    let fixed_summary = viewport.height() >= 350.0;
    if fixed_summary {
        summary(ui, today, prices);
    }
    if fixed_summary && recorded.is_none() && limits.is_empty() {
        return false;
    }

    // La altura se calcula después de reservar el encabezado y los márgenes del popup.
    let scroll_height = (viewport.height() - ui.min_rect().height() - 78.0).clamp(28.0, 460.0);
    egui::ScrollArea::vertical()
        .id_salt(if fixed_summary {
            "consumo-detalle"
        } else {
            "consumo-compacto"
        })
        .auto_shrink([false, true])
        .min_scrolled_height(0.0)
        .max_height(scroll_height)
        .show(ui, |ui| {
            ui.add_space(4.0);
            if !fixed_summary {
                summary(ui, today, prices);
            }
            if !limits.is_empty() {
                section_heading(ui, "Topes diarios");
                for limit in limits {
                    budget(ui, limit);
                }
            }
            if let Some(today) = recorded {
                section_heading(ui, "Por herramienta");
                for tool in [LimitTool::Claude, LimitTool::Codex] {
                    tool_details(ui, tool.title(), today, prices);
                }
            }
        });
    false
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

fn tool_details(ui: &mut egui::Ui, tool: &str, today: &Tally, prices: &[Price]) {
    let models = usage::models(today)
        .filter_map(|((source, model), tokens)| (source == tool).then_some((model, tokens)));
    if models.clone().next().is_none() {
        return;
    }
    let totals = usage::totals(models.clone(), prices);
    let subtitle = format!("{} tokens · {}", count(totals.tokens), cost_text(&totals));
    let id = ui.make_persistent_id(("consumo-modelos", tool));
    let mut state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    let title_font = medium(13.0);
    let subtitle_font = FontId::proportional(12.0);
    let width = ui.available_width();
    let metrics =
        ui.painter()
            .layout_no_wrap(subtitle.clone(), subtitle_font.clone(), theme().secondary());
    let title_width = ui
        .painter()
        .layout_no_wrap(tool.into(), title_font.clone(), theme().fg)
        .size()
        .x;
    let fits = title_width + metrics.size().x + 54.0 <= width;
    let metrics = if fits {
        metrics
    } else {
        ui.painter().layout(
            subtitle.clone(),
            subtitle_font,
            theme().secondary(),
            (width - 31.0).max(1.0),
        )
    };
    let height = if fits { 30.0 } else { 29.0 + metrics.size().y };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if response.clicked() {
        state.toggle(ui);
    }
    let open = state.is_open();
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            format!(
                "{} modelos de {tool}. {subtitle}",
                if open { "Ocultar" } else { "Mostrar" }
            ),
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
    let icon = if open {
        Icon::Chevron
    } else {
        Icon::ChevronRight
    };
    let center_y = if fits {
        rect.center().y
    } else {
        rect.min.y + 13.0
    };
    draw_icon(
        ui,
        icon,
        pos2(rect.min.x + 11.0, center_y),
        theme().secondary(),
    );
    let text = rect
        .with_min_x(rect.min.x + 24.0)
        .with_max_x(rect.max.x - 7.0);
    let title = if fits {
        text.with_max_x(text.max.x - metrics.size().x - 9.0)
    } else {
        text.with_max_y(rect.min.y + 26.0)
    };
    label(ui.painter(), title, tool, title_font, theme().fg);
    let metrics_pos = if fits {
        pos2(
            text.max.x - metrics.size().x,
            text.center().y - metrics.size().y / 2.0,
        )
    } else {
        pos2(text.min.x, rect.min.y + 23.0)
    };
    ui.painter()
        .galley(metrics_pos, metrics, theme().secondary());

    state.show_body_unindented(ui, |ui| {
        ui.indent(id, |ui| {
            for (i, (model, tokens)) in models.enumerate() {
                if i > 0 {
                    ui.separator();
                }
                let cost = usage::totals(std::iter::once((model, tokens)), prices);
                ui.label(RichText::new(model).font(medium(12.0)));
                ui.colored_label(
                    theme().secondary(),
                    format!("{} tokens · {}", count(cost.tokens), cost_text(&cost)),
                );
                ui.colored_label(theme().secondary(), usage::token_details(tokens));
                ui.add_space(4.0);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    assert!(!show(ui, Some(&tally), &[], &[]));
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
