//! Volver a abrir las pestañas al abrir Orion, también después de un cierre inesperado.
//!
//! Qué se guarda: `session.json`, al lado de config.toml, con las terminales: su carpeta, repo,
//! worktree, rama, nombre, color, de quién cuelga y el agente con su comando. No su contenido:
//! cada terminal vuelve con una shell nueva en su carpeta (guardar el historial costaría MB por
//! pestaña y leerlo en el hilo de la ventana).
//!
//! Cuándo: como mucho una vez por segundo `logic` arma la lista (unas pocas structs) y, si cambió,
//! se la pasa a un hilo que la escribe tras medio segundo sin cambios, entera o nada
//! (`write_atomic`). Así sobrevive a un crash, que nunca llega a `on_exit`, y la ventana no toca
//! el disco.
//!
//! Los agentes no se relanzan solos: al mirar su pestaña aparece una tarjeta para retomar la
//! conversación (Claude Code, con el `--session-id` que Orion le dio al lanzarlo; ver
//! `agents::with_session_id`) o empezar de cero.
//!
//! Si Orion se cae mientras restaura, la vez siguiente abre vacío: antes de restaurar,
//! `session.json` pasa a `session.restoring.json`, que se borra cuando Orion lleva unos segundos
//! en pie.
//! ponytail: los splits de la vista y las pestañas Grafo y Mapa no se guardan; vuelven como
//! pestañas sueltas (o no vuelven, el Grafo y el Mapa se abren en un clic).

use super::session::AgentWatch;
use super::sidebar::TabColor;
use super::Orion;
use super::chrome::medium;
use crate::colors::theme;
use crate::i18n::{t, tf};
use crate::pty::{SHELLS, find_shell, usable_shell};
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const VERSION: u32 = 1;
/// Cada cuánto se compara la lista con la última guardada.
const CHECK_EVERY: Duration = Duration::from_secs(1);
/// Una ráfaga de cambios (varios `cd`, abrir un proyecto con agentes) es una sola escritura.
const QUIET: Duration = Duration::from_millis(500);
/// Con Orion en pie este rato, la restauración salió bien (ver `GUARD`).
const SURVIVED: Duration = Duration::from_secs(5);

const FILE: &str = "session.json";
const GUARD: &str = "session.restoring.json";
const FAILED: &str = "session.failed.json";

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
pub(super) struct SessionFile {
    version: u32,
    /// Índice en `tabs` de la pestaña activa.
    active: Option<usize>,
    tabs: Vec<SavedTab>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
struct SavedTab {
    /// `ShellKind::name`.
    shell: String,
    cwd: Option<PathBuf>,
    repo: Option<PathBuf>,
    worktree: Option<PathBuf>,
    branch: Option<String>,
    /// Índice en `tabs` de la pestaña de la que cuelga.
    parent: Option<usize>,
    title: Option<String>,
    /// El nombre de la variante de `TabColor` (`Red`, `Blue`…).
    color: Option<String>,
    agent: Option<String>,
    agent_command: Option<String>,
    task: Option<String>,
    model: Option<String>,
}

/// Qué se puede retomar en una pestaña de agente restaurada.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Resume {
    /// La conversación de Claude Code con ese id.
    Id(String),
    /// La última conversación de Claude Code en la carpeta (lanzado sin id, como los del orquestador).
    Last,
    /// Nada: otro agente, el worktree ya no está, o la conversación no llegó a guardarse.
    No,
}

