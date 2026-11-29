//! La ventana del orquestador: escribes la tarea, Claude Code la planifica en un hilo aparte,
//! revisas y editas las subtareas, sus modelos y sus dependencias, y con un clic se abre una pestaña
//! de agente por cada una.
//! Las que dependen de otras (`after`) esperan: arrancan, desde las ramas de aquellas, cuando sus
//! agentes terminan (los cierras con /exit después de revisar) y dejaron commits.

mod cleanup;
mod graph;
mod view;

use super::overlay;
use super::{AgentStatus, Orion, Tab};
use crate::orchestrator::{
    Dep, Gate, MAX_SUBTASKS, Planner, Prepared, Subtask, add_subtask, agent_command, conflict_note,
    gate, has_commits, launch_blocker, prepare_worktree, project_instructions, remove_subtask,
    toggle_dependency,
};
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use view::Intent;

#[derive(Clone)]
enum Step {
    Writing,
    Planning,
    /// El plan, los ids de los ejecutores instalados que se le ofrecieron (para cambiar el de cada
    /// subtarea) y una nota de cuáles no se ofrecieron y por qué.
    Ready(Vec<Subtask>, Vec<String>, String),
    Failed(String),
}

/// Cómo va una subtarea de un plan lanzado.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
enum Run {
    /// Espera a sus dependencias.
    Waiting,
    /// Su agente está abierto en el panel `pane` (un id estable); `base` es el commit del que partió.
    Working {
        pane: u64,
        branch: String,
        base: String,
    },
    /// Su agente terminó: con qué código y si dejó commits propios (mirado al terminar; con
    /// «Reintentar» se vuelve a mirar).
    Done {
        branch: String,
        base: String,
        code: Option<i32>,
        commits: bool,
    },
    /// Se cerró su pestaña antes de que el agente terminara.
    Closed { branch: String, base: String },
    /// No arrancó, y por qué.
    Blocked(String),
}

impl Run {
    fn dep(&self) -> Dep {
        match self {
            Run::Waiting | Run::Working { .. } => Dep::Pending,
            &Run::Done { code, commits, .. } => Dep::Done { code, commits },
            Run::Closed { .. } => Dep::Closed,
            Run::Blocked(_) => Dep::Blocked,
        }
    }

    /// Terminó bien y dejó commits: no queda nada por hacer con ella.
    fn succeeded(&self) -> bool {
        matches!(self, Run::Done { .. }) && !self.can_retry()
    }

    /// Si se puede reintentar: quedó bloqueada, o terminó (o se cerró) de una forma que bloquea
    /// a las que dependen de ella.
    fn can_retry(&self) -> bool {
        match self {
            Run::Blocked(_) | Run::Closed { .. } => true,
            Run::Done { .. } => matches!(gate(&[("", self.dep())]), Gate::Blocked(_)),
            Run::Waiting | Run::Working { .. } => false,
        }
    }

    /// «Reintentar». Una bloqueada vuelve a esperar a sus dependencias. Una que terminó o se
    /// cerró se da por buena (su código ya no cuenta) y se vuelve a mirar si su rama tiene
    /// commits: pueden haber llegado después, por ejemplo si el agente se cortó y el commit
    /// se hizo a mano. `commits(base, rama)` es `has_commits`.
    fn retry(&mut self, commits: impl FnOnce(&str, &str) -> bool) {
        match self {
            Run::Blocked(_) => *self = Run::Waiting,
            Run::Done { branch, base, .. } | Run::Closed { branch, base } => {
                let commits = commits(base, branch);
                let (branch, base) = (std::mem::take(branch), std::mem::take(base));
                *self = Run::Done {
                    branch,
                    base,
                    code: None,
                    commits,
                };
            }
            Run::Waiting | Run::Working { .. } => {}
        }
    }

    /// La rama de su worktree, si llegó a arrancar.
    fn branch(&self) -> Option<&str> {
        match self {
            Run::Working { branch, .. } | Run::Done { branch, .. } | Run::Closed { branch, .. } => {
                Some(branch)
            }
            Run::Waiting | Run::Blocked(_) => None,
        }
    }

