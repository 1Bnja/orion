//! El asistente en una pestaña. Cuando un comando falla no se pregunta nada todavía: a la derecha
//! del prompt aparece, tenue, «⌘I Preguntar al asistente» (Ctrl+Shift+I en Windows y Linux).
//! Con el atajo se pide la sugerencia (`crate::assistant`) y se muestra el comando en gris desde
//! el cursor, como en fish, y una tarjeta junto al prompt con la explicación entera y los
//! botones. → (o «Usar») lo escribe en la línea sin ejecutarlo; Esc (o «Descartar») la quita.
//! Con `auto_suggest` se pregunta en cada error, sin esperar al atajo.
//!
//! La explicación va en una tarjeta y no en la línea: en la línea se cortaba en el borde del panel.
//!
//! Solo se ve con la línea vacía y en el prompt que sigue al comando que falló: si ya corriste
//! otro comando, la respuesta que llegue tarde se descarta.

use super::chrome::medium;
use super::session::Session;
use crate::assistant::{AssistantSettings, Failure, Suggestion};
use crate::colors::theme;
use crate::i18n::{t, tf};
use crate::input::paste_bytes;
use crate::pty::SHELLS;
use alacritty_terminal::term::TermMode;
use eframe::egui;
use std::sync::mpsc::{Receiver, TryRecvError};

/// En qué está el asistente de una pestaña.
#[derive(Default)]
pub(super) enum Assist {
    #[default]
    Idle,
    /// Falló el comando de este bloque. Se pregunta con el atajo, o solo con `auto_suggest`
    /// (lo decide `update_assist`, que conoce la configuración).
    Failed(usize),
    /// Apretaste el atajo después de que falló este bloque: falta preguntar.
    Wanted(usize),
    /// Esperando al modelo. `prompt` es el bloque donde se va a mostrar.
    Asking {
        prompt: usize,
        rx: Receiver<Result<Suggestion, String>>,
    },
    Ready {
        prompt: usize,
        result: Result<Suggestion, String>,
    },
}

/// Códigos que no son un error para arreglar: los cortaste tú (Ctrl+C, Ctrl+Z) o se cerró la
/// tubería (`… | head`). El último es STATUS_CONTROL_C_EXIT de Windows.
const NOT_ERRORS: [i32; 4] = [130, 141, 148, 0xC000_013A_u32 as i32];

/// El atajo para preguntar, como se muestra. ⌘I en Mac, con el símbolo como en macOS y en la
/// barra lateral (⌘1); en Windows y Linux, Ctrl+I es Tab para la terminal, así que va con Shift.
pub(super) const SHORTCUT: &str = if cfg!(target_os = "macos") {
    "⌘I"
} else {
    "Ctrl+Shift+I"
};

/// Si estas teclas son el atajo del asistente.
pub(super) fn is_shortcut(key: egui::Key, modifiers: egui::Modifiers) -> bool {
    key == egui::Key::I
        && !modifiers.alt
        && if super::MAC {
            modifiers.command && !modifiers.shift
        } else {
            modifiers.ctrl && modifiers.shift
        }
}

