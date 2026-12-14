//! «Limpiar» un plan terminado: cierra las pestañas de sus agentes, borra sus worktrees y las
//! ramas ya integradas, y olvida el plan. Nunca borra cambios sin commitear ni trabajo sin fusionar.
//! Congelaba la ventana por dos esperas, ambas en su hilo: `kill_shells` (hasta 1 s por shell) y
//! `git worktree remove` (en Windows borra carpetas enormes, como `target/` o `node_modules/`).
//! Ahora las pestañas se sacan en el hilo de la ventana (es instantáneo), y matar las shells y
//! borrar worktrees y ramas va a un hilo aparte que avisa por un canal (`poll_cleanup`, una vez
//! por frame); mientras tanto la pestaña del orquestador muestra «Limpiando…» y no deja lanzar otra limpieza.
//! ponytail: calcular qué se limpia (`ask_clean_plan`) sigue en el hilo de la ventana: son unos
//! pocos `git` cortos por rama; con planes enormes (o un `git status` lento) convendría moverlo
//! también, con la confirmación esperando un «calculando…».

use super::super::{Dying, Orion, kill_shells, same_path_key};
use super::Orchestrate;
use crate::agents;
use crate::i18n::{t, tf};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, TryRecvError};

/// La rama de una subtarea y, si sigue ahí, su worktree.
struct Item {
    branch: String,
    worktree: Option<PathBuf>,
    dirty: bool,
    integrated: bool,
}

/// Lo que haría «Limpiar», calculado antes de tocar nada.
pub(super) struct Cleanup {
    /// La rama actual del repo.
    into: String,
    tabs: usize,
    items: Vec<Item>,
}

/// "1 rama", "2 ramas".
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Cleanup {
    /// El texto de la confirmación.
    pub(super) fn summary(&self) -> String {
        let n = |f: fn(&Item) -> bool| self.items.iter().filter(|i| f(i)).count();
        let worktrees = n(|i| i.worktree.is_some() && !i.dirty);
        let dirty = n(|i| i.dirty);
        let merged = n(|i| !i.dirty && i.integrated);
        let unmerged = n(|i| !i.dirty && !i.integrated);
        let mut text = tf(
            "{accion} {tabs} y {borrado} {wt}",
            &[
                (
                    "accion",
                    if self.tabs == 1 {
                        t("Se cierra")
                    } else {
                        t("Se cierran")
                    },
                ),
                ("tabs", &count(self.tabs, t("pestaña"), t("pestañas"))),
                (
                    "borrado",
                    if worktrees == 1 {
                        t("se borra")
                    } else {
                        t("se borran")
                    },
                ),
                ("wt", &count(worktrees, t("worktree"), t("worktrees"))),
            ],
        );
        let mut branches = Vec::new();
        if merged > 0 {
            let (are, go) = match merged {
                1 => (t("está"), t("y se borra")),
                _ => (t("están"), t("y se borran")),
            };
            let what = count(merged, t("rama"), t("ramas"));
            branches.push(tf(
                "{cuantas} ya {estan} en {rama} {borran}",
                &[
                    ("cuantas", &what),
                    ("estan", are),
                    ("rama", &self.into),
                    ("borran", go),
                ],
            ));
        }
        if unmerged > 0 {
            let (keep, has) = match unmerged {
                1 => (t("se conserva"), t("tiene")),
                _ => (t("se conservan"), t("tienen")),
            };
            let what = count(unmerged, t("rama"), t("ramas"));
            branches.push(tf(
                "{cuantas} {conservan} porque {tienen} trabajo sin fusionar",
                &[("cuantas", &what), ("conservan", keep), ("tienen", has)],
            ));
        }
        if !branches.is_empty() {
            text += &format!("; {}", branches.join(", "));
        }
        if dirty > 0 {
            let (stay, has) = match dirty {
                1 => (t("se deja"), t("tiene")),
                _ => (t("se dejan"), t("tienen")),
            };
            let what = count(dirty, t("worktree"), t("worktrees"));
            text += &tf(
                "; {cuantas} {dejan} (con su rama) porque {tienen} cambios sin commitear",
                &[("cuantas", &what), ("dejan", stay), ("tienen", has)],
            );
        }
        text + t(". El plan deja de seguirse.")
    }
}