    /// Lo que muestra la ventana, y si es un problema.
    fn label(&self, title: &str) -> (String, bool) {
        match self {
            Run::Waiting => ("esperando".into(), false),
            Run::Working { .. } => ("trabajando".into(), false),
            Run::Blocked(why) => (format!("bloqueada: {why}"), true),
            // Terminó o se cerró: el mismo motivo que verían las que dependen de ella.
            finished => match gate(&[(title, finished.dep())]) {
                Gate::Blocked(why) => (why, true),
                _ => ("lista".into(), false),
            },
        }
    }
}

pub(super) struct Orchestrate {
    pub(super) open: bool,
    task: String,
    /// El repo donde se planifica y se crean los worktrees (el de la pestaña desde donde lo abriste).
    dir: PathBuf,
    /// Lo escribe el hilo que planifica. Cancelar pone uno nuevo: el hilo viejo escribe en el suyo y nadie lo mira.
    step: Arc<Mutex<Step>>,
    /// El `claude -p` que planifica: Cancelar lo corta para que no siga gastando uso.
    planner: Planner,
    /// El plan lanzado y cómo va cada subtarea; vacío = ninguno en curso.
    plan: Vec<(Subtask, Run)>,
    /// Índice en `orchestrator::PLANNERS`: quién arma el plan.
    planner_model: usize,
    /// Los ejecutores que apagaste del equipo.
    excluded: HashSet<String>,
    /// La subtarea abierta para editar.
    expanded: Option<usize>,
    /// Cuántos editores se abrieron: así cada uno estrena su historial de deshacer.
    editor: u32,
    /// El primer círculo elegido del grafo, a la espera del segundo.
    linking: Option<usize>,
    /// Cuándo empezó la planificación en curso.
    started: Option<Instant>,
    /// Un plan recuperado de la vez anterior no lanza nada hasta «Reanudar».
    paused: bool,
    /// Lo último guardado en orchestrate.json.
    saved: Vec<(Subtask, Run)>,
    /// Las ramas de agentes que siguen trabajando y ya tienen commits.
    committed: HashSet<String>,
    /// La búsqueda de esos commits en camino, y cuándo se pidió la última.
    checking: Option<Receiver<Vec<String>>>,
    checked: Instant,
    /// Desde cuándo trabaja el agente de cada panel. No se guarda: un plan recuperado no la tiene.
    since: HashMap<u64, Instant>,
    /// «Limpiar» pedido: lo que se va a hacer, a la espera de que confirmes.
    cleanup: Option<cleanup::Cleanup>,
}

impl Default for Orchestrate {
    fn default() -> Self {
        Self {
            open: false,
            task: String::new(),
            dir: PathBuf::new(),
            step: Arc::new(Mutex::new(Step::Writing)),
            planner: Planner::default(),
            plan: Vec::new(),
            planner_model: 0,
            excluded: HashSet::new(),
            expanded: None,
            editor: 0,
            linking: None,
            started: None,
            paused: false,
            saved: Vec::new(),
            committed: HashSet::new(),
            checking: None,
            checked: Instant::now(),
            since: HashMap::new(),
            cleanup: None,
        }
    }
}

/// Cada cuánto se mira si un agente que sigue trabajando ya hizo commit.
const CHECK_EVERY: Duration = Duration::from_secs(10);

/// Lo que se guarda en orchestrate.json, al lado de config.toml.
#[derive(serde::Serialize, serde::Deserialize)]
struct Stored {
    dir: PathBuf,
    plan: Vec<(Subtask, Run)>,
}

fn stored_path() -> Option<PathBuf> {
    // Los tests no leen ni pisan el plan del usuario.
    if cfg!(test) {
        return None;
    }
    crate::config::config_path().map(|p| p.with_file_name("orchestrate.json"))
}