/// La tarjeta que espera respuesta en una pestaña de agente restaurada.
pub(super) struct Pending {
    resume: Resume,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Choice {
    Resume,
    Fresh,
    /// Solo la terminal: la pestaña deja de ser de agente.
    Dismiss,
}

/// Guarda `session.json` desde un hilo propio.
pub(super) struct Saver {
    tx: Option<Sender<SessionFile>>,
    writer: Option<JoinHandle<()>>,
    last: Option<SessionFile>,
    checked: Option<Instant>,
    /// Desde cuándo está en pie la restauración, mientras exista `GUARD`.
    restored: Option<Instant>,
}

impl Saver {
    pub(super) fn new() -> Self {
        // Los tests no tienen archivo (`data_file`): ni hilo ni nada que pisar.
        let (tx, writer) = match crate::config::data_file(FILE) {
            Some(path) => {
                let (tx, rx) = mpsc::channel::<SessionFile>();
                let writer = std::thread::spawn(move || {
                    while let Ok(mut file) = rx.recv() {
                        loop {
                            match rx.recv_timeout(QUIET) {
                                Ok(newer) => file = newer,
                                Err(RecvTimeoutError::Timeout) => break,
                                Err(RecvTimeoutError::Disconnected) => {
                                    write(&path, &file);
                                    return;
                                }
                            }
                        }
                        write(&path, &file);
                    }
                });
                (Some(tx), Some(writer))
            }
            None => (None, None),
        };
        Self {
            tx,
            writer,
            last: None,
            checked: None,
            restored: None,
        }
    }
}

fn write(path: &std::path::Path, file: &SessionFile) {
    // ponytail: si no se puede escribir, las pestañas solo no vuelven; no vale un aviso.
    if let Ok(text) = serde_json::to_string_pretty(file) {
        let _ = crate::config::write_atomic(path, text);
    }
}

/// Lee `session.json` pestaña por pestaña: una que no se entiende (de otra versión) no tira a
/// las demás. None si el archivo entero no sirve.
fn parse(text: &str) -> Option<SessionFile> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    if value.get("version")?.as_u64()? != u64::from(VERSION) {
        return None;
    }
    let active = value.get("active").and_then(|a| a.as_u64()).map(|a| a as usize);
    let tabs = (value.get("tabs")?.as_array()?.iter())
        .map(|tab| serde_json::from_value(tab.clone()).ok())
        .collect::<Vec<Option<SavedTab>>>();
    // Una que no se entendió queda vacía (sin carpeta ni agente): así los índices de `parent`
    // y `active` siguen apuntando bien; `restore_session` la salta.
    let tabs = (tabs.into_iter())
        .map(|tab| tab.unwrap_or_else(|| SavedTab {
            shell: String::from("?"),
            ..SavedTab::default()
        }))
        .collect();
    Some(SessionFile {
        version: VERSION,
        active,
        tabs,
    })
}

fn color_name(color: TabColor) -> String {
    format!("{color:?}")
}

fn color_named(name: &str) -> Option<TabColor> {
    TabColor::ALL.into_iter().find(|c| color_name(*c) == name)
}

/// Qué se podrá retomar en una pestaña que abría `command`. `same_folder`: vuelve a la carpeta
/// donde corría (Claude Code busca sus conversaciones por carpeta).
fn resume_for(command: &str, same_folder: bool) -> Resume {
    if !crate::agents::is_claude(command) || !same_folder {
        return Resume::No;
    }
    match crate::agents::session_id_of(command) {
        Some(id) if crate::agents::claude_session_saved(id) => Resume::Id(id.to_string()),
        Some(_) => Resume::No, // no le escribiste nada: no hay conversación
        None => Resume::Last,
    }
}

impl Orion {
    /// Las terminales abiertas, como se guardan.
    pub(super) fn session_snapshot(&self) -> SessionFile {
        let terminals: Vec<usize> = (0..self.tabs.len())
            .filter(|&i| self.tabs[i].is_terminal())
            .collect();
        let tabs = (terminals.iter())
            .map(|&i| {
                let tab = &self.tabs[i];
                let session = tab.focused();
                SavedTab {
                    shell: session.map_or_else(String::new, |s| SHELLS[s.kind].name.to_string()),
                    cwd: session.and_then(|s| s.cwd.clone()),
                    repo: tab.repo.clone(),
                    worktree: tab.worktree.clone(),
                    branch: tab.branch.clone(),
                    parent: (tab.parent)
                        .and_then(|p| terminals.iter().position(|&j| self.tabs[j].id == p)),
                    title: tab.custom_title.clone(),
                    color: tab.color.map(color_name),
                    agent: tab.agent.clone(),
                    agent_command: tab.agent_command.clone(),
                    task: tab.task.clone(),
                    model: tab.model.clone(),
                }
            })
            .collect();
        SessionFile {
            version: VERSION,
            active: terminals.iter().position(|&i| i == self.active),
            tabs,
        }
    }

