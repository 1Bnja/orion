//! Edición de topes diarios. El borrador se valida entero antes de guardar los cambios.

use super::chrome::{Icon, RADIUS, icon_image, medium};
use crate::colors::theme;
use crate::config::{DailyLimit, LimitTool};
use crate::i18n::{t, tf};
use eframe::egui::{self, RichText};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Unit {
    Tokens,
    Usd,
}

impl Unit {
    fn title(self) -> &'static str {
        match self {
            Self::Tokens => "Tokens",
            Self::Usd => "USD",
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
struct InvalidField {
    tool: LimitTool,
    unit: Unit,
}

impl InvalidField {
    fn message(&self) -> &'static str {
        match self.unit {
            Unit::Tokens => t("Escribe un número entero mayor que cero."),
            Unit::Usd => t("Escribe un importe mayor que cero, por ejemplo 2,50."),
        }
    }
}

enum Feedback {
    Saved,
    Invalid(InvalidField),
    SaveFailed(String),
}

#[derive(Clone, Default, PartialEq)]
struct Fields {
    tokens: String,
    usd: String,
}

#[derive(Default)]
pub(super) struct DailyLimitsEditor {
    source: Vec<DailyLimit>,
    initial: [Fields; 3],
    fields: [Fields; 3],
    feedback: Option<Feedback>,
    focus_invalid: bool,
}

impl DailyLimitsEditor {
    fn load(&mut self, limits: &[DailyLimit]) {
        self.source = limits.to_vec();
        self.initial = LimitTool::ALL.map(|tool| {
            limits
                .iter()
                .find(|limit| limit.tool == tool)
                .map_or_else(Fields::default, |limit| Fields {
                    tokens: limit.tokens.map_or_else(String::new, |n| n.to_string()),
                    usd: limit
                        .usd
                        .map_or_else(String::new, |n| n.to_string().replace('.', ",")),
                })
        });
        self.fields = self.initial.clone();
        self.feedback = None;
        self.focus_invalid = false;
    }

    pub(super) fn saved(&mut self, limits: &[DailyLimit]) {
        self.load(limits);
        self.feedback = Some(Feedback::Saved);
    }

    pub(super) fn save_failed(&mut self, error: String) {
        self.feedback = Some(Feedback::SaveFailed(error));
    }
}

fn parse_limits(fields: &[Fields; 3]) -> Result<Vec<DailyLimit>, InvalidField> {
    let mut limits = Vec::new();
    for (tool, field) in LimitTool::ALL.into_iter().zip(fields) {
        let tokens = field.tokens.trim();
        let tokens = if tokens.is_empty() {
            None
        } else {
            Some(
                tokens
                    .parse::<i64>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or(InvalidField {
                        tool,
                        unit: Unit::Tokens,
                    })? as u64,
            )
        };
        let usd = field.usd.trim();
        let usd = if usd.is_empty() {
            None
        } else {
            Some(
                usd.replace(',', ".")
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && *n > 0.0)
                    .ok_or(InvalidField {
                        tool,
                        unit: Unit::Usd,
                    })?,
            )
        };
        if tokens.is_some() || usd.is_some() {
            limits.push(DailyLimit { tool, tokens, usd });
        }
    }
    Ok(limits)
}