/// Un plan leído del disco: los agentes que estaban trabajando ya no tienen pestaña.
fn interrupted(mut plan: Vec<(Subtask, Run)>) -> Vec<(Subtask, Run)> {
    for (_, run) in &mut plan {
        if let Run::Working { branch, base, .. } = run {
            *run = Run::Closed {
                branch: std::mem::take(branch),
                base: std::mem::take(base),
            };
        }
    }
    plan
}

impl Orchestrate {
    /// El de siempre, con el plan que quedó sin terminar la última vez, en pausa.
    pub(super) fn restore() -> Self {
        let text = stored_path().and_then(|p| std::fs::read_to_string(p).ok());
        let Some(stored) = text.and_then(|t| serde_json::from_str::<Stored>(&t).ok()) else {
            return Self::default();
        };
        let unfinished = stored.plan.iter().any(|(_, run)| !run.succeeded());
        if !unfinished {
            return Self::default();
        }
        let plan = interrupted(stored.plan);
        Self {
            dir: stored.dir,
            saved: plan.clone(),
            plan,
            paused: true,
            ..Self::default()
        }
    }

    pub(super) fn paused(&self) -> bool {
        self.paused
    }

    /// Los worktrees de las subtareas que llegaron a arrancar: de ellos se lee el consumo.
    pub(super) fn worktrees(&self) -> Vec<PathBuf> {
        (self.plan.iter())
            .filter_map(|(_, run)| run.branch())
            .map(|branch| crate::agents::worktree_path(&self.dir, branch))
            .collect()
    }

    /// Guarda el plan si cambió. Si no se puede escribir, solo se pierde al cerrar Orion.
    fn persist(&mut self) {
        if self.plan == self.saved {
            return;
        }
        self.saved = self.plan.clone();
        let Some(path) = stored_path() else { return };
        if self.plan.is_empty() {
            let _ = std::fs::remove_file(path);
            return;
        }
        let stored = Stored {
            dir: self.dir.clone(),
            plan: self.plan.clone(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&stored) {
            let _ = std::fs::write(path, text);
        }
    }

    fn step(&self) -> Step {
        self.step.lock().unwrap().clone()
    }

    /// Deja de seguir el plan y vuelve a la tarea, en el mismo repo, con la ventana abierta.
    fn forget(&mut self) {
        (self.plan, self.paused) = (Vec::new(), false);
        self.cleanup = None;
        (self.expanded, self.linking) = (None, None);
        self.open = true;
        self.set(Step::Writing);
        self.persist();
    }

    fn set(&mut self, step: Step) {
        self.step = Arc::new(Mutex::new(step));
    }

    fn open_editor(&mut self, i: Option<usize>) {
        self.expanded = i;
        self.editor += 1;
    }

    /// Aplica un cambio hecho a mano al plan que se está revisando.
    fn edit(&mut self, intent: Intent) {
        let step = self.step.clone();
        let mut step = step.lock().unwrap();
        let Step::Ready(plan, ..) = &mut *step else {
            return;
        };
        match intent {
            Intent::Pick(i, id) => {
                if let Some(s) = plan.get_mut(i) {
                    s.executor = id;
                }
            }
            Intent::Edit(i, title, prompt) => {
                if let Some(s) = plan.get_mut(i) {
                    (s.title, s.prompt) = (title, prompt);
                }
            }
            Intent::Add if plan.len() < MAX_SUBTASKS => {
                add_subtask(plan);
                self.linking = None;
                self.open_editor(Some(plan.len() - 1));
            }
            // La última no se quita: un plan vacío no se puede lanzar.
            Intent::Remove(i) if plan.len() > 1 && i < plan.len() => {
                remove_subtask(plan, i);
                (self.expanded, self.linking) = (None, None);
            }
            Intent::Link(a, b) => {
                // El plan se reordena: el editor abierto sigue a su subtarea.
                if let Some(moved) = toggle_dependency(plan, a, b) {
                    self.expanded = self.expanded.map(|i| moved[i]);
                }
                self.linking = None;
            }
            _ => {}
        }
    }
}

/// "después de 1 y 2", con los números que muestra la ventana (desde 1).
fn after_text(after: &[usize]) -> String {
    let n: Vec<String> = after.iter().map(|j| (j + 1).to_string()).collect();
    format!("después de {}", n.join(", "))
}

impl Orion {
    /// Abre la ventana para la pestaña actual, que tiene que estar dentro de un repo git.
    pub(super) fn open_orchestrate(&mut self) {
        // Con un plan en camino, listo o en curso, se vuelve a él: es de su repo, no del de la pestaña actual.
        let o = &mut self.orchestrate;
        if !o.plan.is_empty() || matches!(o.step(), Step::Planning | Step::Ready(..)) {
            // Una confirmación que quedó de antes (se salió a una pestaña) ya no vale.
            (o.open, o.cleanup) = (true, None);
            return;
        }
        let root = match self.session().and_then(|s| s.cwd.clone()) {
            None => Err(
                "abre el orquestador desde una pestaña de PowerShell o zsh dentro del repo".into(),
            ),
            Some(cwd) => crate::agents::repo_root(&cwd),
        };
        match root {
            Ok(dir) => {
                let o = &mut self.orchestrate;
                (o.open, o.dir) = (true, dir);
                o.set(Step::Writing);
            }
            Err(e) => self.show_toast(format!("Orquestar: {e}")),
        }
    }

