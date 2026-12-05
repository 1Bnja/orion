//! Vista del consumo de hoy. El resumen abre vistas acotadas por herramienta y modelo.

use super::chrome::{Icon, RADIUS, icon_image, inset_scrollbar, medium};
use crate::colors::theme;
use crate::config::{LimitTool, Price};
use crate::i18n::{t, tf};
use crate::usage::{
    self, LimitLevel, LimitProgress, Tally, Tokens, Totals, count, dollars, token_amount,
};
use eframe::egui::{self, Align, FontId, Layout, RichText, Sense, pos2, vec2};

#[derive(Clone, Default)]
enum Page {
    #[default]
    Summary,
    Tool(LimitTool),
    Model(LimitTool, String),
}

const PAGE_FADE_SECONDS: f64 = 0.15;

#[derive(Clone, Default)]
struct Navigation {
    page: Page,
    fade: Option<Fade>,
}

#[derive(Clone)]
struct Fade {
    started: f64,
    outgoing: std::sync::Arc<[egui::epaint::ClippedShape]>,
}

impl Fade {
    fn opacity(&self, now: f64) -> (f32, f32) {
        let progress = ((now - self.started) / PAGE_FADE_SECONDS).clamp(0.0, 1.0) as f32;
        // El contenido nuevo aparece enseguida y el anterior se desvanece antes de mezclarse.
        let incoming = 1.0 - 0.85 * (1.0 - progress).powi(3);
        let outgoing = (1.0 - progress / 0.66).max(0.0).powi(2);
        (incoming, outgoing)
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    today: Option<&Tally>,
    prices: &[Price],
    limits: &[LimitProgress],
    reopened: bool,
) -> bool {
    let id = ui.scope_id().with("consumo-página");
    let mut navigation = ui
        .data_mut(|data| data.remove_temp::<Navigation>(id))
        .filter(|_| !reopened)
        .unwrap_or_default();
    let viewport = ui.ctx().content_rect();
    // El espacio depende de la ventana, no de la página. Así el anclaje no salta al volver.
    ui.set_width((viewport.width() - 48.0).clamp(125.0, 420.0));
    ui.set_height((viewport.height() - 90.0).clamp(80.0, 385.0));
    inset_scrollbar(ui);
    ui.spacing_mut().item_spacing.y = 4.0;

    let animate = ui.style().animation_time > 0.0 && ui.is_visible();
    let now = ui.input(|input| input.time);
    if let Some(fade) = &navigation.fade {
        if animate && now < fade.started + PAGE_FADE_SECONDS {
            let (incoming, outgoing) = fade.opacity(now);
            let bounds = ui.min_rect().intersect(ui.clip_rect());
            if outgoing > 0.0 {
                let mut painter = ui.painter().with_clip_rect(bounds);
                painter.multiply_opacity(outgoing);
                for shape in fade.outgoing.iter() {
                    painter
                        .with_clip_rect(shape.clip_rect)
                        .add(shape.shape.clone());
                }
            }
            ui.multiply_opacity(incoming);
            ui.request_repaint();
        } else {
            navigation.fade = None;
        }
    }

    let layer = ui.layer_id();
    let first_shape = ui
        .ctx()
        .graphics(|graphics| graphics.get(layer).map_or(0, |paint| paint.next_idx().0));
    let next = match &navigation.page {
        Page::Summary => {
            let (configure, tool) = overview(ui, today, prices, limits);
            if configure {
                ui.close();
                return true;
            }
            tool.map(Page::Tool)
        }
        Page::Tool(tool) => tool_page(ui, today, prices, *tool),
        Page::Model(tool, name) => model_page(ui, today, prices, *tool, name),
    };
    if let Some(next) = next {
        navigation.page = next;
        // Solo se conserva el dibujo de la página saliente. Sus controles ya no reciben eventos.
        navigation.fade = animate.then(|| Fade {
            started: now,
            outgoing: ui.ctx().graphics(|graphics| {
                graphics
                    .get(layer)
                    .into_iter()
                    .flat_map(|paint| paint.all_entries().skip(first_shape))
                    .cloned()
                    .collect()
            }),
        });
        ui.request_repaint();
    }
    ui.data_mut(|data| data.insert_temp(id, navigation));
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
                if detail_row(ui, tool.title(), &amounts, t("Ver modelos")) {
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
    let back = back_button(ui, t("Consumo de hoy")).then_some(Page::Summary);
    ui.add_space(6.0);
    ui.label(RichText::new(tool.title()).font(medium(17.0)));

    let models = tool_models(today, tool);
    if models.clone().next().is_none() {
        ui.colored_label(
            theme().secondary(),
            t("Todavía no hay consumo registrado hoy."),
        );
        return back;
    }
    ui.colored_label(
        theme().secondary(),
        amounts(&usage::totals(models.clone(), prices)),
    );
    ui.add_space(4.0);
    let next = scroll_body(ui, ("consumo-modelos", tool), |ui| {
        section_heading(ui, "Modelos");
        ui.colored_label(
            theme().secondary(),
            t("Selecciona un modelo para ver su consumo."),
        );
        let mut rows: Vec<_> = models
            .map(|(name, tokens)| (name, usage::totals(std::iter::once((name, tokens)), prices)))
            .collect();
        rows.sort_by(|a, b| b.1.tokens.cmp(&a.1.tokens).then_with(|| a.0.cmp(b.0)));
        let has_prices = rows.iter().any(|(_, totals)| totals.usd.is_some());
        let cost_heading = if has_prices { t("Costo (USD)") } else { "" };
        table_header(ui, [t("Modelo"), t("Tokens"), cost_heading]);
        let mut next = None;
        for (name, totals) in &rows {
            let quantity = token_amount(totals.tokens);
            let cost = totals.usd.map_or_else(|| "—".into(), dollars);
            let spoken_cost = if totals.usd.is_some() {
                cost.as_str()
            } else {
                t("Sin precio")
            };
            if data_row(
                ui,
                [name, &quantity, if has_prices { &cost } else { "" }],
                &tf(
                    "Ver consumo de {nombre}. {cantidad} tokens. {costo}",
                    &[
                        ("nombre", *name),
                        ("cantidad", &quantity),
                        ("costo", spoken_cost),
                    ],
                ),
                RowKind::Model,
            ) {
                next = Some(Page::Model(tool, (*name).to_owned()));
            }
        }
        if rows.iter().any(|(_, totals)| totals.usd.is_none()) {
            ui.add_space(4.0);
            ui.colored_label(
                theme().secondary(),
                if has_prices {
                    t("— indica que el modelo no tiene un precio disponible.")
                } else {
                    t("El costo de estos modelos no está disponible.")
                },
            );
        }
        next
    });
    // Se dibuja la página completa en el fotograma en que empieza el fundido.
    back.or(next)
}

fn model_page(
    ui: &mut egui::Ui,
    today: Option<&Tally>,
    prices: &[Price],
    tool: LimitTool,
    name: &str,
) -> Option<Page> {
    let back = back_button(ui, tool.title()).then_some(Page::Tool(tool));
    scroll_body(ui, ("consumo-modelo", tool, name), |ui| {
        ui.label(RichText::new(name).font(medium(17.0)));
        if let Some((_, tokens)) = tool_models(today, tool).find(|(model, _)| *model == name) {
            let totals = usage::totals(std::iter::once((name, tokens)), prices);
            ui.add_space(6.0);
            let total_text = token_amount(totals.tokens);
            let cost = cost_text(&totals);
            if ui.available_width() >= 260.0 {
                ui.columns(2, |columns| {
                    metric(&mut columns[0], "Tokens totales", &total_text);
                    metric(&mut columns[1], "Costo estimado", &cost);
                });
            } else {
                metric(ui, "Tokens totales", &total_text);
                ui.add_space(3.0);
                metric(ui, "Costo estimado", &cost);
            }
            section_heading(ui, "Desglose de tokens");
            table_header(ui, [t("Categoría"), t("Tokens"), t("% del total")]);
            for (caption, value) in usage::token_details(tokens) {
                let quantity = token_amount(value);
                let share = token_share(value, totals.tokens);
                data_row(
                    ui,
                    [caption, &quantity, &share],
                    &tf(
                        "{parte}. {cantidad} tokens. {porcion} del total.",
                        &[
                            ("parte", caption),
                            ("cantidad", &quantity),
                            ("porcion", &share),
                        ],
                    ),
                    RowKind::Metric,
                );
            }
        } else {
            ui.colored_label(
                theme().secondary(),
                t("Este modelo no tiene consumo registrado hoy."),
            );
        }
    });
    back
}

fn token_share(value: u64, total: u64) -> String {
    if total == 0 {
        return "—".into();
    }
    let percent = 100.0 * value as f64 / total as f64;
    if value > 0 && percent < 0.1 {
        return "< 0,1 %".into();
    }
    format!("{percent:.1} %").replace('.', ",")
}

#[derive(Clone, Copy, PartialEq)]
enum RowKind {
    Header,
    Model,
    Metric,
}

const TABLE_WIDTH: f32 = 300.0;

fn table_header(ui: &mut egui::Ui, columns: [&str; 3]) {
    if ui.available_width() >= TABLE_WIDTH {
        data_row(ui, columns, "", RowKind::Header);
    }
}

fn data_row(
    ui: &mut egui::Ui,
    [name, quantity, trailing]: [&str; 3],
    description: &str,
    kind: RowKind,
) -> bool {
    let width = ui.available_width();
    let wide = width >= TABLE_WIDTH;
    let padding = 8.0;
    let content_width = (width - 2.0 * padding).max(1.0);
    let number_width = content_width * 0.26;
    let has_trailing = !trailing.is_empty();
    let trailing_width = if has_trailing {
        content_width * 0.30
    } else {
        0.0
    };
    let header = kind == RowKind::Header;
    let painter = ui.painter();
    let font = FontId::proportional(if header { 11.5 } else { 12.0 });
    let text = theme().secondary();
    let title_color = if header { text } else { theme().fg };
    let title = painter.layout(
        name.into(),
        if header { font.clone() } else { medium(13.0) },
        title_color,
        if wide {
            content_width - number_width - trailing_width - 16.0
        } else {
            content_width
        },
    );
    let quantity = if wide {
        quantity.to_owned()
    } else {
        format!("{quantity} tokens")
    };
    let values = if wide {
        [
            painter.layout(quantity, font.clone(), text, number_width - 4.0),
            painter.layout(trailing.into(), font, text, (trailing_width - 4.0).max(1.0)),
        ]
    } else {
        let amounts = if has_trailing {
            format!("{quantity}  ·  {trailing}")
        } else {
            quantity
        };
        [
            painter.layout(amounts, font.clone(), text, content_width),
            painter.layout_no_wrap(String::new(), font, text),
        ]
    };
    let row_height = if wide {
        title
            .size()
            .y
            .max(values[0].size().y)
            .max(values[1].size().y)
    } else {
        title.size().y + 3.0 + values[0].size().y
    };
    let height = row_height + if header { 10.0 } else { 15.0 };
    let sense = if kind == RowKind::Model {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    if !header {
        let role = if kind == RowKind::Model {
            egui::Role::Button
        } else {
            egui::Role::Label
        };
        response.widget_info(|| egui::WidgetInfo::labeled(role, true, description));
    }
    let painter = ui.painter();
    if kind == RowKind::Model && (response.hovered() || response.has_focus()) {
        painter.rect_filled(rect, RADIUS, theme().hover());
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                RADIUS,
                egui::Stroke::new(1.0, theme().accent()),
                egui::StrokeKind::Inside,
            );
        }
    }
    let x = rect.min.x + padding;
    let y = rect.center().y - row_height / 2.0;
    let left_value = if wide {
        rect.max.x - padding - trailing_width - values[0].size().x
    } else {
        x
    };
    let [value, last] = values;
    let value_y = if wide {
        rect.center().y - value.size().y / 2.0
    } else {
        y + title.size().y + 3.0
    };
    painter.galley(pos2(left_value, value_y), value, text);
    if wide && has_trailing {
        painter.galley(
            pos2(
                rect.max.x - padding - last.size().x,
                rect.center().y - last.size().y / 2.0,
            ),
            last,
            text,
        );
    }
    painter.galley(pos2(x, y), title, title_color);
    painter.hline(
        rect.min.x + padding..=rect.max.x - padding,
        rect.max.y,
        egui::Stroke::new(1.0, theme().frame_line()),
    );
    response.clicked()
}

fn panel_title(ui: &mut egui::Ui) {
    ui.label(RichText::new(t("Consumo de hoy")).font(medium(17.0)));
}

fn configure_button(ui: &mut egui::Ui) -> bool {
    ui.add(
        egui::Button::image_and_text(icon_image(ui, Icon::Gear), t("Configurar topes"))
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
                t("Todavía no hay consumo registrado hoy.")
            } else {
                t("Leyendo el consumo de hoy…")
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
            t("El costo solo incluye los modelos con precio."),
        );
    }
}