    /// En cada frame: si cambiaron las pestañas, al hilo que escribe. Compara como mucho una vez
    /// por segundo; si un cambio cae entre medio, pide un frame para no perderlo.
    pub(super) fn save_session(&mut self, ctx: &egui::Context) {
        if let Some(since) = self.session.restored
            && since.elapsed() >= SURVIVED
        {
            if let Some(guard) = crate::config::data_file(GUARD) {
                let _ = std::fs::remove_file(guard);
            }
            self.session.restored = None;
        }
        if let Some(checked) = self.session.checked
            && checked.elapsed() < CHECK_EVERY
        {
            ctx.request_repaint_after(CHECK_EVERY - checked.elapsed());
            return;
        }
        self.session.checked = Some(Instant::now());
        let snapshot = self.session_snapshot();
        if self.session.last.as_ref() == Some(&snapshot) {
            return;
        }
        if let Some(tx) = &self.session.tx {
            let _ = tx.send(snapshot.clone());
        }
        self.session.last = Some(snapshot);
    }

    /// Al salir: lo último, y se espera al hilo (escribe enseguida al ver que no vendrá más).
    pub(super) fn flush_session(&mut self) {
        let snapshot = self.session_snapshot();
        if let Some(tx) = self.session.tx.take() {
            let _ = tx.send(snapshot);
        }
        if let Some(writer) = self.session.writer.take() {
            let _ = writer.join();
        }
        // Salir no es caerse al restaurar.
        if self.session.restored.take().is_some()
            && let Some(guard) = crate::config::data_file(GUARD)
        {
            let _ = std::fs::remove_file(guard);
        }
    }

    /// Al abrir: las pestañas de la vez anterior, si las hay.
    pub(super) fn restore_session(&mut self, ctx: &egui::Context) {
        let (Some(path), Some(guard)) = (
            crate::config::data_file(FILE),
            crate::config::data_file(GUARD),
        ) else {
            return;
        };
        if guard.exists() {
            // La vez anterior Orion se cayó restaurándolas: no se repite. Queda la copia.
            if let Some(failed) = crate::config::data_file(FAILED) {
                let _ = std::fs::rename(&guard, failed);
            }
            self.show_toast(t(
                "Orion se cerró al restaurar las pestañas la vez anterior: esta vez abre sin ellas",
            ));
            return;
        }
        let Some(saved) = std::fs::read_to_string(&path).ok().and_then(|t| parse(&t)) else {
            return;
        };
        if saved.tabs.is_empty() || std::fs::rename(&path, &guard).is_err() {
            return;
        }
        self.session.restored = Some(Instant::now());
        let lost = self.reopen(ctx, &saved);
        if lost > 0 {
            self.show_toast(tf(
                "{n} pestañas no volvieron: su carpeta ya no existe",
                &[("n", &lost.to_string())],
            ));
        }
    }