    /// Dibuja la ventana si está abierta. Devuelve el plan cuando aprietas "Lanzar".
    pub(super) fn orchestrate_window(&mut self, ctx: &egui::Context) -> Option<Vec<Subtask>> {
        let open = self.orchestrate.open;
        if !overlay::visible(ctx, "orquestador", open) {
            return None;
        }
        let catalog = crate::orchestrator::catalog(&self.settings);
        let team: Vec<view::Member> = (catalog.iter())
            .map(|e| (e.clone(), crate::orchestrator::problem(e)))
            .collect();
        let activity = self.last_activity();
        let spend = view::Spend {
            report: &self.usage.report,
            prices: &self.settings.prices,
        };
        let o = &mut self.orchestrate;
        // Con un menú abierto, Escape es para él.
        let escape = open
            && !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let step = o.step();
        let mut intents = Vec::new();
        let shown = overlay::show(ctx, "orquestador", open, view::WIDTH, 0.045, |ui| {
            view::panel(ui, o, &step, &team, &activity, &spend, &mut intents);
        })?;
        // Saliendo: se ve, pero ya no hace nada.
        if !open {
            return None;
        }
        // Con la confirmación a la vista, Escape solo la cancela.
        if escape && self.orchestrate.cleanup.is_some() {
            intents.push(Intent::CancelClean);
        } else if (escape && self.orchestrate.linking.take().is_none()) || shown.clicked_outside {
            intents.push(Intent::Close);
        }

        // Lo pedido se aplica después de dibujar: otro frame para que se vea ya.
        if !intents.is_empty() {
            ctx.request_repaint();
        }
        let mut launch = None;
        for intent in intents {
            let o = &mut self.orchestrate;
            match intent {
                Intent::Close => (o.open, o.cleanup) = (false, None),
                Intent::Plan => self.start_planning(ctx),
                Intent::Back => {
                    // Volver durante la planificación es cancelarla: se corta el proceso, no solo la vista.
                    crate::orchestrator::cancel(&o.planner);
                    o.set(Step::Writing);
                    (o.expanded, o.linking) = (None, None);
                }
                Intent::Forget => o.forget(),
                Intent::Resume => o.paused = false,
                Intent::Clean => self.ask_clean_plan(),
                Intent::CancelClean => o.cleanup = None,
                Intent::ConfirmClean => self.clean_plan(ctx),
                Intent::Launch => {
                    // Se lee de nuevo: lo elegido en este mismo frame también cuenta.
                    if let Step::Ready(subtasks, ..) = o.step()
                        && launch_blocker(&subtasks).is_none()
                    {
                        (o.open, o.task) = (false, String::new());
                        (o.expanded, o.linking) = (None, None);
                        o.set(Step::Writing);
                        launch = Some(subtasks);
                    }
                }
                edit @ (Intent::Pick(..)
                | Intent::Edit(..)
                | Intent::Add
                | Intent::Remove(_)
                | Intent::Link(..)) => o.edit(edit),
                Intent::Finish(i) => {
                    if let Some((_, run)) = o.plan.get_mut(i)
                        && let Run::Working { branch, base, .. } = run
                    {
                        let commits = has_commits(&o.dir, base, branch);
                        let (branch, base) = (std::mem::take(branch), std::mem::take(base));
                        *run = Run::Done {
                            branch,
                            base,
                            code: None,
                            commits,
                        };
                    }
                }
                Intent::Retry(i) => {
                    // Reintentar una bloqueada también vuelve a mirar las que terminaron y la bloquearon:
                    // si no, volvería a bloquearse en el próximo frame. Primero ellas, después la pedida.
                    let after = o.plan.get(i).map(|(s, _)| s.after.clone());
                    for j in after.unwrap_or_default().into_iter().chain([i]) {
                        let dir = &o.dir;
                        if let Some((_, run)) = o.plan.get_mut(j)
                            && (j == i || matches!(run, Run::Done { .. } | Run::Closed { .. }))
                            && run.can_retry()
                        {
                            run.retry(|base, branch| has_commits(dir, base, branch));
                        }
                    }
                }
                Intent::Reveal(pane) => {
                    let found = self.tabs.iter().position(|t| t.agent_run == Some(pane));
                    if let Some(tab) = found {
                        (self.active, self.orchestrate.open) = (tab, false);
                    }
                }
                Intent::EditConfig => {
                    self.orchestrate.open = false;
                    self.open_agents_settings(ctx);
                }
            }
        }
        launch
    }