fn metric(ui: &mut egui::Ui, caption: &'static str, value: &str) {
    ui.colored_label(theme().secondary(), t(caption));
    ui.label(RichText::new(value).font(medium(21.0)));
}

fn section_heading(ui: &mut egui::Ui, title: &'static str) {
    ui.add_space(5.0);
    ui.separator();
    ui.add_space(4.0);
    ui.label(RichText::new(t(title)).font(medium(13.0)));
    ui.add_space(2.0);
}

fn cost_text(totals: &Totals) -> String {
    totals.usd.map_or_else(
        || t("Sin precio").into(),
        |cost| {
            let prefix = if totals.missing_prices { "≥ " } else { "" };
            format!("{prefix}{}", dollars(cost))
        },
    )
}

fn budget(ui: &mut egui::Ui, limit: &LimitProgress) {
    let (color, status) = match limit.level() {
        LimitLevel::Below => (theme().accent(), ""),
        LimitLevel::Warning => (theme().ansi[3], t("Cerca del tope")),
        LimitLevel::Reached => (theme().ansi[1], t("Tope alcanzado")),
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

fn detail_row(ui: &mut egui::Ui, title: &str, subtitle: &str, action: &str) -> bool {
    let width = ui.available_width();
    let padding = 8.0;
    let content_width = (width - 2.0 * padding).max(1.0);
    let gap = 10.0;
    let painter = ui.painter();
    let title_font = medium(13.0);
    let subtitle_font = FontId::proportional(12.0);
    let action = painter.layout_no_wrap(action.into(), medium(11.5), theme().fg);
    let title_inline = painter.layout_no_wrap(title.into(), title_font.clone(), theme().fg);
    let amounts_inline =
        painter.layout_no_wrap(subtitle.into(), subtitle_font.clone(), theme().secondary());
    let inline = title_inline.size().x + amounts_inline.size().x + action.size().x + 2.0 * gap
        <= content_width;
    let title_and_action = title_inline.size().x + action.size().x + gap <= content_width;

    let title = if title_and_action {
        title_inline
    } else {
        painter.layout(title.into(), title_font, theme().fg, content_width)
    };
    let amounts = if inline {
        amounts_inline
    } else {
        painter.layout(
            subtitle.into(),
            subtitle_font,
            theme().secondary(),
            content_width,
        )
    };
    let first_line = if title_and_action {
        title.size().y.max(action.size().y)
    } else {
        title.size().y
    };
    let line_gap = 3.0;
    let height = if inline {
        32.0_f32.max(first_line.max(amounts.size().y) + 2.0 * padding)
    } else {
        let action_line = if title_and_action {
            0.0
        } else {
            action.size().y + line_gap
        };
        2.0 * padding + first_line + line_gap + amounts.size().y + action_line
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            tf(
                "{accion} de {titulo}. {subtitulo}",
                &[
                    ("accion", action.text()),
                    ("titulo", title.text()),
                    ("subtitulo", subtitle),
                ],
            ),
        )
    });
    let painter = ui.painter();
    if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, RADIUS, theme().hover());
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            RADIUS,
            egui::Stroke::new(1.0, theme().accent()),
            egui::StrokeKind::Inside,
        );
    }

    let left = rect.min.x + padding;
    let right = rect.max.x - padding;
    let top = rect.min.y + padding;
    let first_center = if inline {
        rect.center().y
    } else {
        top + first_line / 2.0
    };
    painter.galley(
        pos2(left, first_center - title.size().y / 2.0),
        title,
        theme().fg,
    );

    let amounts_y = if inline {
        rect.center().y - amounts.size().y / 2.0
    } else {
        top + first_line + line_gap
    };
    let action_y = if title_and_action {
        first_center - action.size().y / 2.0
    } else {
        amounts_y + amounts.size().y + line_gap
    };
    let amounts_x = if inline {
        right - action.size().x - gap - amounts.size().x
    } else {
        left
    };
    painter.galley(pos2(amounts_x, amounts_y), amounts, theme().secondary());
    painter.galley(pos2(right - action.size().x, action_y), action, theme().fg);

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
        let clock = std::cell::Cell::new(1.0);
        let frame = |events| {
            clock.set(clock.get() + 1.0 / 60.0);
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                time: Some(clock.get()),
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
                        Some((
                            text.galley.text().to_owned(),
                            rect,
                            shape.clip_rect,
                            f32::from(text.fallback_color.a()) / 255.0,
                        ))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let click = |label: &str, shapes: &[(String, egui::Rect, egui::Rect, f32)]| {
            let (_, rect, _, _) = shapes
                .iter()
                .find(|(text, _, _, _)| text == label)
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
        let crossing = click("Codex", &summary);
        for caption in ["Tokens registrados", "codex-review"] {
            let (_, _, _, opacity) = crossing
                .iter()
                .find(|(text, _, _, _)| text == caption)
                .unwrap();
            assert!((0.0..1.0).contains(opacity), "{caption}: {opacity}");
        }
        let settle = || {
            clock.set(clock.get() + PAGE_FADE_SECONDS);
            frame(Vec::new())
        };
        // Se puede abrir el modelo mientras su lista aún está apareciendo.
        click("codex-solver", &crossing);
        let model = settle();
        for caption in ["Entrada", "Salida", "Caché leída", "Caché escrita"] {
            let (_, rect, clip, _) = model
                .iter()
                .find(|(text, _, _, _)| text == caption)
                .unwrap();
            assert!(
                clip.expand(1.0).contains_rect(*rect),
                "{caption}: {rect:?}, recorte {clip:?}"
            );
        }
        assert!(!model.iter().any(|(text, _, _, _)| text == "codex-review"));
        click("Codex", &model);
        let tool = settle();
        assert!(
            tool.iter()
                .any(|(text, _, _, opacity)| text == "codex-review" && *opacity == 1.0)
        );
        assert!(
            !tool
                .iter()
                .any(|(text, _, _, _)| text == "Tokens registrados")
        );
        let returning = click("Consumo de hoy", &tool);
        assert!(
            returning
                .iter()
                .any(|(text, _, _, _)| text == "codex-review")
        );
        let summary = settle();
        assert!(summary.iter().any(|(text, _, _, _)| text == "Claude Code"));

        let tool = click("Codex", &summary);
        expected_bounds.set(None);
        let closed = click("Hoy", &tool);
        let reopened = click("Hoy", &closed);
        assert!(
            reopened
                .iter()
                .any(|(text, _, _, _)| text == "Tokens registrados")
        );
    }

    #[test]
    fn las_columnas_numericas_se_alinean_y_el_desglose_indica_su_parte_del_total() {
        assert_eq!(token_share(286, 292), "97,9 %");
        assert_eq!(token_share(1, 2000), "< 0,1 %");
        assert_eq!(token_share(0, 5), "0,0 %");
        assert_eq!(token_share(0, 0), "—");

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_width(410.0);
            table_header(ui, ["Modelo", "Tokens", "Costo (USD)"]);
            data_row(
                ui,
                ["gpt-6.2-sol", "29.200.000", "US$ 2,50"],
                "Modelo",
                RowKind::Model,
            );
            data_row(
                ui,
                ["codex-review", "353.700", "—"],
                "Modelo",
                RowKind::Model,
            );
        });
        output.textures_delta.clear();
        let right = |label| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.pos.x + text.galley.size().x)
                    }
                    _ => None,
                })
                .unwrap()
        };
        assert!((right("Tokens") - right("29.200.000")).abs() < 1.0);
        assert!((right("Tokens") - right("353.700")).abs() < 1.0);
        assert!((right("Costo (USD)") - right("US$ 2,50")).abs() < 1.0);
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