pub(super) fn section(
    ui: &mut egui::Ui,
    limits: &mut Vec<DailyLimit>,
    editor: &mut DailyLimitsEditor,
) {
    if editor.source != *limits {
        editor.load(limits);
    }
    ui.add_space(8.0);
    ui.scope(|ui| {
        ui.set_width(ui.available_width().min(520.0));
        ui.label(RichText::new(t("Topes diarios")).font(medium(15.0)));
        ui.colored_label(theme().secondary(), t("Cada campo fija un máximo diario. Déjalo vacío para que ese consumo quede sin tope."));
        ui.colored_label(theme().secondary(), t("Tokens acepta un entero como 1000000. USD acepta un importe como 5,50."));
        ui.colored_label(theme().secondary(), t("El total suma ambas herramientas. Orion avisa al usar el 80 % y el 100 % de cada tope. Los agentes pueden seguir trabajando."));
        ui.add_space(12.0);

        let mut edited = false;
        let mut submit = false;
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, theme().frame_line()))
            .corner_radius(RADIUS)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                let table = ui.available_width() >= 360.0;
                if table {
                    ui.columns(3, |cols| {
                        cols[0].weak(t("Alcance"));
                        cols[1].weak(Unit::Tokens.title());
                        cols[2].weak(Unit::Usd.title());
                    });
                }
                for (i, (tool, fields)) in LimitTool::ALL.into_iter().zip(&mut editor.fields).enumerate() {
                    if table || i > 0 {
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(5.0);
                    }
                    let mut draw_inputs = |token_ui: &mut egui::Ui, usd_ui: &mut egui::Ui| {
                        for (ui, unit, value) in [
                            (token_ui, Unit::Tokens, &mut fields.tokens),
                            (usd_ui, Unit::Usd, &mut fields.usd),
                        ] {
                            let response = limit_input(ui, tool, unit, value, !table, &editor.feedback, editor.focus_invalid);
                            edited |= response.changed();
                            submit |= response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        }
                    };
                    if table {
                        ui.columns(3, |cols| {
                            let [scope, token, usd] = cols else { unreachable!() };
                            scope.add_space(6.0);
                            scope.label(RichText::new(tool.title()).font(medium(13.0)));
                            draw_inputs(token, usd);
                        });
                    } else {
                        ui.label(RichText::new(tool.title()).font(medium(13.0)));
                        ui.add_space(4.0);
                        ui.columns(2, |cols| {
                            let [token, usd] = cols else { unreachable!() };
                            draw_inputs(token, usd);
                        });
                    }
                }
            });
        editor.focus_invalid = false;
        if edited {
            editor.feedback = None;
        }
        ui.add_space(8.0);
        ui.colored_label(theme().secondary(), t("El costo en USD se estima con los precios disponibles."));
        ui.add_space(12.0);

        let dirty = editor.initial != editor.fields;
        ui.horizontal_wrapped(|ui| {
            let save = egui::Button::image_and_text(icon_image(ui, Icon::Check), t("Guardar topes"))
                .min_size(egui::vec2(0.0, 29.0))
                .fill(theme().hover())
                .stroke(egui::Stroke::new(1.0, theme().frame_line()));
            let clicked = ui.add_enabled(dirty, save).clicked();
            if dirty && (clicked || submit) {
                match parse_limits(&editor.fields) {
                    Ok(new) if new == *limits => editor.saved(limits),
                    Ok(new) => *limits = new,
                    Err(field) => {
                        editor.feedback = Some(Feedback::Invalid(field));
                        editor.focus_invalid = true;
                        ui.request_repaint();
                    }
                }
            }
            if dirty && ui.button(t("Deshacer cambios")).clicked() {
                editor.load(limits);
            }
        });

        match &editor.feedback {
            Some(Feedback::Saved) => { ui.label(t("Topes guardados.")); }
            Some(Feedback::SaveFailed(error)) => {
                ui.colored_label(ui.visuals().error_fg_color, tf("No se pudieron guardar los topes ({error}).", &[("error", error)]));
            }
            _ => {}
        }
    });
}

