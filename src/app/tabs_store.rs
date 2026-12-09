//! Las pestañas en disco (`tabs.json`): se guardan en cuanto cambian y se reabren al iniciar Orion.
//!
//! Se escribe desde `Orion::logic`, no en `on_exit`: si Orion se cae, ese hook no corre. Cada frame
//! se arma la lista (barata: unas pocas rutas) y solo se escribe si difiere de lo último guardado.
//! Al reabrir, una pestaña de agente vuelve como terminal en su carpeta, con los datos del agente
//! (`restore_agent`) pero sin relanzarlo. Los splits de la vista no se guardan.
//!
//! Todo lleva `#[serde(default)]`: un tabs.json de otra versión de Orion se lee con lo que tenga.

use super::{Content, Orion, Tab, session::AgentStatus, sidebar::TabColor};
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

    /// Una pestaña de agente. En esta etapa vuelve como terminal en su carpeta (en su repo si el
    /// worktree se borró), con los datos del agente pero sin relanzarlo: la etapa que retoma la
    /// sesión cambia esta función.
    fn restore_agent(
        &mut self,
        ctx: &egui::Context,
        s: &SavedTab,
        lost: &mut usize,
    ) -> Option<usize> {
        let (dir, gone) = first_dir(&[s.cwd.as_deref(), s.repo.as_deref()]);
        *lost += usize::from(gone);
        let kind = (s.shell.as_deref().and_then(find_shell)).map(usable_shell);
        let i = self.new_tab_in(ctx, kind, dir.as_deref())?;
        let tab = &mut self.tabs[i];
        tab.agent = s.agent.clone();
        tab.agent_command = s.agent_command.clone();
        tab.session_id = s.session_id.clone();
        tab.repo = s.repo.clone();
        // Un worktree borrado no se conserva: la pestaña lo trataría como si existiera.
        if s.worktree.as_deref().is_some_and(Path::is_dir) {
            tab.worktree = s.worktree.clone();
            tab.branch = s.branch.clone();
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
}
