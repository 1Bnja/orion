//! Las pestañas en disco (`tabs.json`): se guardan en cuanto cambian y se reabren al iniciar Orion.
//!
//! Se escribe desde `Orion::logic`, no en `on_exit`: si Orion se cae, ese hook no corre. Cada frame
//! se arma la lista (barata: unas pocas rutas) y solo se escribe si difiere de lo último guardado.
//! Al reabrir, una pestaña de agente que seguía corriendo retoma su sesión (`restore_agent`): lo que
//! se escribe lo decide `restore_command`. Si ya había terminado vuelve como terminal en su
//! carpeta. Una pestaña de subtarea del orquestador solo se retoma si su plan la dejó interrumpida
//! (`Link::Open`) y su worktree sigue ahí: entonces queda enlazada a esa subtarea (`relink`), para
//! que el plan no abra otra al reanudar. Los splits de la vista no se guardan.
//!
//! Todo lleva `#[serde(default)]`: un tabs.json de otra versión de Orion se lee con lo que tenga.

use super::{Content, Launched, Orion, Tab, session::AgentStatus, sidebar::TabColor};
use crate::agents::{resume_command, resume_template_for};
use crate::config::{back_up, data_file, write_atomic};
use crate::i18n::{t, tf};
use crate::pty::{SHELLS, find_shell, usable_shell};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    #[default]
    Terminal,
    Graph,
    FileGraph,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub(super) struct SavedTab {
    /// El `id` que tenía en esa sesión: solo sirve para rehacer `parent` (ver `remap_parents`).
    pub(super) id: u64,
    pub(super) kind: Kind,
    /// Dónde estaba la shell; en un Grafo o un mapa de archivos, su carpeta.
    pub(super) cwd: Option<PathBuf>,
    pub(super) repo: Option<PathBuf>,
    pub(super) worktree: Option<PathBuf>,
    pub(super) branch: Option<String>,
    /// El nombre de su shell en `pty::SHELLS` (el índice cambia entre sistemas).
    pub(super) shell: Option<String>,
    pub(super) agent: Option<String>,
    pub(super) agent_command: Option<String>,
    pub(super) session_id: Option<String>,
    /// El agente seguía vivo al guardar (la etapa que lo retoma lo usa).
    pub(super) agent_running: bool,
    /// Solo las pestañas de una subtarea del orquestador las traen (ver `restore_command`).
    pub(super) task: Option<String>,
    pub(super) model: Option<String>,
    pub(super) custom_title: Option<String>,
    pub(super) color: Option<TabColor>,
    pub(super) parent: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub(super) struct SavedTabs {
    pub(super) tabs: Vec<SavedTab>,
    /// Índice en `tabs` de la pestaña activa.
    pub(super) active: usize,
}

/// Lo que hay que guardar de las pestañas de ahora.
pub(super) fn snapshot(tabs: &[Tab], active: usize) -> SavedTabs {
    let saved = tabs
        .iter()
        .map(|tab| {
            let (kind, cwd) = match &tab.content {
                Content::Terminal(_) => (Kind::Terminal, tab.focused().and_then(|s| s.cwd.clone())),
                Content::Graph(_) => (Kind::Graph, tab.repo.clone()),
                Content::FileGraph(fg) => (Kind::FileGraph, Some(fg.root().to_path_buf())),
            };
            SavedTab {
                id: tab.id,
                kind,
                cwd,
                repo: tab.repo.clone(),
                worktree: tab.worktree.clone(),
                branch: tab.branch.clone(),
                shell: tab.focused().map(|s| SHELLS[s.kind].name.to_string()),
                agent: tab.agent.clone(),
                agent_command: tab.agent_command.clone(),
                session_id: tab.session_id.clone(),
                agent_running: matches!(
                    tab.agent_status(),
                    Some(AgentStatus::Starting | AgentStatus::Running)
                ),
                task: tab.task.clone(),
                model: tab.model.clone(),
                custom_title: tab.custom_title.clone(),
                color: tab.color,
                parent: tab.parent,
            }
        })
        .collect();
    SavedTabs {
        tabs: saved,
        active,
    }
}

/// Los padres de las pestañas que volvieron, con los ids nuevos: `(id nuevo, id nuevo del padre)`.
/// `opened` empareja el id viejo de cada pestaña reabierta con el nuevo. Un padre que no volvió
/// (o que no se guardó) deja a la hija suelta.
pub(super) fn remap_parents(saved: &[SavedTab], opened: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let new_id = |old: u64| opened.iter().find(|(o, _)| *o == old).map(|(_, n)| *n);
    saved
        .iter()
        .filter_map(|s| Some((new_id(s.id)?, new_id(s.parent?)?)))
        .collect()
}

/// Qué dice el plan del orquestador (orchestrate.json) de la rama de una pestaña.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Link {
    /// Su rama no es de ningún plan.
    None,
    /// Es de una subtarea que el plan dejó interrumpida (su agente estaba en marcha al cerrar):
    /// se retoma y se enlaza a ella.
    Open,
    /// Es de una subtarea que ya terminó o que ya no espera a su agente: nada que retomar.
    Over,
}

