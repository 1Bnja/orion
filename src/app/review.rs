//! La ventana "Ver cambios" de una pestaña con worktree: qué hizo el agente en su rama,
//! y desde ahí fusionarla o descartarla.

use super::chrome::medium;
use super::overlay::{self, Button, Kind, dim_text};
use super::{Action, Orion};
use crate::agents::{self, BranchSummary};
use crate::colors::theme;
use crate::i18n::{t, tf};
use eframe::egui::{self, FontId, RichText, Ui};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

pub(super) struct Review {
    pub(super) worktree: PathBuf,
    pub(super) branch: String,
    /// La rama del repo principal, donde se fusiona.
    pub(super) into: String,
    /// None mientras el hilo la arma.
    summary: Option<Result<BranchSummary, String>>,
    loading: Receiver<Result<BranchSummary, String>>,
    /// Ya apretó "Descartar rama…": falta que confirme.
    confirm: bool,
}

impl Review {
    /// Lee el estado de git de la pestaña. El resumen (`git diff` de la rama, lento si es grande) va
    /// en un hilo. ponytail: no se refresca solo; «Fusionar» igual mira los cambios sin commitear.
    pub(super) fn load(repo: &std::path::Path, worktree: PathBuf) -> Result<Self, String> {
        let branch = agents::current_branch(&worktree)?;
        let (tx, loading) = mpsc::channel();
        let (root, tree, name) = (repo.to_path_buf(), worktree.clone(), branch.clone());
        std::thread::spawn(move || {
            let _ = tx.send(agents::branch_summary(&root, &tree, &name));
        });
        Ok(Self {
            summary: None,
            loading,
            into: agents::current_branch(repo).unwrap_or_else(|_| "?".into()),
            worktree,
            branch,
            confirm: false,
        })
    }
}

impl Orion {
    /// Dibuja la ventana si está abierta. Devuelve la acción que se pidió desde ella.
    pub(super) fn review_window(&mut self, ctx: &egui::Context) -> Option<Action> {
        let Some(review) = self.review.as_mut() else {
            // Cerrada, la entrada vuelve a cero: la próxima vez también entra animada.
            overlay::visible(ctx, "ver cambios", false);
            return None;
        };
        let tab = self
            .tabs
            .iter()
            .position(|t| t.worktree.as_deref() == Some(review.worktree.as_path()));
        let Some(tab) = tab else {
            self.review = None; // la pestaña ya no existe
            return None;
        };
        if review.summary.is_none() {
            match review.loading.try_recv() {
                Ok(summary) => review.summary = Some(summary),
                // El hilo no tiene el contexto para avisar: se vuelve a mirar en un rato.
                Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }
        let mut action = None;
        let mut close = !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let title = tf("Cambios de {branch}", &[("branch", &review.branch)]);
        let subtitle = tf(
            "Lo que hizo el agente en su rama, para fusionarlo en {into}",
            &[("into", &review.into)],
        );
        let shown = overlay::show(ctx, "ver cambios", true, WIDTH, overlay::SHEET_TOP, |ui| {
            let top = overlay::header(ui, &title, &subtitle, t("Cerrar (Esc)"));
            close |= top.close;
            overlay::divider(ui);
            let body = |ui: &mut Ui, review: &mut Review| summary(ui, review);
            let foot = |ui: &mut Ui, review: &mut Review| footer(ui, review, tab, &mut action);
            let id = egui::Id::unique("ver cambios: cuerpo");
            overlay::body_and_footer(ui, id, overlay::SHEET_TOP, review, body, foot);
        });
        if close || shown.is_some_and(|s| s.clicked_outside) {
            self.review = None;
        }
        action
    }
}

const WIDTH: f32 = 560.0;

/// Los commits de la rama y qué archivos tocan, en monoespaciada y tenue: es salida de git.
fn summary(ui: &mut Ui, review: &Review) {
    let mono = |text: &str| RichText::new(text).monospace().size(12.0);
    let Some(loaded) = &review.summary else {
        ui.label(mono(t("Cargando…")).color(dim_text()));
        return;
    };
    match loaded {
        Err(e) => {
            ui.label(mono(e).color(theme().ansi[1]));
        }
        Ok(s) => {
            let title = if s.commits.is_empty() {
                t("La rama no tiene commits propios").to_string()
            } else if s.commits.len() == 1 {
                t("1 commit").to_string()
            } else {
                tf("{n} commits", &[("n", &s.commits.len().to_string())])
            };
            ui.label(RichText::new(title).font(medium(13.0)).color(theme().fg));
            for line in &s.commits {
                ui.label(mono(line).color(dim_text()));
            }
            if !s.stat.is_empty() {
                ui.add_space(4.0);
                ui.label(mono(&s.stat).color(dim_text()));
            }
            if s.dirty {
                ui.add_space(4.0);
                let text = t("Hay cambios sin commitear en el worktree.");
                ui.label(RichText::new(text).size(12.0).color(theme().ansi[3]));
            }
        }
    }
}

/// Fusionar o descartar (las dos cierran la ventana al terminar, ver `merge_tab`). Descartar
/// pide confirmación en el mismo pie: es lo único que no se puede deshacer.
fn footer(ui: &mut Ui, review: &mut Review, tab: usize, action: &mut Option<Action>) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(overlay::PAD, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if review.confirm {
                let warning = tf(
                    "Se borran el worktree y la rama {branch}, incluidos los cambios sin guardar. \
                     No se puede deshacer.",
                    &[("branch", &review.branch)],
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(warning)
                            .font(FontId::proportional(12.0))
                            .color(theme().ansi[1]),
                    )
                    .wrap(),
                );
                ui.add_space(10.0);
            }
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                if review.confirm {
                    if Button::new(t("Cancelar"), Kind::Ghost).show(ui).clicked() {
                        review.confirm = false;
                    }
                } else if Button::new(t("Descartar rama…"), Kind::Danger)
                    .show(ui)
                    .clicked()
                {
                    review.confirm = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if review.confirm {
                        if Button::new(t("Descartar"), Kind::Primary)
                            .show(ui)
                            .clicked()
                        {
                            *action = Some(Action::Discard(tab));
                        }
                    } else {
                        let merge = tf("Fusionar en {into}", &[("into", &review.into)]);
                        if Button::new(&merge, Kind::Primary).show(ui).clicked() {
                            *action = Some(Action::Merge(tab));
                        }
                    }
                });
            });
        });
}