fn limit_input(
    ui: &mut egui::Ui,
    tool: LimitTool,
    unit: Unit,
    value: &mut String,
    show_label: bool,
    feedback: &Option<Feedback>,
    focus_invalid: bool,
) -> egui::Response {
    let label = show_label.then(|| ui.weak(unit.title()));
    let error = match feedback {
        Some(Feedback::Invalid(field)) if field.tool == tool && field.unit == unit => Some(field),
        _ => None,
    };
    let mut response = ui.add_sized(
        [ui.available_width(), 29.0],
        egui::TextEdit::singleline(value)
            .id_salt((tool, unit.title()))
            .hint_text(t("Sin tope"))
            .align(egui::Align2::CENTER_CENTER)
            .margin(egui::Margin::symmetric(8, 6)),
    );
    if let Some(label) = label {
        response = response.labelled_by(label.id);
    }
    let label = format!("{} · {}", tool.title(), unit.title());
    response.widget_info(|| {
        let mut info =
            egui::WidgetInfo::text_edit(true, value.as_str(), value.as_str(), t("Sin tope"));
        info.label = Some(label.clone());
        info
    });
    if let Some(error) = error {
        let color = ui.visuals().error_fg_color;
        ui.painter().rect_stroke(
            response.rect,
            RADIUS,
            egui::Stroke::new(1.0, color),
            egui::StrokeKind::Inside,
        );
        let help = ui.colored_label(color, error.message());
        response = response.labelled_by(help.id);
        if focus_invalid {
            response.request_focus();
            response.scroll_to_me(Some(egui::Align::Center));
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_indicador_sin_tope_esta_centrado() {
        let mut field = String::new();
        let mut rect = egui::Rect::NOTHING;
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            ui.set_width(180.0);
            rect = limit_input(
                ui,
                LimitTool::Total,
                Unit::Tokens,
                &mut field,
                false,
                &None,
                false,
            )
            .rect;
        });
        output.textures_delta.clear();
        let center = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Sin tope" => {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                _ => None,
            })
            .unwrap();
        assert!((center.x - rect.center().x).abs() <= 1.0);
        assert!((center.y - rect.center().y).abs() <= 1.0);
    }

    #[test]
    fn el_formulario_cabe_en_columnas_angostas() {
        for width in [160.0, 290.0, 520.0] {
            let mut limits = Vec::new();
            let mut editor = DailyLimitsEditor::default();
            let mut actual = 0.0;
            let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 800.0));
                let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                section(&mut panel, &mut limits, &mut editor);
                actual = panel.min_rect().width();
            });
            output.textures_delta.clear();
            assert!(
                actual <= width + 1.0,
                "el contenido usó {actual} de {width} pt"
            );
        }
    }

    #[test]
    fn guardar_valida_todo_el_formulario_antes_de_aplicar() {
        let mut limits = Vec::new();
        let mut editor = DailyLimitsEditor::default();
        editor.fields[0].usd = "2,50".into();
        editor.fields[2].tokens = "-1".into();
        let context = egui::Context::default();
        let mut frame = |events| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| section(ui, &mut limits, &mut editor));
            output.textures_delta.clear();
            output.shapes
        };
        let shapes = frame(Vec::new());
        let save = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Guardar topes" => {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                _ => None,
            })
            .unwrap();
        let click = |pressed| egui::Event::PointerButton {
            pos: save,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(save), click(true)]);
        frame(vec![click(false)]);
        let feedback = frame(Vec::new());
        assert!(limits.is_empty());
        assert!(matches!(
            editor.feedback,
            Some(Feedback::Invalid(InvalidField {
                tool: LimitTool::Codex,
                unit: Unit::Tokens
            }))
        ));
        assert!(feedback.iter().any(|shape| matches!(
            &shape.shape, egui::Shape::Text(text) if text.galley.text() == "Escribe un número entero mayor que cero."
        )));
    }

    #[test]
    fn edits_limits_with_local_decimal_and_removes_empty_rows() {
        let mut editor = DailyLimitsEditor::default();
        editor.load(&[DailyLimit {
            tool: LimitTool::Codex,
            tokens: Some(42),
            usd: Some(2.5),
        }]);
        assert_eq!(editor.fields[2].usd, "2,5");
        editor.fields[2] = Fields::default();
        editor.fields[0].usd = " 3,75 ".into();
        editor.fields[1].tokens = "1200000".into();
        let limits = parse_limits(&editor.fields).unwrap();
        assert_eq!(limits.len(), 2);
        assert_eq!(limits[0].usd, Some(3.75));
        assert_eq!(limits[1].tokens, Some(1_200_000));
        assert_eq!(limits[1].tool, LimitTool::Claude);

        editor.fields[1].tokens = "9223372036854775808".into();
        assert_eq!(
            parse_limits(&editor.fields).unwrap_err(),
            InvalidField {
                tool: LimitTool::Claude,
                unit: Unit::Tokens
            }
        );
        editor.fields[1].tokens.clear();
        editor.fields[2].usd = "NaN".into();
        assert_eq!(
            parse_limits(&editor.fields).unwrap_err(),
            InvalidField {
                tool: LimitTool::Codex,
                unit: Unit::Usd
            }
        );
    }
}