    /// Pide el plan en un hilo aparte, con el planificador y el equipo elegidos.
    fn start_planning(&mut self, ctx: &egui::Context) {
        let o = &mut self.orchestrate;
        o.set(Step::Planning);
        (o.started, o.expanded, o.linking) = (Some(Instant::now()), None, None);
        // ponytail: si se cancela en el instante antes de que arranque el proceso, igual corre;
        // su resultado se descarta (el `step` ya es otro).
        o.planner = Planner::default();
        let mut catalog = crate::orchestrator::catalog(&self.settings);
        catalog.retain(|e| !o.excluded.contains(&e.id));
        let extra = self.settings.executors.len();
        let model = &crate::orchestrator::PLANNERS[o.planner_model];
        let (task, dir, step, planner, ctx) = (
            o.task.clone(),
            o.dir.clone(),
            o.step.clone(),
            o.planner.clone(),
            ctx.clone(),
        );
        std::thread::spawn(move || {
            let result = match crate::orchestrator::plan(&task, &dir, model, &planner, &catalog) {
                Ok((subtasks, offered)) => {
                    // Por qué el menú ofrece lo que ofrece: cuántos vienen de config.toml y cuáles faltan.
                    let missing = crate::orchestrator::unavailable(&catalog);
                    let mut note = match extra {
                        0 => String::new(),
                        n => format!("Agentes de tu config.toml: {n}."),
                    };
                    if !missing.is_empty() {
                        note += &format!(" No disponibles: {}.", missing.join("; "));
                    }
                    Step::Ready(subtasks, offered, note)
                }
                Err(e) => Step::Failed(e),
            };
            *step.lock().unwrap() = result;
            ctx.request_repaint();
        });
    }

    /// Lanza el plan: las subtareas sin dependencias arrancan ya; las demás esperan su ronda.
    pub(super) fn launch_plan(&mut self, ctx: &egui::Context, subtasks: Vec<Subtask>) {
        self.orchestrate.plan = subtasks.into_iter().map(|s| (s, Run::Waiting)).collect();
        self.orchestrate.paused = false;
        self.orchestrate.committed.clear();
        self.advance_plan(ctx);
    }