/// Qué hay para mostrar en el prompt.
pub(super) enum View<'a> {
    /// Falló un comando y todavía no preguntaste: solo el aviso del atajo.
    Offer,
    /// Esperando al modelo.
    Thinking,
    Suggestion(&'a Suggestion),
    /// No se pudo preguntar (sin Ollama, sin clave…).
    Error(&'a str),
}

/// Lo que se apretó en la tarjeta.
enum CardAction {
    Use,
    Dismiss,
}

/// Separación entre la tarjeta y la fila del cursor.
const CARD_GAP: f32 = 6.0;
/// Ancho máximo de la tarjeta: más ancha, las líneas de la explicación se leen mal.
const CARD_WIDTH: f32 = 520.0;

impl Session {
    /// Llamar al terminar un comando con `code`: si fue un error, queda anotado para preguntar.
    pub(super) fn note_finished(&mut self, code: Option<i32>) {
        let Some(code) = code.filter(|c| *c != 0 && !NOT_ERRORS.contains(c)) else {
            return;
        };
        // En los paneles de agentes el comando es el agente: no hay nada que sugerir.
        if self.agent.is_some() || self.term.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        let Some(index) = self.blocks.list.len().checked_sub(1) else {
            return;
        };
        let block = &self.blocks.list[index];
        if block.exit_code == Some(code) && !block.command.is_empty() {
            self.assist = Assist::Failed(index);
        }
    }

    /// El atajo: pregunta por el comando que acaba de fallar. Si no hay uno, lo dice en un aviso.
    pub(super) fn ask_assist(&mut self) {
        match self.assist {
            Assist::Failed(index) => self.assist = Assist::Wanted(index),
            Assist::Idle if !self.assist_on => {
                self.toast = Some(t("Activa el asistente en Configuración → Asistente").into())
            }
            Assist::Idle => {
                self.toast = Some(t("El último comando no falló: no hay error que revisar").into())
            }
            // Ya está preguntando o mostrando la respuesta.
            Assist::Wanted(_) | Assist::Asking { .. } | Assist::Ready { .. } => {}
        }
    }

    /// Pregunta lo pendiente y recoge la respuesta. En cada frame, después de leer la salida.
    pub(super) fn update_assist(&mut self, settings: &AssistantSettings, ctx: &egui::Context) {
        self.assist_on = settings.enabled;
        if !settings.enabled {
            self.assist = Assist::Idle;
            return;
        }
        // Tras un `cls` los bloques se vacían: un índice viejo apuntaría a otro comando.
        if let Assist::Failed(index) = self.assist
            && index >= self.blocks.list.len()
        {
            self.assist = Assist::Idle;
        }
        match &self.assist {
            Assist::Failed(index) if settings.auto_suggest => {
                self.assist = Assist::Wanted(*index);
                self.update_assist(settings, ctx);
            }
            Assist::Wanted(index) => {
                let index = *index;
                let Some(block) = self.blocks.list.get(index) else {
                    self.assist = Assist::Idle;
                    return;
                };
                let failure = Failure {
                    command: block.command.clone(),
                    exit_code: block.exit_code.unwrap_or(1),
                    output: block.output_text(&self.term).unwrap_or_default(),
                    cwd: self.cwd.as_ref().map(|p| p.display().to_string()),
                    shell: SHELLS[self.kind].name,
                };
                let ctx = ctx.clone();
                let rx = crate::assistant::suggest(settings.clone(), failure, move || {
                    ctx.request_repaint()
                });
                self.assist = Assist::Asking {
                    prompt: index + 1,
                    rx,
                };
            }
            Assist::Asking { prompt, rx } => match rx.try_recv() {
                Ok(result) => {
                    self.assist = Assist::Ready {
                        prompt: *prompt,
                        result,
                    }
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.assist = Assist::Idle,
            },
            Assist::Idle | Assist::Failed(_) | Assist::Ready { .. } => {}
        }
    }

    /// Qué mostrar en el prompt ahora, si algo. Solo con la línea vacía, en el prompt que sigue
    /// al comando que falló y sin un programa de pantalla completa encima.
    pub(super) fn assist_view(&self) -> Option<View<'_>> {
        let prompt = match &self.assist {
            Assist::Asking { prompt, .. } | Assist::Ready { prompt, .. } => *prompt,
            Assist::Failed(index) | Assist::Wanted(index) => index + 1,
            Assist::Idle => return None,
        };
        if self.term.mode().contains(TermMode::ALT_SCREEN)
            || self.blocks.empty_prompt(&self.term) != Some(prompt)
        {
            return None;
        }
        Some(match &self.assist {
            Assist::Failed(_) => View::Offer,
            Assist::Ready { result: Ok(s), .. } => View::Suggestion(s),
            Assist::Ready { result: Err(e), .. } => View::Error(e),
            _ => View::Thinking,
        })
    }

    /// El comando sugerido, si hay uno a la vista: va en gris desde el cursor y → lo escribe.
    pub(super) fn ghost_command(&self) -> Option<&str> {
        match self.assist_view()? {
            View::Suggestion(s) if !s.command.is_empty() => Some(&s.command),
            _ => None,
        }
    }

    /// → o «Usar»: el comando que hay que escribir (y la sugerencia se quita).
    pub(super) fn take_assist_command(&mut self) -> Option<String> {
        let command = self.ghost_command()?.to_string();
        self.assist = Assist::Idle;
        Some(command)
    }

    /// Esc o «Descartar»: quita la tarjeta (o deja de esperar la respuesta). Devuelve si había
    /// una. El aviso del atajo no cuenta: Esc sigue siendo de la shell (el modo vi de zsh lo usa).
    pub(super) fn dismiss_assist(&mut self) -> bool {
        if matches!(self.assist_view(), None | Some(View::Offer)) {
            return false;
        }
        self.assist = Assist::Idle;
        true
    }

    /// La tarjeta del asistente, pegada a la fila del cursor (`cursor`, la celda): debajo si
    /// entra en el panel (`pane`), y si no, arriba.
    pub(super) fn draw_assist_card(&mut self, ui: &egui::Ui, cursor: egui::Rect, pane: egui::Rect) {
        let Some(view) = self.assist_view() else {
            return;
        };
        if let View::Offer = view {
            offer(ui, cursor, pane);
            return;
        }
        let id = egui::Id::unique(("asistente", self.id));
        let width = (pane.width() - 2.0 * CARD_GAP).min(CARD_WIDTH);
        // El alto se sabe después de dibujarla: se usa el del frame anterior.
        let height = ui
            .ctx()
            .memory(|m| m.area_rect(id))
            .map_or(120.0, |r| r.height());
        let below = cursor.max.y + CARD_GAP + height <= pane.max.y;
        let (pos, pivot) = if below {
            (
                egui::pos2(pane.min.x, cursor.max.y + CARD_GAP),
                egui::Align2::LEFT_TOP,
            )
        } else {
            (
                egui::pos2(pane.min.x, cursor.min.y - CARD_GAP),
                egui::Align2::LEFT_BOTTOM,
            )
        };
        let mut action = None;
        egui::Area::new(id)
            // Sobre la terminal, debajo de la paleta y los menús (que van en Foreground).
            .order(egui::Order::Middle)
            .fixed_pos(pos)
            .pivot(pivot)
            .constrain_to(pane)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(theme().sidebar())
                    .stroke(egui::Stroke::new(1.0, theme().line()))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(width - 24.0);
                        action = card_body(ui, &view);
                    });
            });
        match action {
            Some(CardAction::Use) => {
                if let Some(command) = self.take_assist_command() {
                    let bracketed = self.term.mode().contains(TermMode::BRACKETED_PASTE);
                    self.write(&paste_bytes(&command, bracketed));
                }
            }
            Some(CardAction::Dismiss) => {
                self.dismiss_assist();
            }
            None => {}
        }
    }

    /// Empezó otro comando: lo que se estuviera sugiriendo ya no viene al caso.
    pub(super) fn forget_assist(&mut self) {
        self.assist = Assist::Idle;
    }
}