impl Orion {
    /// Las pestañas abiertas en alguno de esos worktrees, de la última a la primera.
    fn tabs_in(&self, items: &[Item]) -> Vec<usize> {
        let keys: Vec<String> = (items.iter())
            .filter_map(|i| i.worktree.as_deref().map(same_path_key))
            .collect();
        let mine = |i: &usize| {
            let worktree = self.tabs[*i].worktree.as_deref();
            worktree.is_some_and(|w| keys.contains(&same_path_key(w)))
        };
        (0..self.tabs.len()).rev().filter(mine).collect()
    }

    /// Calcula lo que haría «Limpiar» con el plan del proyecto `k` y lo deja a la espera de
    /// confirmación.
    pub(super) fn ask_clean_plan(&mut self, k: usize) {
        let Some(o) = self.orchestrate.list.get(k) else {
            return;
        };
        let worktrees = agents::orion_worktrees(&o.dir);
        let items: Vec<Item> = (o.plan.iter())
            .filter_map(|(_, run)| run.branch())
            .map(|branch| {
                let found = worktrees.iter().find(|(_, b)| b == branch);
                let worktree = found.map(|(path, _)| path.clone());
                Item {
                    branch: branch.to_string(),
                    dirty: worktree.as_deref().is_some_and(agents::is_dirty),
                    integrated: agents::integrated(&o.dir, branch),
                    worktree,
                }
            })
            // Sin worktree ni rama no queda nada que limpiar.
            .filter(|i| i.worktree.is_some() || agents::branch_exists(&o.dir, &i.branch))
            .collect();
        let into = agents::current_branch(&o.dir).unwrap_or_else(|_| "HEAD".into());
        let tabs = self.tabs_in(&items).len();
        if let Some(o) = self.orchestrate.list.get_mut(k) {
            o.cleanup = Some(Cleanup { into, tabs, items });
        }
    }

    /// Hace lo confirmado: cierra las pestañas ya y deja lo lento (matar las shells, borrar
    /// worktrees y ramas) a un hilo. El aviso llega por `poll_cleanup`.
    pub(super) fn clean_plan(&mut self, ctx: &egui::Context, k: usize) {
        let Some(o) = self.orchestrate.list.get_mut(k) else {
            return;
        };
        let Some(Cleanup { items, .. }) = o.cleanup.take() else {
            return;
        };
        // Ya hay una limpieza de este repo en curso: no se lanzan dos a la vez.
        if o.cleaning.is_some() {
            return;
        }
        let repo = o.dir.clone();
        let tabs = self.tabs_in(&items);
        let shells: Vec<Dying> = (tabs.iter())
            .flat_map(|&i| self.detach_tab(ctx, i).2)
            .collect();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let tabs = tabs.len();
        std::thread::spawn(move || {
            // Primero las shells: mientras vivan, en Windows bloquean la carpeta del worktree.
            kill_shells(shells);
            let _ = tx.send(remove_items(&repo, &items, tabs));
            ctx.request_repaint();
        });
        // Cerrar las pestañas de los agentes no toca `list`: `k` sigue siendo este proyecto.
        if let Some(o) = self.orchestrate.list.get_mut(k) {
            o.cleaning = Some(rx);
        }
    }
}

impl Orchestrate {
    /// Una vez por frame: si la limpieza terminó, olvida el plan y devuelve el aviso.
    pub(super) fn poll_cleanup(&mut self) -> Option<String> {
        let result = match self.cleaning.as_ref()?.try_recv() {
            Ok(outcome) => outcome.message(),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => t("La limpieza se interrumpió").into(),
        };
        self.cleaning = None;
        self.forget();
        Some(result)
    }
}

/// Lo que pasó al limpiar.
pub(super) struct Outcome {
    tabs: usize,
    removed: usize,
    deleted: usize,
    kept: usize,
    /// Los problemas, ya escritos y listos para pegar al final del aviso.
    problems: String,
}