    /// Una vez por frame: anota qué agentes terminaron y lanza las subtareas cuyas dependencias ya
    /// están listas (o las bloquea, con un aviso). Sin plan en curso no hace nada.
    pub(super) fn advance_plan(&mut self, ctx: &egui::Context) {
        if self.orchestrate.paused {
            self.orchestrate.persist(); // un «Reintentar» en pausa también se guarda
            return;
        }
        let (mut launched, mut waiting, mut news) = (Vec::new(), 0, Vec::new());
        news.extend(self.check_commits(ctx));
        for i in 0..self.orchestrate.plan.len() {
            let next = match &self.orchestrate.plan[i].1 {
                Run::Working { pane, branch, base } => self.check_agent(*pane, branch, base),
                Run::Waiting => {
                    // Las dependencias tienen índices menores: ya se actualizaron en esta pasada.
                    let plan = &self.orchestrate.plan;
                    let s = &plan[i].0;
                    let deps: Vec<(&str, Dep)> = (s.after.iter())
                        .map(|&j| (plan[j].0.title.as_str(), plan[j].1.dep()))
                        .collect();
                    let branches: Vec<String> = (s.after.iter())
                        .filter_map(|&j| match &plan[j].1 {
                            Run::Done { branch, .. } => Some(branch.clone()),
                            _ => None,
                        })
                        .collect();
                    let (title, gate) = (s.title.clone(), gate(&deps));
                    match gate {
                        Gate::Wait => {
                            waiting += 1;
                            None
                        }
                        Gate::Blocked(why) => {
                            news.push(format!("«{title}» quedó bloqueada: {why}"));
                            Some(Run::Blocked(why))
                        }
                        Gate::Ready => {
                            let (run, notice) = self.start_subtask(ctx, i, &branches);
                            news.extend(notice);
                            match &run {
                                Run::Blocked(why) => {
                                    news.push(format!("«{title}» no arrancó: {why}"))
                                }
                                _ => launched.push(title),
                            }
                            Some(run)
                        }
                    }
                }
                _ => None,
            };
            if let Some(run) = next {
                self.orchestrate.plan[i].1 = run;
            }
        }
        if !launched.is_empty() {
            let mut text = match launched.as_slice() {
                [one] => format!("«{one}» arrancó en su rama"),
                many => format!("{} agentes arrancaron, cada uno en su rama", many.len()),
            };
            if waiting > 0 {
                text += &format!("; {waiting} esperan a otras subtareas (las ves en Orquestar)");
            }
            news.insert(0, text);
        }
        if !news.is_empty() {
            self.show_toast(news.join(" · "));
        }
        let o = &mut self.orchestrate;
        o.since.retain(|id, _| {
            (o.plan.iter()).any(|(_, run)| matches!(run, Run::Working { pane, .. } if pane == id))
        });
        self.orchestrate.persist();
    }