    /// Abre las pestañas de `saved`. Devuelve cuántas no pudieron volver.
    fn reopen(&mut self, ctx: &egui::Context, saved: &SessionFile) -> usize {
        let mut lost = 0;
        let mut ids: Vec<Option<u64>> = Vec::new();
        for tab in &saved.tabs {
            ids.push(None);
            if tab.shell == "?" {
                lost += 1;
                continue;
            }
            let worktree = tab.worktree.clone().filter(|w| w.is_dir());
            let repo = tab.repo.clone().filter(|r| r.is_dir());
            let cwd = (tab.cwd.clone().filter(|d| d.is_dir()))
                .or_else(|| worktree.clone())
                .or_else(|| repo.clone());
            // Tenía carpeta y ya no existe ninguna de las suyas: abrirla en el home confundiría.
            let had_folder = tab.cwd.is_some() || tab.worktree.is_some() || tab.repo.is_some();
            if had_folder && cwd.is_none() {
                lost += 1;
                continue;
            }
            let kind = find_shell(&tab.shell).map(usable_shell);
            let Some(i) = self.new_tab_in(ctx, kind, cwd.as_deref()) else {
                lost += 1;
                continue;
            };
            let same_folder = tab.worktree.is_none() || worktree.is_some();
            let new = &mut self.tabs[i];
            new.repo = repo;
            new.branch = tab.branch.clone().filter(|_| worktree.is_some());
            new.worktree = worktree;
            new.custom_title = tab.title.clone();
            new.color = tab.color.as_deref().and_then(color_named);
            new.task = tab.task.clone();
            new.model = tab.model.clone();
            if let Some(command) = tab.agent_command.clone().filter(|c| !c.is_empty()) {
                new.restore = Some(Pending {
                    resume: resume_for(&command, same_folder),
                });
                new.agent = tab.agent.clone();
                new.agent_command = Some(command);
            }
            if let Some(last) = ids.last_mut() {
                *last = Some(new.id);
            }
        }
        for (tab, id) in saved.tabs.iter().zip(&ids) {
            let parent = tab.parent.and_then(|p| *ids.get(p)?);
            if let (Some(id), Some(parent)) = (id, parent)
                && let Some(new) = self.tabs.iter_mut().find(|t| t.id == *id)
            {
                new.parent = Some(parent);
            }
        }
        let active = saved.active.and_then(|a| *ids.get(a)?);
        if let Some(i) = active.and_then(|id| self.tabs.iter().position(|t| t.id == id)) {
            self.active = i;
        }
        lost
    }

    /// La tarjeta de la pestaña `id` (una de agente restaurada), centrada en su terminal.
    pub(super) fn restore_card(&self, ui: &egui::Ui, id: u64, rect: egui::Rect) -> Option<Choice> {
        let tab = self.tabs.iter().find(|t| t.id == id)?;
        let pending = tab.restore.as_ref()?;
        // Siempre lo trae: `reopen` copia el nombre junto con el comando.
        let agent = tab.agent.as_deref().unwrap_or_default();
        let width = (rect.width() - 32.0).min(440.0);
        let mut choice = None;
        egui::Area::new(egui::Id::new(("restaurar", id)))
            // Sobre la terminal, debajo de la paleta y los menús (que van en Foreground).
            .order(egui::Order::Middle)
            .fixed_pos(rect.center())
            .pivot(egui::Align2::CENTER_CENTER)
            .constrain_to(rect)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(theme().sidebar())
                    .stroke(egui::Stroke::new(1.0, theme().line()))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(width - 28.0);
                        choice = card_body(ui, agent, &pending.resume);
                    });
            });
        choice
    }

    /// Lo que se eligió en la tarjeta de la pestaña `id`.
    pub(super) fn apply_restore(&mut self, id: u64, choice: Choice) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        let Some(pending) = tab.restore.take() else {
            return;
        };
        let Some(original) = tab.agent_command.clone() else {
            return;
        };
        let (typed, stored) = match (choice, &pending.resume) {
            (Choice::Dismiss, _) => {
                tab.agent = None;
                tab.agent_command = None;
                return;
            }
            // Se guarda el comando de siempre: si Orion se vuelve a cerrar, se retoma la misma.
            (Choice::Resume, Resume::Id(id)) => {
                (crate::agents::resume_command(&original, Some(id)), original)
            }
            (Choice::Resume, Resume::Last) => {
                (crate::agents::resume_command(&original, None), original)
            }
            (Choice::Resume, Resume::No) => return,
            (Choice::Fresh, _) => {
                let fresh = crate::agents::without_session_id(&original);
                let command = crate::agents::with_session_id(&fresh);
                (command.clone(), command)
            }
        };
        let pane = tab.focus;
        let Some(session) = tab.focused_mut() else {
            return;
        };
        let shell = &SHELLS[session.kind];
        session.write(crate::agents::launch_input(shell, None, &typed).as_bytes());
        session.agent = Some(AgentWatch::new(0));
        tab.agent_command = Some(stored);
        tab.started = Some(Instant::now());
        tab.agent_run = Some(pane);
        tab.agent_notified = false;
    }
}