/// El aviso del atajo, tenue y a la derecha de la fila del prompt (donde los temas ponen la hora
/// o la rama): se ve sin estorbar lo que escribes. Si no entra sin pisar el cursor, no va.
fn offer(ui: &egui::Ui, cursor: egui::Rect, pane: egui::Rect) {
    let font = egui::FontId::proportional(11.5);
    let color = theme().muted().gamma_multiply(0.8);
    let text = tf("{atajo}  Preguntar al asistente", &[("atajo", SHORTCUT)]);
    let galley = ui.painter().layout_no_wrap(text, font, color);
    let x = pane.max.x - galley.size().x;
    if x < cursor.max.x + 24.0 {
        return;
    }
    let y = cursor.center().y - galley.size().y / 2.0;
    ui.painter().galley(egui::pos2(x, y), galley, color);
}

/// Lo de adentro de la tarjeta: quién habla, la explicación entera, el comando y los botones.
fn card_body(ui: &mut egui::Ui, view: &View) -> Option<CardAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(t("Asistente"))
                .font(medium(12.5))
                .color(theme().accent()),
        );
        if matches!(view, View::Thinking) {
            ui.add(egui::Spinner::new().size(11.0));
        }
    });
    ui.add_space(2.0);
    let text = |text: &str, color| egui::Label::new(egui::RichText::new(text).color(color)).wrap();
    let command = match view {
        View::Offer => "", // no lleva tarjeta: lo dibuja `offer`
        View::Thinking => {
            ui.add(text(
                t("Mirando por qué falló el comando…"),
                theme().muted(),
            ));
            ""
        }
        View::Error(error) => {
            ui.add(text(
                &tf(
                    "No pude preguntarle al modelo: {error}",
                    &[("error", error)],
                ),
                theme().ansi[1],
            ));
            ""
        }
        View::Suggestion(s) => {
            if !s.explanation.is_empty() {
                ui.add(text(&s.explanation, theme().fg));
            }
            if !s.command.is_empty() {
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(theme().bg)
                    .stroke(egui::Stroke::new(1.0, theme().line()))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let command = egui::RichText::new(&s.command)
                            .monospace()
                            .color(theme().fg);
                        ui.add(egui::Label::new(command).wrap());
                    });
            }
            &s.command
        }
    };
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if !command.is_empty()
            && ui
                .button(t("Usar  →"))
                .on_hover_text(t("Lo escribe en la línea, sin ejecutarlo"))
                .clicked()
        {
            action = Some(CardAction::Use);
        }
        let close = match view {
            View::Thinking => t("Cancelar  Esc"),
            _ => t("Descartar  Esc"),
        };
        if ui.button(close).clicked() {
            action = Some(CardAction::Dismiss);
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interruptions_are_not_errors() {
        assert!(NOT_ERRORS.contains(&130)); // Ctrl+C en zsh y bash
        assert!(NOT_ERRORS.contains(&-1_073_741_510)); // Ctrl+C en Windows
        assert!(!NOT_ERRORS.contains(&1));
        assert!(!NOT_ERRORS.contains(&127)); // comando no encontrado: sí se sugiere
    }

    #[test]
    fn the_shortcut_is_cmd_i_on_mac_and_ctrl_shift_i_elsewhere() {
        use egui::{Key, Modifiers};
        // En Mac, Cmd llega con las dos marcas: la de Mac y la «command» genérica.
        let mac = Modifiers::MAC_CMD | Modifiers::COMMAND;
        let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
        let (mine, other) = if super::super::MAC {
            (mac, ctrl_shift)
        } else {
            (ctrl_shift, Modifiers::CTRL)
        };
        assert!(is_shortcut(Key::I, mine));
        assert!(!is_shortcut(Key::I, other));
        assert!(!is_shortcut(Key::J, mine));
        // Ctrl+I a secas es Tab para la terminal: nunca es el atajo.
        assert!(!is_shortcut(Key::I, Modifiers::CTRL));
    }
}