    /// Cada `CHECK_EVERY` mira, en un hilo, qué agentes que siguen trabajando ya hicieron
    /// commit. Devuelve un aviso por cada uno que aparece.
    fn check_commits(&mut self, ctx: &egui::Context) -> Vec<String> {
        let o = &mut self.orchestrate;
        let mut news = Vec::new();
        if let Some(rx) = &o.checking {
            match rx.try_recv() {
                Ok(branches) => {
                    for (s, run) in &o.plan {
                        if let Run::Working { branch, .. } = run
                            && branches.contains(branch)
                            && o.committed.insert(branch.clone())
                        {
                            news.push(format!("«{}» ya hizo commit en su rama", s.title));
                        }
                    }
                    o.checking = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => o.checking = None,
            }
        }
        let pending: Vec<(String, String)> = (o.plan.iter())
            .filter_map(|(_, run)| match run {
                Run::Working { branch, base, .. } if !o.committed.contains(branch) => {
                    Some((base.clone(), branch.clone()))
                }
                _ => None,
            })
            .collect();
        if pending.is_empty() || o.checking.is_some() {
            return news;
        }
        if o.checked.elapsed() >= CHECK_EVERY {
            let (tx, rx) = mpsc::channel();
            let (dir, ctx) = (o.dir.clone(), ctx.clone());
            std::thread::spawn(move || {
                let found = pending.into_iter();
                let found = found.filter(|(base, branch)| has_commits(&dir, base, branch));
                let _ = tx.send(found.map(|(_, branch)| branch).collect());
                ctx.request_repaint();
            });
            o.checking = Some(rx);
            o.checked = Instant::now();
        }
        ctx.request_repaint_after(CHECK_EVERY);
        news
    }

    /// Si el agente del panel `pane` terminó (o se cerró su pestaña), su nuevo estado.
    fn check_agent(&self, pane: u64, branch: &str, base: &str) -> Option<Run> {
        let mine = |t: &&Tab| t.agent_run == Some(pane);
        match self.tabs.iter().find(mine).and_then(Tab::agent_status) {
            None => Some(Run::Closed {
                branch: branch.to_string(),
                base: base.to_string(),
            }),
            Some(AgentStatus::Done(code)) => Some(Run::Done {
                branch: branch.to_string(),
                base: base.to_string(),
                code,
                commits: has_commits(&self.orchestrate.dir, base, branch),
            }),
            Some(_) => None,
        }
    }

    /// La última fila con texto de la terminal de cada agente que trabaja, por id de panel.
    fn last_activity(&self) -> HashMap<u64, String> {
        (self.orchestrate.plan.iter())
            .filter_map(|(_, run)| {
                let &Run::Working { pane, .. } = run else {
                    return None;
                };
                let tab = self.tabs.iter().find(|t| t.agent_run == Some(pane))?;
                let session = tab.panes()?.get(pane)?;
                Some((pane, super::last_row(session)?))
            })
            .collect()
    }

    /// Abre la subtarea `i` en un worktree que parte de las ramas de sus dependencias.
    /// Además del estado, un aviso si arrancó con una fusión a medias que tiene que resolver.
    fn start_subtask(
        &mut self,
        ctx: &egui::Context,
        i: usize,
        branches: &[String],
    ) -> (Run, Option<String>) {
        let mut s = self.orchestrate.plan[i].0.clone();
        let repo = self.orchestrate.dir.clone();
        let prepared = match prepare_worktree(&repo, &s.title, branches) {
            Ok(ready) => ready,
            Err(e) => return (Run::Blocked(e), None),
        };
        let Prepared {
            path, branch, base, ..
        } = prepared;
        // Con una fusión a medias, lo primero que lee el agente es qué chocó y cómo cerrarla.
        let notice = prepared.conflict.as_ref().map(|conflict| {
            s.prompt = format!("{} {}", conflict_note(conflict), s.prompt);
            let files = conflict.files.join(", ");
            format!(
                "«{}» arrancó con un conflicto para resolver en {files}",
                s.title
            )
        });
        if let Some(common) = project_instructions(&repo) {
            s.prompt = format!("{} {common}", s.prompt);
        }
        let catalog = crate::orchestrator::catalog(&self.settings);
        let map = crate::project_map::find(&repo);
        let command = |shell: &crate::pty::ShellKind| agent_command(shell, &s, &catalog, map);
        if !self.launch_agent(ctx, Some(path.clone()), &s.title, false, command) {
            return (Run::Blocked("no pude abrir su pestaña".into()), None);
        }
        // `launch_agent` la tomó por una terminal en esa carpeta: es un worktree de `repo`.
        let tab = &mut self.tabs[self.active];
        (tab.repo, tab.worktree) = (Some(repo), Some(path));
        // Lo que su banda cuenta: su rama, qué se le pidió y con qué modelo corre.
        tab.branch = Some(branch.clone());
        tab.task = Some(s.title.clone());
        tab.model = Some(view::display_name(&s.executor));
        let pane = tab.agent_run.unwrap_or(tab.focus);
        self.orchestrate.since.insert(pane, Instant::now());
        (Run::Working { pane, branch, base }, notice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(code: Option<i32>, commits: bool) -> Run {
        Run::Done {
            branch: "orion/a-1".into(),
            base: "abc".into(),
            code,
            commits,
        }
    }

    #[test]
    fn a_saved_plan_comes_back_without_its_agents() {
        let subtask = |title: &str, after: Vec<usize>| Subtask {
            title: title.into(),
            prompt: "p".into(),
            executor: "e".into(),
            after,
        };
        let working = Run::Working {
            pane: 7,
            branch: "orion/a-1".into(),
            base: "abc".into(),
        };
        let stored = Stored {
            dir: PathBuf::from("repo"),
            plan: vec![
                (subtask("a", vec![]), working),
                (subtask("b", vec![]), done(Some(0), true)),
                (subtask("c", vec![0, 1]), Run::Waiting),
            ],
        };
        let text = serde_json::to_string(&stored).unwrap();
        let read: Stored = serde_json::from_str(&text).unwrap();
        assert_eq!(read.plan, stored.plan);

        let plan = interrupted(read.plan);
        // La que trabajaba queda cerrada (se puede reintentar); las demás, igual.
        assert!(matches!(&plan[0].1, Run::Closed { branch, .. } if branch == "orion/a-1"));
        assert!(plan[0].1.can_retry() && !plan[0].1.succeeded());
        assert!(plan[1].1.succeeded());
        assert_eq!(plan[2].1, Run::Waiting);
    }

    #[test]
    fn retry_rechecks_commits_that_arrived_late() {
        // El agente se cortó antes del commit; el commit se hizo después, a mano.
        let mut run = done(Some(1), false);
        assert!(run.can_retry());
        let mut asked = None;
        run.retry(|base, branch| {
            asked = Some((base.to_string(), branch.to_string()));
            true
        });
        assert_eq!(asked, Some(("abc".into(), "orion/a-1".into())));
        // Se da por buena: ya no bloquea a las que dependen de ella.
        assert_eq!(
            run.dep(),
            Dep::Done {
                code: None,
                commits: true
            }
        );
        assert!(!run.can_retry());
    }

    #[test]
    fn retry_without_commits_still_blocks() {
        let mut run = done(None, false);
        run.retry(|_, _| false);
        assert!(run.can_retry());
        assert!(matches!(gate(&[("a", run.dep())]), Gate::Blocked(_)));
    }

    #[test]
    fn retry_a_closed_tab_or_a_blocked_subtask() {
        let mut closed = Run::Closed {
            branch: "orion/a-1".into(),
            base: "abc".into(),
        };
        assert!(closed.can_retry());
        closed.retry(|_, _| true);
        assert_eq!(
            closed.dep(),
            Dep::Done {
                code: None,
                commits: true
            }
        );

        let mut blocked = Run::Blocked("«a» terminó sin hacer commit en su rama".into());
        assert!(blocked.can_retry());
        blocked.retry(|_, _| unreachable!("una bloqueada no mira commits"));
        assert!(matches!(blocked, Run::Waiting));

        // Lo que está en curso o salió bien no se reintenta.
        assert!(!Run::Waiting.can_retry());
        assert!(!done(Some(0), true).can_retry());
    }

    #[test]
    fn forget_keeps_the_orchestrator_open_to_write_another_task() {
        let mut o = Orchestrate {
            open: true,
            paused: true,
            plan: vec![(
                Subtask {
                    title: "a".into(),
                    prompt: "p".into(),
                    executor: "e".into(),
                    after: vec![],
                },
                Run::Waiting,
            )],
            ..Orchestrate::default()
        };
        o.forget();
        // La ventana sigue abierta y lista para otra tarea; no se cierra ni se queda en el plan.
        assert!(o.open, "la ventana sigue abierta");
        assert!(
            matches!(o.step(), Step::Writing),
            "vuelve a escribir una tarea"
        );
        assert!(o.plan.is_empty());
        assert!(!o.paused);
    }
}