/// Lo de adentro de la tarjeta: qué había, qué cuesta retomar y los botones.
fn card_body(ui: &mut egui::Ui, agent: &str, resume: &Resume) -> Option<Choice> {
    let mut choice = None;
    ui.label(
        egui::RichText::new(tf(
            "{agente} estaba trabajando en esta pestaña",
            &[("agente", agent)],
        ))
        .font(medium(13.0))
        .color(theme().accent()),
    );
    ui.add_space(4.0);
    let text = |text: &str, color| egui::Label::new(egui::RichText::new(text).color(color)).wrap();
    let what = match resume {
        Resume::Id(_) => t("Puedes retomar la conversación donde quedó o empezar de cero."),
        Resume::Last => {
            t("Puedes retomar la última conversación de esta carpeta o empezar de cero.")
        }
        Resume::No => t("Esta conversación no se puede retomar desde Orion: puedes empezar de cero."),
    };
    ui.add(text(what, theme().fg));
    let can_resume = *resume != Resume::No;
    if can_resume {
        ui.add_space(6.0);
        ui.add(text(
            t("Retomar no gasta nada hasta tu primer mensaje. Con ese mensaje el modelo vuelve a leer toda la conversación, así que si era larga cuesta bastante más que uno normal."),
            theme().muted(),
        ));
    }
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        if can_resume && ui.button(t("Retomar la conversación")).clicked() {
            choice = Some(Choice::Resume);
        }
        if ui
            .button(t("Empezar de cero"))
            .on_hover_text(t("Lanza el agente de nuevo, con una conversación vacía"))
            .clicked()
        {
            choice = Some(Choice::Fresh);
        }
        if ui.button(t("Solo la terminal")).clicked() {
            choice = Some(Choice::Dismiss);
        }
    });
    choice
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_round_trips_and_a_bad_tab_keeps_the_rest() {
        let file = SessionFile {
            version: VERSION,
            active: Some(1),
            tabs: vec![
                SavedTab {
                    shell: "PowerShell".into(),
                    cwd: Some(PathBuf::from("/repo")),
                    color: Some(color_name(TabColor::Blue)),
                    ..SavedTab::default()
                },
                SavedTab {
                    shell: "PowerShell".into(),
                    parent: Some(0),
                    agent_command: Some("claude --session-id x".into()),
                    ..SavedTab::default()
                },
            ],
        };
        let text = serde_json::to_string(&file).unwrap();
        assert_eq!(parse(&text), Some(file.clone()));
        assert_eq!(color_named("Blue"), Some(TabColor::Blue));
        assert_eq!(color_named("Fucsia"), None);

        // La primera no se entiende: queda marcada y la segunda sigue en su lugar.
        let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
        value["tabs"][0]["cwd"] = serde_json::json!(42);
        let read = parse(&value.to_string()).unwrap();
        assert_eq!(read.tabs[0].shell, "?");
        assert_eq!(read.tabs[1], file.tabs[1]);

        // Otra versión: no se lee.
        value["version"] = serde_json::json!(99);
        assert_eq!(parse(&value.to_string()), None);
        assert_eq!(parse("no es json"), None);
    }

    #[test]
    fn only_claude_in_its_own_folder_can_be_resumed() {
        assert_eq!(resume_for("claude \"haz la tarea\"", true), Resume::Last);
        assert_eq!(resume_for("claude", false), Resume::No);
        assert_eq!(resume_for("codex", true), Resume::No);
        // Con id pero sin conversación guardada (nunca le escribiste): nada que retomar.
        let id = "00000000-0000-4000-8000-000000000000";
        assert_eq!(resume_for(&format!("claude --session-id {id}"), true), Resume::No);
    }
}