impl Outcome {
    /// El aviso de resumen.
    fn message(&self) -> String {
        let mut text = tf(
            "Plan limpiado. Pestañas cerradas: {tabs}, worktrees borrados: {removed}, ramas borradas: {deleted}",
            &[
                ("tabs", &self.tabs.to_string()),
                ("removed", &self.removed.to_string()),
                ("deleted", &self.deleted.to_string()),
            ],
        );
        if self.kept > 0 {
            text += &tf(
                ", ramas conservadas: {kept}",
                &[("kept", &self.kept.to_string())],
            );
        }
        text + &self.problems
    }
}

/// Borra los worktrees y las ramas de `items`. Corre en un hilo: puede tardar.
fn remove_items(repo: &Path, items: &[Item], tabs: usize) -> Outcome {
    let mut out = Outcome {
        tabs,
        removed: 0,
        deleted: 0,
        kept: 0,
        problems: String::new(),
    };
    for item in items {
        let branch = &item.branch;
        let result = match &item.worktree {
            Some(path) => agents::remove_worktree(repo, path, branch).inspect(|_| out.removed += 1),
            None => Ok(agents::delete_if_integrated(repo, branch)),
        };
        match result {
            Ok(true) => out.deleted += 1,
            Ok(false) => out.kept += 1,
            Err(_) if item.worktree.as_deref().is_some_and(agents::is_dirty) => {
                out.problems += &tf(
                    " · {branch} se dejó: tiene cambios sin commitear",
                    &[("branch", branch.as_str())],
                );
            }
            Err(e) => {
                out.problems += &tf(
                    " · No pude borrar el worktree de {branch}: {e}",
                    &[("branch", branch.as_str()), ("e", &e.to_string())],
                );
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(dirty: bool, integrated: bool) -> Item {
        Item {
            branch: "orion/a-1".into(),
            worktree: Some(PathBuf::from("wt")),
            dirty,
            integrated,
        }
    }

    #[test]
    fn the_summary_says_what_goes_and_what_stays() {
        let mut cleanup = Cleanup {
            into: "main".into(),
            tabs: 3,
            items: vec![item(false, true), item(false, true), item(false, false)],
        };
        assert_eq!(
            cleanup.summary(),
            "Se cierran 3 pestañas y se borran 3 worktrees; 2 ramas ya están en main y se borran, \
             1 rama se conserva porque tiene trabajo sin fusionar. El plan deja de seguirse."
        );
        // Con cambios sin commitear no se promete borrar ni el worktree ni la rama.
        (cleanup.tabs, cleanup.items) = (1, vec![item(true, true)]);
        assert_eq!(
            cleanup.summary(),
            "Se cierra 1 pestaña y se borran 0 worktrees; 1 worktree se deja (con su rama) porque \
             tiene cambios sin commitear. El plan deja de seguirse."
        );
    }

    #[test]
    fn the_notice_counts_what_was_done() {
        let mut out = Outcome {
            tabs: 2,
            removed: 2,
            deleted: 1,
            kept: 0,
            problems: String::new(),
        };
        assert_eq!(
            out.message(),
            "Plan limpiado. Pestañas cerradas: 2, worktrees borrados: 2, ramas borradas: 1"
        );
        // Las conservadas y los problemas se suman al final.
        (out.kept, out.problems) = (
            1,
            " · orion/a-1 se dejó: tiene cambios sin commitear".into(),
        );
        assert_eq!(
            out.message(),
            "Plan limpiado. Pestañas cerradas: 2, worktrees borrados: 2, ramas borradas: 1, \
             ramas conservadas: 1 · orion/a-1 se dejó: tiene cambios sin commitear"
        );
    }

    #[test]
    fn nothing_to_remove_is_an_empty_outcome() {
        let out = remove_items(Path::new("."), &[], 0);
        assert_eq!((out.removed, out.deleted, out.kept), (0, 0, 0));
        assert!(out.problems.is_empty());
    }
}