/// Lo que se escribe para retomar un agente al reabrir Orion; `None` = abrirlo como terminal sola.
/// `resume` es la plantilla del agente (`resume_template_for`), `link` lo que dice el plan de su
/// rama y `worktree_gone` si su worktree se borró. Una pestaña de subtarea solo se retoma si el
/// plan la espera (`Link::Open`) y su worktree existe: si no, retomarla dejaría un agente que el
/// plan no conoce, o uno en el repo en vez de en su rama.
pub(super) fn restore_command(
    saved: &SavedTab,
    resume: Option<&str>,
    link: Link,
    worktree_gone: bool,
) -> Option<String> {
    if !saved.agent_running || (is_subtask(saved, link) && (link != Link::Open || worktree_gone)) {
        return None;
    }
    let original = saved.agent_command.as_deref().filter(|c| !c.is_empty())?;
    Some(resume_command(
        resume,
        original,
        saved.session_id.as_deref(),
    ))
}

/// Si la pestaña es de una subtarea del orquestador.
fn is_subtask(saved: &SavedTab, link: Link) -> bool {
    saved.task.is_some() || saved.model.is_some() || link != Link::None
}

/// La primera carpeta que existe entre `candidates`; el `bool` dice si la primera se perdió.
fn first_dir(candidates: &[Option<&Path>]) -> (Option<PathBuf>, bool) {
    let found = candidates.iter().flatten().find(|p| p.is_dir());
    let lost = candidates
        .first()
        .copied()
        .flatten()
        .is_some_and(|p| !p.is_dir());
    (found.map(|p| p.to_path_buf()), lost)
}

impl Orion {
    /// Escribe `tabs.json` si las pestañas cambiaron desde la última vez.
    pub(super) fn save_tabs(&mut self) {
        let now = snapshot(&self.tabs, self.active);
        if now == self.tabs_saved {
            return;
        }
        if let Some(path) = data_file("tabs.json")
            && let Ok(text) = serde_json::to_string_pretty(&now)
        {
            // ponytail: si no se pudo escribir, se reintenta con el próximo cambio, no en cada frame.
            let _ = write_atomic(&path, text);
        }
        self.tabs_saved = now;
    }

    /// Reabre las pestañas de `tabs.json`. Se llama una vez, desde `Orion::new`, antes de que
    /// `logic` empiece a guardar (si no, una lista vacía pisaría el archivo).
    pub(super) fn restore_tabs(&mut self, ctx: &egui::Context) {
        let Some(path) = data_file("tabs.json") else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(saved) = serde_json::from_str::<SavedTabs>(&text) else {
            let note = match back_up(&path) {
                Some(copy) => tf(
                    "No pude leer tabs.json: quedó una copia en {copia}",
                    &[("copia", &copy.display().to_string())],
                ),
                None => t("No pude leer tabs.json: no se restauraron las pestañas").into(),
            };
            self.show_toast(note);
            return;
        };
        let mut opened = Vec::new(); // (id viejo, id nuevo)
        let mut lost = 0;
        for s in &saved.tabs {
            let index = match s.kind {
                Kind::Terminal if s.agent.is_some() => self.restore_agent(ctx, s, &mut lost),
                Kind::Terminal => self.restore_terminal(ctx, s, &mut lost),
                Kind::Graph => match s.repo.as_deref().or(s.cwd.as_deref()) {
                    Some(repo) if repo.is_dir() => {
                        self.tabs.push(Tab::graph(repo.to_path_buf()));
                        Some(self.tabs.len() - 1)
                    }
                    _ => {
                        lost += 1;
                        None
                    }
                },
                Kind::FileGraph => match s.cwd.as_deref() {
                    Some(root) if root.is_dir() => {
                        self.tabs
                            .push(Tab::file_graph(root.to_path_buf(), s.repo.clone()));
                        Some(self.tabs.len() - 1)
                    }
                    _ => {
                        lost += 1;
                        None
                    }
                },
            };
            if let Some(i) = index {
                let tab = &mut self.tabs[i];
                tab.custom_title = s.custom_title.clone();
                tab.color = s.color;
                opened.push((s.id, tab.id));
            }
        }
        for (id, parent) in remap_parents(&saved.tabs, &opened) {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                tab.parent = Some(parent);
            }
        }
        // Si la activa no volvió, queda la última que se abrió.
        let active = saved
            .tabs
            .get(saved.active)
            .and_then(|s| opened.iter().find(|(old, _)| *old == s.id))
            .and_then(|(_, new)| self.tabs.iter().position(|t| t.id == *new));
        if let Some(active) = active {
            self.active = active;
        } else if !self.tabs.is_empty() {
            self.active = self.tabs.len() - 1;
        }
        if lost > 0 {
            self.show_toast(tf(
                "No encontré la carpeta de {n} pestaña(s): se abrieron en la carpeta por defecto o se omitieron",
                &[("n", &lost.to_string())],
            ));
        }
    }

    /// Una terminal en su carpeta (en la por defecto si ya no existe: suma a `lost`).
    fn restore_terminal(
        &mut self,
        ctx: &egui::Context,
        s: &SavedTab,
        lost: &mut usize,
    ) -> Option<usize> {
        let (dir, gone) = first_dir(&[s.cwd.as_deref()]);
        *lost += usize::from(gone);
        let kind = (s.shell.as_deref().and_then(find_shell)).map(usable_shell);
        self.new_tab_in(ctx, kind, dir.as_deref())
    }

    /// Una pestaña de agente: retoma su sesión (`restore_command`) en su carpeta, o en su repo si
    /// el worktree se borró (con un aviso). Si no hay nada que retomar, vuelve como terminal sola,
    /// con los datos del agente.
    fn restore_agent(
        &mut self,
        ctx: &egui::Context,
        s: &SavedTab,
        lost: &mut usize,
    ) -> Option<usize> {
        let (dir, gone) = first_dir(&[s.cwd.as_deref(), s.repo.as_deref()]);
        let worktree_gone = s.worktree.as_deref().is_some_and(|w| !w.is_dir());
        *lost += usize::from(gone && !worktree_gone);
        let name = s.agent.as_deref().unwrap_or_default();
        let template = resume_template_for(name, &self.settings.agents);
        let link = (s.branch.as_deref()).map_or(Link::None, |b| self.orchestrate.link_of(b));
        let resumed = match restore_command(s, template.as_deref(), link, worktree_gone) {
            Some(command) => {
                if worktree_gone {
                    self.show_toast(tf(
                        "El worktree de {agente} ya no existe: se retomó en el repo",
                        &[("agente", name)],
                    ));
                }
                let launched = Launched {
                    id: s.session_id.clone(),
                    original: s.agent_command.clone(),
                };
                self.launch_agent_as(
                    ctx,
                    dir.clone(),
                    name,
                    false,
                    |_| command.clone(),
                    Some(launched),
                )
                .then_some(self.active)
            }
            None => None,
        };
        if resumed.is_none() && s.agent_running && is_subtask(s, link) {
            let title = s.task.as_deref().unwrap_or(name);
            let note = if worktree_gone {
                "El worktree de «{tarea}» ya no existe: se abrió una terminal en el repo"
            } else {
                "«{tarea}» ya terminó o su plan no la espera: se abrió una terminal sola"
            };
            self.show_toast(tf(note, &[("tarea", title)]));
        }
        let i = match resumed {
            Some(i) => i,
            None => {
                let kind = (s.shell.as_deref().and_then(find_shell)).map(usable_shell);
                self.new_tab_in(ctx, kind, dir.as_deref())?
            }
        };
        let tab = &mut self.tabs[i];
        tab.agent = s.agent.clone();
        tab.agent_command = s.agent_command.clone();
        tab.session_id = s.session_id.clone();
        tab.task = s.task.clone();
        tab.model = s.model.clone();
        tab.repo = s.repo.clone();
        // Un worktree borrado no se conserva: la pestaña lo trataría como si existiera.
        if s.worktree.as_deref().is_some_and(Path::is_dir) {
            tab.worktree = s.worktree.clone();
            tab.branch = s.branch.clone();
        }
        // Retomada, queda como el agente de su subtarea: sin esto el plan abriría otro al reanudar.
        if resumed.is_some()
            && link == Link::Open
            && let (Some(branch), Some(pane)) = (s.branch.as_deref(), tab.agent_run)
        {
            self.orchestrate.relink(branch, pane);
        }
        Some(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: u64, parent: Option<u64>) -> SavedTab {
        SavedTab {
            id,
            parent,
            ..SavedTab::default()
        }
    }

    #[test]
    fn saved_tabs_round_trip() {
        let saved = SavedTabs {
            tabs: vec![
                SavedTab {
                    id: 3,
                    kind: Kind::FileGraph,
                    cwd: Some("C:/repo".into()),
                    repo: Some("C:/repo".into()),
                    shell: Some("PowerShell".into()),
                    agent: Some("Claude Code".into()),
                    session_id: Some("abc".into()),
                    agent_running: true,
                    custom_title: Some("mi pestaña".into()),
                    color: Some(TabColor::Purple),
                    parent: Some(1),
                    ..SavedTab::default()
                },
                tab(4, None),
            ],
            active: 1,
        };
        let text = serde_json::to_string_pretty(&saved).unwrap();
        assert_eq!(serde_json::from_str::<SavedTabs>(&text).unwrap(), saved);
    }

    #[test]
    fn reads_json_with_missing_fields() {
        let saved: SavedTabs =
            serde_json::from_str(r#"{"tabs":[{"id":7,"kind":"graph"},{"cwd":"/x"}]}"#).unwrap();
        assert_eq!(saved.active, 0);
        assert_eq!(saved.tabs[0].kind, Kind::Graph);
        assert_eq!(saved.tabs[0].id, 7);
        assert_eq!(saved.tabs[1].kind, Kind::Terminal);
        assert!(!saved.tabs[1].agent_running);
        assert_eq!(
            serde_json::from_str::<SavedTabs>("{}").unwrap(),
            SavedTabs::default()
        );
    }

    #[test]
    fn remap_parents_uses_new_ids_and_drops_missing_parents() {
        let saved = [
            tab(1, None),
            tab(2, Some(1)),
            tab(3, Some(9)),
            tab(4, Some(3)),
        ];
        // La 3 no volvió: la 4 (hija de la 3) y la 3 (hija de la inexistente 9) quedan sueltas.
        let opened = [(1, 10), (2, 20), (4, 40)];
        assert_eq!(remap_parents(&saved, &opened), vec![(20, 10)]);
    }

    #[test]
    fn first_dir_falls_back_and_reports_the_loss() {
        let here = std::env::temp_dir();
        let gone = here.join("orion-no-existe-xyz");
        assert_eq!(first_dir(&[Some(&here)]), (Some(here.clone()), false));
        assert_eq!(
            first_dir(&[Some(&gone), Some(&here)]),
            (Some(here.clone()), true)
        );
        assert_eq!(first_dir(&[Some(&gone)]), (None, true));
        assert_eq!(first_dir(&[None]), (None, false));
    }

    fn running(agent: &str, command: &str, id: Option<&str>) -> SavedTab {
        SavedTab {
            agent: Some(agent.into()),
            agent_command: Some(command.into()),
            session_id: id.map(String::from),
            agent_running: true,
            ..SavedTab::default()
        }
    }

    #[test]
    fn restore_command_leaves_a_finished_agent_as_a_bare_terminal() {
        let mut s = running("Claude Code", "claude", Some("abc"));
        s.agent_running = false;
        assert_eq!(
            restore_command(&s, Some("claude --resume {id}"), Link::None, false),
            None
        );
    }

    #[test]
    fn restore_command_resumes_claude_by_id() {
        let s = running("Claude Code", "claude", Some("abc"));
        assert_eq!(
            restore_command(&s, Some("claude --resume {id}"), Link::None, false).as_deref(),
            Some("claude --resume abc")
        );
    }

    #[test]
    fn restore_command_uses_last_session_for_providers_without_an_id() {
        let s = running("Codex", "codex", None);
        assert_eq!(
            restore_command(&s, Some("codex resume --last"), Link::None, false).as_deref(),
            Some("codex resume --last")
        );
    }

    #[test]
    fn restore_command_relaunches_the_original_without_resume_support() {
        let s = running("Ollama", "ollama launch claude", None);
        assert_eq!(
            restore_command(&s, None, Link::None, false).as_deref(),
            Some("ollama launch claude")
        );
    }

    #[test]
    fn restore_command_uses_the_profile_resume_template() {
        let s = running("mi-agente", "mi-agente --id {id}", Some("xyz"));
        let template = r#"mi-agente --resume "{id}""#;
        assert_eq!(
            restore_command(&s, Some(template), Link::None, false).as_deref(),
            Some(r#"mi-agente --resume "xyz""#)
        );
    }

    #[test]
    fn restore_command_resumes_a_subtask_the_plan_left_open() {
        let mut s = running("Claude Code", "claude --session-id abc x", Some("abc"));
        s.task = Some("hacer algo".into());
        s.model = Some("Opus 5.5".into());
        let template = Some("claude --resume {id}");
        assert_eq!(
            restore_command(&s, template, Link::Open, false).as_deref(),
            Some("claude --resume abc")
        );
        // Sin worktree no hay rama donde retomarla: terminal sola.
        assert_eq!(restore_command(&s, template, Link::Open, true), None);
    }

    #[test]
    fn restore_command_leaves_a_subtask_the_plan_does_not_wait_for_as_a_terminal() {
        let mut s = running("Claude Code", "claude", Some("abc"));
        let template = Some("claude --resume {id}");
        // Terminó, o su plan ya no existe: por la rama (`Over`) o por lo que trae la pestaña.
        assert_eq!(restore_command(&s, template, Link::Over, false), None);
        s.task = Some("hacer algo".into());
        assert_eq!(restore_command(&s, template, Link::None, false), None);
        s.task = None;
        s.model = Some("Opus 5.5".into());
        assert_eq!(restore_command(&s, template, Link::None, false), None);
        // Un agente suelto no depende del worktree: se retoma en el repo.
        let loose = running("Claude Code", "claude", Some("abc"));
        assert!(restore_command(&loose, template, Link::None, true).is_some());
    }
}
