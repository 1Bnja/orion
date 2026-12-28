//! Las acciones de git de la pestaña Grafo: la barra de arriba, el panel de commit (WIP), los
//! menús de clic derecho, la franja de conflictos y el formulario de PR. Todo git corre en un
//! hilo, una operación a la vez; al terminar, la pestaña recarga el grafo.

use super::chrome::{
    Icon, RADIUS, draw_icon, icon_button, icon_text_button, label, medium, selectable_row, toggle,
};
use super::graph_panels::change_icon;
use super::overlay::{self, Button, Kind};
use super::popmenu;
use crate::agents::Merged;
use crate::colors::{readable, theme};
use crate::git_graph::{FileChange, Refs, joined};
use crate::git_ops::{self, Blocked, InProgress, PullMode, ResetMode, WorkStatus};
use crate::i18n::{t, tf};
use crate::links::{self, Link};
use crate::logo::Logo;
use eframe::egui::{self, Color32, FontId, Key, Modifiers, RichText, Sense, pos2, vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// Lo que se lee del repo junto con el grafo, en el hilo de carga.
#[derive(Default)]
pub(super) struct State {
    status: WorkStatus,
    tracking: HashMap<String, (u32, u32)>,
    /// Asunto del último commit: el título por defecto de un PR.
    subject: String,
}

/// Lee el estado del repo. Lo que falle queda vacío: el grafo igual sirve.
pub(super) fn load(repo: &Path) -> State {
    std::thread::scope(|s| {
        let status = s.spawn(|| git_ops::status(repo));
        let tracking = s.spawn(|| git_ops::tracking(repo));
        let subject = crate::agents::git(repo, &["log", "-1", "--format=%s"]);
        State {
            status: joined(status).unwrap_or_default(),
            tracking: joined(tracking).unwrap_or_default(),
            subject: subject.unwrap_or_default(),
        }
    })
}

impl State {
    /// Los archivos con cambios sin commitear (preparados o no, y en conflicto), sin repetir.
    pub(super) fn changed(&self) -> Vec<FileChange> {
        let status = &self.status;
        let conflicted = status.conflicted.iter().map(|path| FileChange {
            path: path.clone(),
            ..Default::default()
        });
        let all = status.staged.iter().chain(&status.unstaged).cloned();
        let mut files: Vec<FileChange> = all.chain(conflicted).collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        files.dedup_by(|a, b| a.path == b.path);
        files
    }
}

/// Lo que se pulsó con clic derecho en el panel de refs o en un chip.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Target {
    Local(String),
    Remote(String),
    Tag(String),
    /// El nombre (`stash@{0}: …`) y el commit al que apuntaba cuando se pulsó.
    Stash(String, String),
    Worktree(PathBuf),
}

/// El índice de un stash a partir de su nombre (`stash@{2}: On main: …`).
fn stash_index(name: &str) -> Option<usize> {
    name.strip_prefix("stash@{")?
        .split_once('}')?
        .0
        .parse()
        .ok()
}

/// `take` recibe "ours" como lo entiende git. Durante un rebase git los invierte (ours = la
/// rama de destino, theirs = el commit propio que se aplica), así que "el mío" es theirs.
fn take_ours(op: Option<InProgress>, mine: bool) -> bool {
    if op == Some(InProgress::Rebase) {
        !mine
    } else {
        mine
    }
}

/// El color del contador del resumen: gris hasta 50, amarillo hasta 72, rojo después.
fn summary_color(chars: usize) -> Color32 {
    match chars {
        ..=50 => theme().muted(),
        51..=72 => theme().ansi[3],
        _ => theme().ansi[1],
    }
}

/// Los tipos de commit de conventional commits que ofrece el panel, con lo que significan.
const COMMIT_TYPES: [(&str, &str); 8] = [
    ("feat", "Algo nuevo"),
    ("fix", "Arregla un error"),
    ("docs", "Solo documentación"),
    ("refactor", "Reordena sin cambiar lo que hace"),
    ("test", "Tests"),
    ("perf", "Más rápido o liviano"),
    ("style", "Formato, sin cambiar el código"),
    ("chore", "Mantenimiento: dependencias, CI, scripts"),
];

/// Largo de línea que se recomienda en un mensaje de commit (lo que muestra `git log` sin
/// cortar en una terminal de 80 columnas).
const WRAP: usize = 72;

/// El prefijo conventional del resumen (`feat(grafo)!: `) partido en tipo y el resto del
/// prefijo (alcance y `!`). `None` si no empieza con uno.
fn conventional(summary: &str) -> Option<(&str, &str, &str)> {
    let (head, rest) = summary.split_once(": ")?;
    let end = head.find(['(', '!']).unwrap_or(head.len());
    let (kind, extra) = head.split_at(end);
    let valid_extra = extra.is_empty()
        || extra == "!"
        || (extra.starts_with('(') && extra.trim_end_matches('!').ends_with(')'));
    let valid = !kind.is_empty() && kind.bytes().all(|b| b.is_ascii_lowercase()) && valid_extra;
    valid.then_some((kind, extra, rest))
}

/// El tipo de commit del resumen, si es uno de los que ofrece el panel.
fn commit_type(summary: &str) -> Option<&'static str> {
    let (kind, _, _) = conventional(summary)?;
    COMMIT_TYPES.iter().map(|(t, _)| *t).find(|t| *t == kind)
}

/// El resumen con el tipo `kind`: cambia el que tenía (y conserva alcance y `!`), lo pone si
/// no había, o lo quita si ya era ese.
fn with_commit_type(summary: &str, kind: &str) -> String {
    match conventional(summary) {
        Some((old, _, rest)) if old == kind => rest.to_string(),
        Some((_, extra, rest)) => format!("{kind}{extra}: {rest}"),
        None => format!("{kind}: {summary}"),
    }
}

/// Cuántas líneas pasan de `WRAP` caracteres.
fn long_lines(text: &str) -> usize {
    text.lines().filter(|l| l.chars().count() > WRAP).count()
}

/// Corta en palabras las líneas que pasan de `WRAP` caracteres. No junta líneas cortas (un
/// salto puesto a mano se respeta) y la continuación de un ítem de lista va con sangría.
fn wrap_message(text: &str) -> String {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.chars().count() <= WRAP {
            out.push(line.to_string());
            continue;
        }
        let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
        let rest = line.trim_start();
        let bullet = ["- ", "* ", "+ "].iter().any(|b| rest.starts_with(b));
        let hang = format!("{indent}{}", if bullet { "  " } else { "" });
        let mut current = indent.clone();
        for word in rest.split_whitespace() {
            let empty = current.trim().is_empty();
            let len = current.chars().count() + usize::from(!empty) + word.chars().count();
            if !empty && len > WRAP {
                out.push(std::mem::replace(&mut current, hang.clone()));
            }
            if !current.trim().is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        out.push(current);
    }
    out.join("\n")
}

/// El hash corto que imprime `git commit` (`[main 1a2b3c4] asunto`).
fn commit_hash(output: &str) -> Option<&str> {
    let inside = output.lines().find_map(|l| l.strip_prefix('['))?;
    let head = inside.split(']').next()?;
    let hash = head.rsplit(' ').next()?;
    (hash.len() >= 7 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
}

/// Una píldora que se puede elegir (los tipos de commit).
fn pill(ui: &mut egui::Ui, text: &str, on: bool) -> egui::Response {
    let t = theme();
    let font = medium(11.5);
    let width = ui
        .painter()
        .layout_no_wrap(text.into(), font.clone(), t.fg)
        .size()
        .x;
    let (rect, response) = ui.allocate_exact_size(vec2(width + 16.0, 20.0), Sense::click());
    let (fill, border, color) = if on {
        (t.accent(), t.accent(), readable(t.bg, t.accent()))
    } else if response.hovered() {
        (t.hover(), t.muted(), t.fg)
    } else {
        (Color32::TRANSPARENT, t.line(), t.secondary())
    };
    let stroke = egui::Stroke::new(1.0, border);
    ui.painter()
        .rect(rect, 10.0, fill, stroke, egui::StrokeKind::Inside);
    // El texto se arma ya con su color: el de una galley armada antes no se puede cambiar.
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font,
        color,
    );
    response
}

/// Cuánto dura a la vista el aviso de una operación que salió bien.
/// En los tests no se va solo: al irse sube el panel, y si caía entre ubicar un botón y pulsarlo
/// el clic se perdía (así falló el CI de la 1.5.0 en Windows).
const NOTICE_FOR: Duration = Duration::from_secs(if cfg!(test) { 3600 } else { 5 });

/// Título y descripción de un PR a partir de sus commits (del más viejo al más nuevo).
fn pr_text(commits: &[(String, String)], fallback: &str) -> (String, String) {
    match commits {
        [] => (fallback.to_string(), String::new()),
        [(subject, body)] => (subject.clone(), body.clone()),
        [.., (last, _)] => {
            let list: Vec<String> = commits.iter().map(|(s, _)| format!("- {s}")).collect();
            (last.clone(), format!("## Cambios\n\n{}", list.join("\n")))
        }
    }
}

fn op_name(op: InProgress) -> &'static str {
    match op {
        InProgress::Merge => "Merge",
        InProgress::Rebase => "Rebase",
        InProgress::CherryPick => "Cherry-pick",
        InProgress::Revert => "Revert",
    }
}

fn short(hash: &str) -> &str {
    &hash[..hash.len().min(8)]
}

/// Lo que devuelve el hilo de una operación.
enum Done {
    Text(Result<String, String>),
    /// El commit y, si se pidió, el push que lo siguió.
    Commit(Result<String, String>, Option<Result<String, String>>),
    /// El mensaje del último commit, para Amend.
    Message(Result<String, String>),
    /// Borrar una rama sin forzar: si falla, se ofrece forzar.
    DeleteBranch(String, Result<String, String>),
    /// Cambiarse a una rama o un commit (su nombre para git), con el motivo si no se pudo.
    Switch(String, Result<String, Blocked>),
    /// Abrir una terminal en esa carpeta.
    Terminal(PathBuf),
    /// La URL del PR, o el error y la página para abrirlo a mano.
    Pr(Result<String, (String, Option<String>)>),
}

type Job = Box<dyn FnOnce(&Path) -> Done + Send>;

fn text(f: impl FnOnce(&Path) -> Result<String, String> + Send + 'static) -> Job {
    Box::new(move |repo| Done::Text(f(repo)))
}

/// Un nombre que pide un diálogo.
#[derive(Clone)]
enum NameKind {
    /// Rama nueva en ese commit (o `HEAD`).
    Branch(String),
    Tag(String),
    /// Renombrar esa rama.
    Rename(String),
}

struct PrForm {
    title: String,
    body: String,
    base: String,
    head: String,
    /// Subir la rama antes de crear el PR (no está en el remoto o tiene commits sin subir).
    push: bool,
    link: Option<String>,
    error: Option<(String, Option<String>)>,
}

enum Dialog {
    /// Una operación que hay que confirmar. `job` se saca al confirmar.
    Confirm {
        title: String,
        text: String,
        button: &'static str,
        job: Option<Job>,
    },
    Name {
        kind: NameKind,
        value: String,
        checkout: bool,
    },
    /// A cuál de estas ramas del mismo commit cambiarse. `picked` = la elegida.
    Pick {
        branches: Vec<String>,
        picked: Option<String>,
    },
    Pr(PrForm),
}

/// Cambiarse a `name`: una rama local, una remota o un commit.
fn switch(name: &str) -> Job {
    let name = name.to_string();
    Box::new(move |r: &Path| {
        let result = git_ops::switch(r, &name);
        Done::Switch(name, result)
    })
}

/// Un nombre para mostrar: el hash de un commit, corto; una rama, entera.
fn shown(name: &str) -> &str {
    let hash = name.len() == 40 && name.bytes().all(|b| b.is_ascii_hexdigit());
    if hash { short(name) } else { name }
}

fn confirm(
    title: impl Into<String>,
    text: impl Into<String>,
    button: &'static str,
    job: Job,
) -> Dialog {
    Dialog::Confirm {
        title: title.into(),
        text: text.into(),
        button,
        job: Some(job),
    }
}

/// Un ítem de menú; si se pulsó (y está habilitado), cierra el menú.
pub(super) fn item(ui: &mut egui::Ui, icon: Icon, text: &str, enabled: bool) -> bool {
    let entry = popmenu::entry(icon, text).enabled(enabled);
    // Los dos íconos que solo llevan las acciones que pierden algo.
    let entry = if matches!(icon, Icon::Trash | Icon::AlertTriangle) {
        entry.danger()
    } else {
        entry
    };
    entry.show(ui).clicked()
}

/// Título de una sección del panel de commit, con su cuenta y un botón a la derecha.
fn section(ui: &mut egui::Ui, title: &str, count: usize, button: Option<(Icon, &str)>) -> bool {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let pressed = button.is_some_and(|(icon, text)| {
                count > 0 && icon_text_button(ui, icon, text, count > 0).clicked()
            });
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
            let used = label(ui.painter(), rect, title, medium(12.5), theme().fg);
            let rest =
                egui::Rect::from_min_max(pos2(rect.min.x + used + 6.0, rect.min.y), rect.max);
            label(
                ui.painter(),
                rest,
                format!("({count})"),
                FontId::proportional(11.5),
                theme().muted(),
            );
            pressed
        })
        .inner
    })
    .inner
}

/// Una fila de archivo. Con el mouse encima (y `enabled`) muestra `buttons` a la derecha.
/// Devuelve si se pulsó la fila y cuál botón.
fn file_row(
    ui: &mut egui::Ui,
    salt: &str,
    file: &FileChange,
    open: bool,
    buttons: &[(Icon, &str)],
    enabled: bool,
) -> (bool, Option<usize>) {
    let (rect, response) = selectable_row(ui, 24.0, open);
    let y = rect.center().y;
    draw_icon(
        ui,
        change_icon(file, true),
        pos2(rect.min.x + 12.0, y),
        theme().secondary(),
    );
    // Se mira el puntero y no `hovered()`: sobre un botón, la fila deja de estar "hovered".
    let shown = enabled && ui.rect_contains_pointer(rect);
    let end = rect.max.x
        - 6.0
        - if shown {
            24.0 * buttons.len() as f32
        } else {
            0.0
        };
    let path_rect =
        egui::Rect::from_min_max(pos2(rect.min.x + 26.0, rect.min.y), pos2(end, rect.max.y));
    label(
        ui.painter(),
        path_rect,
        &file.path,
        FontId::proportional(12.5),
        theme().fg,
    );
    let mut pressed = None;
    if shown {
        for (k, (icon, tip)) in buttons.iter().enumerate() {
            let center = pos2(rect.max.x - 14.0 - 24.0 * k as f32, y);
            let id = ui.make_persistent_id(("archivo", salt, &file.path, k));
            let button = icon_button(
                ui,
                egui::Rect::from_center_size(center, vec2(22.0, 22.0)),
                id,
                *icon,
            );
            if button.on_hover_text(*tip).clicked() {
                pressed = Some(k);
            }
        }
    }
    let response = response.on_hover_text(&file.path);
    // El segundo clic de un doble clic no vuelve a cerrar el diff: abre el editor.
    let clicked = response.clicked() && !response.double_clicked();
    (clicked && pressed.is_none(), pressed)
}

/// Abre en el editor un archivo del repo, si todavía existe.
pub(super) fn open_file(repo: &Path, path: &str) {
    let path = repo.join(path);
    if path.is_file() {
        links::open(Link::File {
            path,
            line: None,
            col: None,
        });
    }
}

/// Las acciones de una pestaña Grafo.
pub(super) struct Actions {
    repo: PathBuf,
    /// La operación en curso: su nombre y por dónde llega el resultado.
    running: Option<(String, Receiver<Done>)>,
    /// La operación en marcha no avisa al terminar (preparar, quitar, resolver).
    quiet: bool,
    /// La última operación que falló y su error completo.
    error: Option<(String, String)>,
    /// La última operación que salió bien y cuándo terminó (se muestra unos segundos).
    done: Option<(String, Instant)>,
    state: State,
    /// Las ramas ya fusionadas que se pueden borrar. Llegan aparte y después del grafo
    /// (`GraphTab::poll`): calcularlas cuesta segundos con muchos worktrees.
    merged: Vec<Merged>,
    /// Los worktrees donde una pestaña tiene una shell (o se está creando uno): ni «Borrar ramas
    /// ya fusionadas» ni «Borrar…» los tocan. Lo pone `app` en cada frame.
    pub(super) in_use: Vec<PathBuf>,
    /// La rama actual; `None` con HEAD suelto.
    current: Option<String>,
    /// El commit de `stash@{0}` con el que se pintó la barra: `Pop` comprueba que siga ahí.
    stash: Option<String>,
    dialog: Option<Dialog>,
    summary: String,
    description: String,
    amend: bool,
    /// Una carpeta donde abrir una terminal (la recoge `app`).
    pub(super) terminal: Option<PathBuf>,
    /// El worktree cuya pestaña hay que enfocar (la recoge `app`).
    pub(super) go_to: Option<PathBuf>,
}

impl Actions {
    pub(super) fn new(repo: PathBuf) -> Self {
        Self {
            repo,
            running: None,
            quiet: false,
            error: None,
            done: None,
            state: State::default(),
            merged: Vec::new(),
            in_use: Vec::new(),
            current: None,
            stash: None,
            dialog: None,
            summary: String::new(),
            description: String::new(),
            amend: false,
            terminal: None,
            go_to: None,
        }
    }

    /// Lo que trajo la última carga.
    pub(super) fn set_state(&mut self, state: State, refs: &Refs) {
        self.current = refs
            .local
            .iter()
            .find(|r| r.current)
            .map(|r| r.name.clone());
        self.stash = refs.stashes.first().map(|s| s.target.clone());
        self.state = state;
    }

    pub(super) fn set_merged(&mut self, merged: Vec<Merged>) {
        self.merged = merged;
    }

    /// (adelante, atrás) de una rama local respecto a su upstream.
    pub(super) fn tracking(&self, branch: &str) -> Option<(u32, u32)> {
        self.state.tracking.get(branch).copied()
    }

    /// Las ramas fusionadas que se pueden borrar: las de un plan en curso no.
    fn deletable(&self, plans: &HashMap<String, Logo>) -> Vec<Merged> {
        deletable(&self.merged, plans, &self.in_use)
    }

    /// Si la rama local ya está fusionada en la actual y se puede borrar.
    pub(super) fn is_merged(&self, branch: &str) -> bool {
        self.merged.iter().any(|m| m.branch == branch)
    }

    /// Cuántas ramas borraría «Borrar ramas ya fusionadas».
    pub(super) fn merged_count(&self, plans: &HashMap<String, Logo>) -> usize {
        self.deletable(plans).len()
    }

    /// Lista las ramas ya fusionadas y pide confirmación para borrarlas.
    pub(super) fn ask_delete_merged(&mut self, plans: &HashMap<String, Logo>) {
        let merged = self.deletable(plans);
        let list: String = (merged.iter())
            .map(|m| match m.worktree {
                Some(_) => tf("\n• {branch} (y su worktree)", &[("branch", &m.branch)]),
                None => tf("\n• {branch}", &[("branch", &m.branch)]),
            })
            .collect();
        let into = self.current.as_deref().unwrap_or("HEAD");
        self.dialog = Some(confirm(
            t("Borrar ramas ya fusionadas"),
            tf(
                "Su trabajo ya está en {into}. Se borran estas ramas locales (las del remoto quedan):\n{list}",
                &[("into", into), ("list", &list)],
            ),
            t("Borrar"),
            text(move |r| crate::agents::delete_merged(r, &merged)),
        ));
    }

    fn idle(&self) -> bool {
        self.running.is_none()
    }

    /// Corre `job` en un hilo. Si ya hay una operación en curso, no hace nada.
    fn start(&mut self, ctx: &egui::Context, label: impl Into<String>, job: Job) {
        if self.running.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (repo, ctx) = (self.repo.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(job(&repo));
            ctx.request_repaint();
        });
        self.error = None;
        self.done = None;
        self.quiet = false;
        self.running = Some((label.into(), rx));
    }

    fn run(
        &mut self,
        ctx: &egui::Context,
        label: impl Into<String>,
        f: impl FnOnce(&Path) -> Result<String, String> + Send + 'static,
    ) {
        self.start(ctx, label, text(f));
    }

    /// Como `run`, pero sin el aviso de «listo» al terminar: lo que se hace a cada rato.
    fn run_quiet(
        &mut self,
        ctx: &egui::Context,
        label: impl Into<String>,
        f: impl FnOnce(&Path) -> Result<String, String> + Send + 'static,
    ) {
        let was_idle = self.running.is_none();
        self.run(ctx, label, f);
        if was_idle {
            self.quiet = true;
        }
    }

    /// Recoge la operación que terminó. Devuelve true si hay que recargar el grafo.
    pub(super) fn poll(&mut self) -> bool {
        let Some((label, rx)) = &self.running else {
            return false;
        };
        let done = match rx.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                Done::Text(Err(t("la operación se interrumpió").into()))
            }
        };
        let label = label.clone();
        self.running = None;
        let mut failed = None;
        let mut success = None;
        match done {
            Done::Text(Ok(_)) => {
                // Lo que se hace a cada rato (preparar, quitar) no necesita aviso.
                if !self.quiet {
                    success = Some(tf("{label}: listo", &[("label", &label)]));
                }
            }
            Done::Text(Err(e)) => failed = Some(e),
            Done::Commit(commit, push) => match commit {
                Ok(output) => {
                    self.summary.clear();
                    self.description.clear();
                    let what = if self.amend {
                        t("Commit corregido")
                    } else {
                        t("Commit")
                    };
                    self.amend = false;
                    let hash = commit_hash(&output).map_or(String::new(), |h| format!(" {h}"));
                    success = Some(match push {
                        Some(Err(e)) => {
                            failed = Some(tf(
                                "El commit quedó hecho, pero el push falló:\n{e}",
                                &[("e", e.as_str())],
                            ));
                            None
                        }
                        Some(Ok(_)) => Some(tf(
                            "{what}{hash} hecho y subido",
                            &[("what", what), ("hash", hash.as_str())],
                        )),
                        None => Some(tf(
                            "{what}{hash} hecho",
                            &[("what", what), ("hash", hash.as_str())],
                        )),
                    })
                    .flatten();
                }
                Err(e) => failed = Some(e),
            },
            Done::Message(Ok(message)) => {
                let (summary, description) = message.split_once('\n').unwrap_or((&message, ""));
                self.summary = summary.trim().to_string();
                self.description = description.trim().to_string();
            }
            Done::Message(Err(e)) => {
                self.amend = false;
                failed = Some(e);
            }
            Done::DeleteBranch(_, Ok(_)) => {}
            Done::DeleteBranch(name, Err(e)) => {
                let body = tf(
                    "{e}\n\nSi la borras igual, se pierden los commits que no estén en otra rama.",
                    &[("e", e.as_str())],
                );
                let title = tf("Forzar el borrado de {name}", &[("name", name.as_str())]);
                let job = text(move |r| git_ops::delete_branch(r, &name, true));
                self.dialog = Some(confirm(title, body, t("Borrar igual"), job));
            }
            Done::Switch(name, Ok(_)) => {
                let label = tf("Checkout de {branch}", &[("branch", shown(&name))]);
                success = Some(tf("{label}: listo", &[("label", &label)]));
            }
            Done::Switch(name, Err(Blocked::Worktree(path))) => {
                let key = crate::paths::key(&path);
                if self.in_use.iter().any(|p| crate::paths::key(p) == key) {
                    self.go_to = Some(path);
                } else {
                    self.dialog = Some(confirm(
                        tf("{branch} está en otro worktree", &[("branch", &name)]),
                        tf(
                            "Git no abre una rama en dos lugares a la vez. Esta ya está abierta en:\n{path}",
                            &[("path", &path.display().to_string())],
                        ),
                        t("Abrir una terminal ahí"),
                        Box::new(move |_: &Path| Done::Terminal(path)),
                    ));
                }
            }
            Done::Switch(name, Err(Blocked::Changes(files))) => {
                let to = shown(&name).to_string();
                self.dialog = Some(confirm(
                    tf("Guardar cambios y cambiar a {name}", &[("name", &to)]),
                    tf(
                        "Cambiar a {name} pisaría lo que tienes sin commitear en:\n{files}\n\nOrion puede guardar todos tus cambios en un stash y cambiar. Quedan ahí para aplicarlos cuando quieras.",
                        &[("name", &to), ("files", &files.join("\n"))],
                    ),
                    t("Guardar en un stash y cambiar"),
                    text(move |r| git_ops::stash_and_switch(r, &name)),
                ));
            }
            Done::Switch(_, Err(Blocked::Pull(e) | Blocked::Other(e))) => failed = Some(e),
            Done::Terminal(path) => self.terminal = Some(path),
            Done::Pr(result) => match &mut self.dialog {
                Some(Dialog::Pr(form)) => match result {
                    Ok(url) => form.link = Some(url),
                    Err(e) => form.error = Some(e),
                },
                _ => failed = result.err().map(|(e, _)| e),
            },
        }
        if let Some(e) = failed {
            self.error = Some((label, e));
        } else if let Some(text) = success {
            self.done = Some((text, Instant::now()));
        }
        true
    }

    /// La barra de acciones. `selected` = el commit elegido (para crear una rama ahí).
    pub(super) fn bar(&mut self, ui: &mut egui::Ui, selected: Option<&str>) {
        let ctx = ui.ctx().clone();
        let idle = self.idle();
        let branch = self.current.clone();
        let upstream = branch
            .as_ref()
            .is_some_and(|b| self.state.tracking.contains_key(b));
        let status = &self.state.status;
        let dirty = !status.staged.is_empty() || !status.unstaged.is_empty();
        // Cuánto va adelante y atrás la rama actual: se ve en los botones, como en GitKraken.
        let (ahead, behind) = branch
            .as_ref()
            .and_then(|b| self.state.tracking.get(b).copied())
            .unwrap_or_default();
        let count = |text: &str, arrow: char, n: u32| {
            if n > 0 {
                format!("{text} {arrow}{n}")
            } else {
                text.to_string()
            }
        };
        ui.horizontal(|ui| {
            if icon_text_button(ui, Icon::Refresh, t("Fetch"), idle).clicked() && idle {
                self.run(&ctx, t("Fetch"), git_ops::fetch);
            }

            let pull = icon_text_button(
                ui,
                Icon::ArrowBarToDown,
                &count(t("Pull"), '↓', behind),
                idle,
            )
            .on_hover_text(match behind {
                0 => t("Traer los commits nuevos del remoto").to_string(),
                n => tf(
                    "El remoto tiene {n} commit(s) que no tienes",
                    &[("n", &n.to_string())],
                ),
            });
            if idle {
                egui::Popup::menu(&pull).show(|ui| {
                    if item(
                        ui,
                        Icon::ArrowBarToDown,
                        t("Pull (solo fast-forward)"),
                        true,
                    ) {
                        self.run(&ctx, t("Pull"), |r| git_ops::pull(r, PullMode::FastForward));
                    }
                    if item(ui, Icon::GitMerge, t("Pull con rebase"), true) {
                        self.run(&ctx, t("Pull con rebase"), |r| {
                            git_ops::pull(r, PullMode::Rebase)
                        });
                    }
                });
            }

            let push = icon_text_button(
                ui,
                Icon::ArrowBarUp,
                &count(t("Push"), '↑', ahead),
                idle && branch.is_some(),
            )
            .on_hover_text(match ahead {
                0 => t("Subir tu rama al remoto").to_string(),
                n => tf("Tienes {n} commit(s) sin subir", &[("n", &n.to_string())]),
            });
            if let (true, Some(b)) = (idle, &branch) {
                egui::Popup::menu(&push).show(|ui| {
                    if !upstream {
                        let text = tf(
                            "{b} no tiene upstream: se sube a origin y queda configurado.",
                            &[("b", b.as_str())],
                        );
                        popmenu::note(ui, &text);
                    }
                    if item(ui, Icon::ArrowBarUp, &tf("Push de {b}", &[("b", b.as_str())]), true) {
                        let b = b.clone();
                        self.run(&ctx, t("Push"), move |r| git_ops::push(r, &b, false));
                    }
                    if item(ui, Icon::AlertTriangle, t("Push con force-with-lease…"), true) {
                        let name = b.clone();
                        let job = text(move |r| git_ops::push(r, &name, true));
                        self.dialog = Some(confirm(
                            tf("Push forzado de {b}", &[("b", b.as_str())]),
                            t("Reemplaza la rama del remoto por la tuya. Si alguien subió commits \
                             que no tienes, git lo rechaza (force-with-lease); si no, lo que \
                             había en el remoto y no está en tu rama se pierde."),
                            t("Push forzado"),
                            job,
                        ));
                    }
                });
            }
            if branch.is_some() && !upstream {
                let (rect, _) = ui.allocate_exact_size(vec2(80.0, 24.0), Sense::hover());
                label(
                    ui.painter(),
                    rect,
                    t("sin upstream"),
                    FontId::proportional(11.5),
                    theme().ansi[3],
                );
            }

            if icon_text_button(ui, Icon::GitBranch, t("Rama"), idle).clicked() && idle {
                let at = selected.unwrap_or("HEAD").to_string();
                self.dialog = Some(Dialog::Name {
                    kind: NameKind::Branch(at),
                    value: String::new(),
                    checkout: true,
                });
            }
            if icon_text_button(ui, Icon::Archive, t("Stash"), idle && dirty).clicked()
                && idle
                && dirty
            {
                self.run(&ctx, t("Stash"), |r| git_ops::stash_push(r, None));
            }
            let pop = idle && self.stash.is_some();
            if icon_text_button(ui, Icon::PackageExport, t("Pop"), pop).clicked()
                && pop
                && let Some(hash) = self.stash.clone()
            {
                self.run(&ctx, t("Pop"), move |r| {
                    git_ops::stash_check(r, 0, &hash).and_then(|()| git_ops::stash_pop(r, 0))
                });
            }
            let pr = branch.is_some();
            if icon_text_button(ui, Icon::GitPullRequest, t("Crear PR"), pr).clicked() && pr {
                self.open_pr();
            }
            if let Some((label_text, _)) = &self.running {
                ui.spinner();
                let (rect, _) = ui.allocate_exact_size(vec2(160.0, 24.0), Sense::hover());
                label(
                    ui.painter(),
                    rect,
                    format!("{label_text}…"),
                    FontId::proportional(12.0),
                    theme().muted(),
                );
            }
        });
    }

    /// Abre el formulario de PR ya escrito: la base es la rama por defecto del remoto; con un
    /// solo commit, el título y la descripción son los suyos; con varios, la descripción los
    /// lista. Si la rama no está al día en el remoto, se sube antes.
    /// ponytail: las dos lecturas de git corren en el hilo de la ventana (tardan poco); en un
    /// repo enorme convendría pedirlas en un hilo y rellenar el formulario al llegar.
    fn open_pr(&mut self) {
        let Some(head) = self.current.clone() else {
            return;
        };
        let base = git_ops::default_branch(&self.repo).unwrap_or_else(|| "main".into());
        let commits = git_ops::commits_since(&self.repo, &base, &head);
        let (title, body) = pr_text(&commits, &self.state.subject);
        let push = self
            .state
            .tracking
            .get(&head)
            .is_none_or(|&(ahead, _)| ahead > 0);
        self.dialog = Some(Dialog::Pr(PrForm {
            title,
            body,
            base,
            head,
            push,
            link: None,
            error: None,
        }));
    }

    /// El error de la última operación, entero, con un botón para cerrarlo.
    pub(super) fn messages(&mut self, ui: &mut egui::Ui) {
        if let Some((text, when)) = &self.done {
            let left = NOTICE_FOR.saturating_sub(when.elapsed());
            if left.is_zero() {
                self.done = None;
            } else {
                ui.ctx().request_repaint_after(left);
                let green = theme().ansi[2];
                egui::Frame::new()
                    .fill(green.gamma_multiply(0.12))
                    .stroke(egui::Stroke::new(1.0, green.gamma_multiply(0.5)))
                    .corner_radius(RADIUS)
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        let (rect, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                        draw_icon(
                            ui,
                            Icon::Check,
                            pos2(rect.min.x + 9.0, rect.center().y),
                            green,
                        );
                        let rect =
                            egui::Rect::from_min_max(pos2(rect.min.x + 24.0, rect.min.y), rect.max);
                        label(ui.painter(), rect, text, medium(12.5), theme().fg);
                    });
            }
        }
        let Some((what, error)) = &self.error else {
            return;
        };
        let red = theme().ansi[1];
        let mut close = false;
        egui::Frame::new()
            .fill(red.gamma_multiply(0.12))
            .stroke(egui::Stroke::new(1.0, red.gamma_multiply(0.6)))
            .corner_radius(RADIUS)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
                draw_icon(
                    ui,
                    Icon::AlertTriangle,
                    pos2(rect.min.x + 9.0, rect.center().y),
                    red,
                );
                let close_rect = egui::Rect::from_center_size(
                    pos2(rect.max.x - 11.0, rect.center().y),
                    vec2(22.0, 22.0),
                );
                let title = egui::Rect::from_min_max(
                    pos2(rect.min.x + 24.0, rect.min.y),
                    pos2(close_rect.min.x - 4.0, rect.max.y),
                );
                label(
                    ui.painter(),
                    title,
                    tf("{what} falló", &[("what", what.as_str())]),
                    medium(12.5),
                    theme().fg,
                );
                let id = ui.make_persistent_id("cerrar-error-git");
                close = icon_button(ui, close_rect, id, Icon::Close)
                    .on_hover_text(t("Cerrar"))
                    .clicked();
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| {
                        let text = RichText::new(error).monospace().color(theme().fg);
                        ui.add(egui::Label::new(text).wrap().selectable(true));
                    });
            });
        if close {
            self.error = None;
        }
    }

    /// Sobre la lista, si hay un merge, rebase, cherry-pick o revert a medias.
    pub(super) fn conflict_band(&mut self, ui: &mut egui::Ui) {
        let Some(op) = self.state.status.in_progress else {
            return;
        };
        let ctx = ui.ctx().clone();
        let idle = self.idle();
        let n = self.state.status.conflicted.len();
        let yellow = theme().ansi[3];
        egui::Frame::new()
            .fill(yellow.gamma_multiply(0.12))
            .stroke(egui::Stroke::new(1.0, yellow.gamma_multiply(0.6)))
            .corner_radius(RADIUS)
            .inner_margin(egui::Margin::symmetric(8, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_text_button(ui, Icon::Check, t("Continuar"), idle).clicked() && idle
                        {
                            self.run(
                                &ctx,
                                tf("Continuar el {op}", &[("op", &op_name(op).to_lowercase())]),
                                move |r| git_ops::continue_op(r, op),
                            );
                        }
                        if icon_text_button(ui, Icon::Close, t("Abortar"), idle).clicked() && idle {
                            let name = op_name(op).to_lowercase();
                            self.dialog = Some(confirm(
                                tf("Abortar el {name}", &[("name", &name)]),
                                t(
                                    "Todo vuelve a como estaba antes de empezar: se pierden los \
                                 conflictos que ya resolviste. No se puede deshacer.",
                                ),
                                t("Abortar"),
                                text(move |r| git_ops::abort(r, op)),
                            ));
                        }
                        let (rect, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
                        draw_icon(
                            ui,
                            Icon::AlertTriangle,
                            pos2(rect.min.x + 9.0, rect.center().y),
                            yellow,
                        );
                        let text = if n == 1 {
                            tf(
                                "{op} en curso · {n} conflicto",
                                &[("op", op_name(op)), ("n", &n.to_string())],
                            )
                        } else {
                            tf(
                                "{op} en curso · {n} conflictos",
                                &[("op", op_name(op)), ("n", &n.to_string())],
                            )
                        };
                        let rect =
                            egui::Rect::from_min_max(pos2(rect.min.x + 24.0, rect.min.y), rect.max);
                        label(ui.painter(), rect, text, medium(12.5), theme().fg);
                    });
                });
            });
    }

    /// Prepara un bloque de un diff, o con `reverse` lo quita de lo preparado.
    pub(super) fn apply_hunk(&mut self, ctx: &egui::Context, patch: String, reverse: bool) {
        let what = if reverse {
            t("Quitar bloque")
        } else {
            t("Preparar bloque")
        };
        self.run_quiet(ctx, what, move |r| git_ops::apply_hunk(r, &patch, reverse));
    }

    pub(super) fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    pub(super) fn busy(&self) -> bool {
        !self.idle()
    }

    /// El panel derecho del WIP: conflictos, sin preparar, preparados y el mensaje.
    /// `open` = el archivo cuyo diff se ve: (si es lo preparado, ruta). Devuelve el pulsado.
    pub(super) fn commit_panel(
        &mut self,
        ui: &mut egui::Ui,
        open: Option<(bool, &str)>,
    ) -> Option<(bool, String)> {
        let ctx = ui.ctx().clone();
        let idle = self.idle();
        // Antes de los campos de texto, para que el Enter no entre como salto de línea.
        let enter = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
        let status = self.state.status.clone();
        let mut clicked = None;

        if !status.conflicted.is_empty() {
            section(ui, t("En conflicto"), status.conflicted.len(), None);
            for path in &status.conflicted {
                let file = FileChange {
                    path: path.clone(),
                    ..Default::default()
                };
                let shown = open == Some((false, path.as_str()));
                if file_row(ui, "conflicto", &file, shown, &[], false).0 {
                    clicked = Some((false, path.clone()));
                }
                // Con `wrapped`, si el panel es angosto los botones bajan de línea en vez de
                // ensanchar el panel.
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(20.0);
                    let mine = icon_text_button(ui, Icon::Check, t("Usar el mío"), idle).clicked();
                    let theirs =
                        icon_text_button(ui, Icon::GitMerge, t("Usar el de ellos"), idle).clicked();
                    if idle && (mine || theirs) {
                        let ours = take_ours(status.in_progress, mine);
                        let path = path.clone();
                        self.run_quiet(
                            &ctx,
                            tf("Resolver {path}", &[("path", path.as_str())]),
                            move |r| git_ops::take(r, &path, ours),
                        );
                    }
                    if icon_text_button(ui, Icon::ExternalLink, t("Abrir en editor"), true)
                        .clicked()
                    {
                        links::open(Link::File {
                            path: self.repo.join(path),
                            line: None,
                            col: None,
                        });
                    }
                });
            }
            ui.add_space(8.0);
        }

        let all = |files: &[FileChange]| files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
        if section(
            ui,
            t("Sin preparar"),
            status.unstaged.len(),
            Some((Icon::Plus, t("Preparar todo"))),
        ) && idle
        {
            let paths = all(&status.unstaged);
            self.run_quiet(&ctx, t("Preparar todo"), move |r| git_ops::stage(r, &paths));
        }
        let buttons = [(Icon::Plus, t("Preparar")), (Icon::Trash, t("Descartar…"))];
        for file in &status.unstaged {
            let shown = open == Some((false, file.path.as_str()));
            let (row, button) = file_row(ui, "sin-preparar", file, shown, &buttons, idle);
            self.open_on_double_click(ui, &file.path);
            let paths = vec![file.path.clone()];
            match button {
                Some(0) => self.run_quiet(
                    &ctx,
                    tf("Preparar {path}", &[("path", file.path.as_str())]),
                    move |r| git_ops::stage(r, &paths),
                ),
                Some(_) => {
                    let job = text(move |r| git_ops::discard(r, &paths));
                    self.dialog = Some(confirm(
                        tf("Descartar {path}", &[("path", file.path.as_str())]),
                        t(
                            "Se pierden los cambios sin preparar de este archivo (si es nuevo, se \
                         borra). No se puede deshacer.",
                        ),
                        t("Descartar"),
                        job,
                    ));
                }
                None if row => clicked = Some((false, file.path.clone())),
                None => {}
            }
        }
        ui.add_space(8.0);
        if section(
            ui,
            t("Preparados"),
            status.staged.len(),
            Some((Icon::Close, t("Quitar todo"))),
        ) && idle
        {
            let paths = all(&status.staged);
            self.run_quiet(&ctx, t("Quitar todo"), move |r| git_ops::unstage(r, &paths));
        }
        for file in &status.staged {
            let shown = open == Some((true, file.path.as_str()));
            let buttons = [(Icon::Close, t("Quitar"))];
            let (row, button) = file_row(ui, "preparado", file, shown, &buttons, idle);
            self.open_on_double_click(ui, &file.path);
            if button.is_some() {
                let paths = vec![file.path.clone()];
                self.run_quiet(
                    &ctx,
                    tf("Quitar {path}", &[("path", file.path.as_str())]),
                    move |r| git_ops::unstage(r, &paths),
                );
            } else if row {
                clicked = Some((true, file.path.clone()));
            }
        }

        ui.add_space(10.0);
        ui.separator();
        // El tipo de cambio (conventional commits): un clic lo pone al principio del resumen.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let current = commit_type(&self.summary);
            for (kind, what) in COMMIT_TYPES {
                if pill(ui, kind, current == Some(kind))
                    .on_hover_text(t(what))
                    .clicked()
                {
                    self.summary = with_commit_type(&self.summary, kind);
                }
            }
        });
        ui.add_space(4.0);
        let n = self.summary.chars().count();
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(&mut self.summary)
                .hint_text(t("Resumen: qué cambia, en una línea"))
                // El contador (28) y el espacio entre los dos.
                .desired_width(
                    (ui.available_width() - 28.0 - ui.spacing().item_spacing.x).max(40.0),
                );
            ui.add(edit);
            let (rect, _) = ui.allocate_exact_size(vec2(28.0, 22.0), Sense::hover());
            label(
                ui.painter(),
                rect,
                n.to_string(),
                FontId::proportional(11.5),
                summary_color(n),
            );
        });
        let description = egui::TextEdit::multiline(&mut self.description)
            .hint_text(t(
                "Descripción: por qué cambia y qué hay que saber para revisarlo",
            ))
            .desired_rows(5)
            .desired_width(f32::INFINITY);
        ui.add(description);
        let long = long_lines(&self.description);
        if long > 0 {
            ui.horizontal_wrapped(|ui| {
                let text = match long {
                    1 => tf(
                        "1 línea pasa de {w} caracteres",
                        &[("w", &WRAP.to_string())],
                    ),
                    n => tf(
                        "{n} líneas pasan de {w} caracteres",
                        &[("n", &n.to_string()), ("w", &WRAP.to_string())],
                    ),
                };
                ui.label(RichText::new(text).size(11.5).color(theme().ansi[3]));
                let fix = icon_text_button(
                    ui,
                    Icon::Font,
                    &tf("Ajustar a {w}", &[("w", &WRAP.to_string())]),
                    true,
                );
                if fix
                    .on_hover_text(t(
                        "Corta las líneas largas en palabras, sin juntar las cortas",
                    ))
                    .clicked()
                {
                    self.description = wrap_message(&self.description);
                }
            });
        }
        let was = self.amend;
        toggle(ui, t("Amend"), &mut self.amend).on_hover_text(t("Cambia el último commit"));
        if self.amend && !was {
            if idle {
                self.start(
                    &ctx,
                    t("Leer el último commit"),
                    Box::new(|r: &Path| {
                        Done::Message(crate::agents::git(r, &["log", "-1", "--format=%B"]))
                    }),
                );
            } else {
                self.amend = false;
            }
        }
        let ready =
            idle && !self.summary.trim().is_empty() && (!status.staged.is_empty() || self.amend);
        let can_push = ready && self.current.is_some();
        ui.horizontal_wrapped(|ui| {
            let commit = icon_text_button(ui, Icon::GitCommit, t("Commit"), ready).clicked();
            let push =
                icon_text_button(ui, Icon::ArrowBarUp, t("Commit y push"), can_push).clicked();
            ui.weak(keys!("+Enter"));
            if ready && (commit || enter) {
                self.commit(&ctx, false);
            } else if can_push && push {
                self.commit(&ctx, true);
            }
        });
        clicked
    }

    /// Doble clic en la fila recién dibujada (la de `path`): se abre en el editor.
    fn open_on_double_click(&self, ui: &egui::Ui, path: &str) {
        let last = ui.min_rect();
        let row = egui::Rect::from_min_max(pos2(last.min.x, last.max.y - 24.0), last.max);
        let double = ui.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
        });
        if double && ui.rect_contains_pointer(row) {
            open_file(&self.repo, path);
        }
    }

    fn commit(&mut self, ctx: &egui::Context, push: bool) {
        let (summary, description) = (self.summary.trim(), self.description.trim());
        let message = if description.is_empty() {
            summary.to_string()
        } else {
            format!("{summary}\n\n{description}")
        };
        let amend = self.amend;
        let branch = self.current.clone().filter(|_| push);
        let label = if push {
            t("Commit y push")
        } else {
            t("Commit")
        };
        self.start(
            ctx,
            label,
            Box::new(move |r: &Path| {
                let commit = git_ops::commit(r, &message, amend);
                let push = match (&commit, branch) {
                    (Ok(_), Some(b)) => Some(git_ops::push(r, &b, false)),
                    _ => None,
                };
                Done::Commit(commit, push)
            }),
        );
    }

    /// El menú de clic derecho de un commit.
    pub(super) fn commit_menu(&mut self, ui: &mut egui::Ui, id: &str) {
        let ctx = ui.ctx().clone();
        let idle = self.idle();
        let (id, name) = (id.to_string(), short(id).to_string());
        if item(ui, Icon::Check, t("Checkout…"), idle) {
            self.ask_checkout(&id);
        }
        if item(ui, Icon::GitBranch, t("Crear rama aquí…"), idle) {
            self.dialog = Some(Dialog::Name {
                kind: NameKind::Branch(id.clone()),
                value: String::new(),
                checkout: true,
            });
        }
        if item(ui, Icon::Tag, t("Crear tag aquí…"), idle) {
            self.dialog = Some(Dialog::Name {
                kind: NameKind::Tag(id.clone()),
                value: String::new(),
                checkout: false,
            });
        }
        popmenu::separator(ui);
        if item(ui, Icon::GitCherryPick, t("Cherry-pick"), idle) {
            let rev = id.clone();
            self.run(
                &ctx,
                tf("Cherry-pick de {name}", &[("name", &name)]),
                move |r| git_ops::cherry_pick(r, &rev),
            );
        }
        if item(ui, Icon::ArrowBackUp, t("Revert"), idle) {
            let rev = id.clone();
            self.run(&ctx, tf("Revert de {name}", &[("name", &name)]), move |r| {
                git_ops::revert(r, &rev)
            });
        }
        popmenu::separator(ui);
        let branch = self.current.clone().unwrap_or_else(|| "HEAD".into());
        for (mode, text_mode) in [(ResetMode::Soft, "soft"), (ResetMode::Mixed, "mixed")] {
            if item(
                ui,
                Icon::ArrowBackUp,
                &tf(
                    "Reset {mode} de {branch} aquí",
                    &[("mode", text_mode), ("branch", branch.as_str())],
                ),
                idle,
            ) {
                let rev = id.clone();
                self.run(&ctx, format!("Reset {text_mode}"), move |r| {
                    git_ops::reset(r, &rev, mode)
                });
            }
        }
        if item(
            ui,
            Icon::AlertTriangle,
            &tf(
                "Reset hard de {branch} aquí…",
                &[("branch", branch.as_str())],
            ),
            idle,
        ) {
            let rev = id.clone();
            self.dialog = Some(confirm(
                tf(
                    "Reset hard de {branch} a {name}",
                    &[("branch", branch.as_str()), ("name", &name)],
                ),
                t(
                    "Se pierden todos los cambios sin commitear (preparados o no) y los commits de \
                 la rama posteriores a este. No se puede deshacer.",
                ),
                "Reset hard",
                text(move |r| git_ops::reset(r, &rev, ResetMode::Hard)),
            ));
        }
        popmenu::separator(ui);
        if item(ui, Icon::Copy, t("Copiar hash"), true) {
            ctx.copy_text(id);
        }
    }

    /// Se cambia a una rama (doble clic): local, o remota, que usa su local (la crea si
    /// falta) y hace pull.
    /// No mira si ya es la rama actual: ese dato puede venir de una carga vieja, y a git le da
    /// lo mismo un checkout a la rama en que ya está.
    pub(super) fn checkout(&mut self, ctx: &egui::Context, branch: &str) {
        let label = tf("Checkout de {branch}", &[("branch", branch)]);
        self.start(ctx, label, switch(branch));
    }

    /// Pide confirmación para cambiarse a un commit sin rama.
    pub(super) fn ask_checkout(&mut self, id: &str) {
        if self.idle() {
            self.dialog = Some(confirm(
                tf("Checkout de {name}", &[("name", short(id))]),
                t(
                    "HEAD queda suelto (detached): los commits que hagas ahí no quedan en ninguna \
                 rama hasta que crees una.",
                ),
                t("Checkout"),
                switch(id),
            ));
        }
    }

    /// Pregunta a cuál de estas ramas, todas en el mismo commit, cambiarse.
    pub(super) fn pick_checkout(&mut self, branches: Vec<String>) {
        if self.idle() {
            self.dialog = Some(Dialog::Pick {
                branches,
                picked: None,
            });
        }
    }

    /// El menú de clic derecho de una ref.
    pub(super) fn ref_menu(&mut self, ui: &mut egui::Ui, target: &Target) {
        let ctx = ui.ctx().clone();
        let idle = self.idle();
        match target {
            Target::Local(name) => {
                let current = self.current.as_deref() == Some(name.as_str());
                let other = idle && !current && self.current.is_some();
                let into = self.current.clone().unwrap_or_default();
                if item(ui, Icon::Check, t("Checkout"), idle && !current) {
                    self.checkout(&ctx, name);
                }
                if item(
                    ui,
                    Icon::GitMerge,
                    &tf("Fusionar en {into}", &[("into", into.as_str())]),
                    other,
                ) {
                    let n = name.clone();
                    self.run(
                        &ctx,
                        tf("Merge de {name}", &[("name", name.as_str())]),
                        move |r| git_ops::merge(r, &n),
                    );
                }
                if item(
                    ui,
                    Icon::GitBranch,
                    &tf(
                        "Rebase de {into} sobre {name}",
                        &[("into", into.as_str()), ("name", name.as_str())],
                    ),
                    other,
                ) {
                    let n = name.clone();
                    self.run(
                        &ctx,
                        tf("Rebase sobre {name}", &[("name", name.as_str())]),
                        move |r| git_ops::rebase(r, &n),
                    );
                }
                popmenu::separator(ui);
                if item(ui, Icon::ArrowBarUp, t("Push"), idle) {
                    let n = name.clone();
                    self.run(&ctx, tf("Push de {b}", &[("b", name.as_str())]), move |r| {
                        git_ops::push(r, &n, false)
                    });
                }
                let pr = if current {
                    t("Crear PR…")
                } else {
                    t("Crear PR (solo de la rama actual)")
                };
                if item(ui, Icon::GitPullRequest, pr, current) {
                    self.open_pr();
                }
                popmenu::separator(ui);
                if item(ui, Icon::Font, t("Renombrar…"), idle) {
                    self.dialog = Some(Dialog::Name {
                        kind: NameKind::Rename(name.clone()),
                        value: name.clone(),
                        checkout: false,
                    });
                }
                if item(ui, Icon::Trash, t("Borrar…"), idle && !current) {
                    let n = name.clone();
                    let in_use = self.in_use.clone();
                    self.dialog = Some(confirm(
                        tf("Borrar la rama {name}", &[("name", name)]),
                        t(
                            "Se borra la rama local (la del remoto queda). Si está abierta en un \
                         worktree de un agente sin cambios sin guardar, también se quita.",
                        ),
                        t("Borrar"),
                        Box::new(move |r: &Path| {
                            let result = crate::agents::free_branch(r, &n, &in_use)
                                .and_then(|_| git_ops::delete_branch(r, &n, false));
                            Done::DeleteBranch(n, result)
                        }),
                    ));
                }
            }
            Target::Remote(name) => {
                if item(
                    ui,
                    Icon::GitBranch,
                    t("Crear la rama local que la sigue"),
                    idle,
                ) {
                    let n = name.clone();
                    self.run(
                        &ctx,
                        tf("Seguir {name}", &[("name", name.as_str())]),
                        move |r| git_ops::track(r, &n),
                    );
                }
                if item(ui, Icon::Trash, t("Borrar la rama remota…"), idle) {
                    let n = name.clone();
                    self.dialog = Some(confirm(
                        tf("Borrar {name} del remoto", &[("name", name)]),
                        t("Se borra la rama en el servidor, para todos."),
                        t("Borrar"),
                        text(move |r| git_ops::delete_remote_branch(r, &n)),
                    ));
                }
            }
            Target::Tag(name) => {
                if item(ui, Icon::Trash, t("Borrar tag"), idle) {
                    let n = name.clone();
                    self.run(
                        &ctx,
                        tf("Borrar el tag {name}", &[("name", name.as_str())]),
                        move |r| git_ops::delete_tag(r, &n),
                    );
                }
            }
            Target::Stash(stash, hash) => {
                let Some(i) = stash_index(stash) else {
                    return;
                };
                // Antes de tocarlo se comprueba que ese número siga siendo el mismo stash.
                let on = |op: fn(&Path, usize) -> Result<String, String>| {
                    let hash = hash.clone();
                    move |r: &Path| git_ops::stash_check(r, i, &hash).and_then(|()| op(r, i))
                };
                if item(ui, Icon::PackageExport, t("Aplicar"), idle) {
                    self.run(&ctx, t("Aplicar el stash"), on(git_ops::stash_apply));
                }
                if item(ui, Icon::Archive, t("Pop"), idle) {
                    self.run(&ctx, t("Pop del stash"), on(git_ops::stash_pop));
                }
                if item(ui, Icon::Trash, t("Borrar…"), idle) {
                    self.dialog = Some(confirm(
                        tf("Borrar {stash}", &[("stash", &format!("stash@{{{i}}}"))]),
                        tf(
                            "Se pierden los cambios guardados en este stash:\n{stash}",
                            &[("stash", stash.as_str())],
                        ),
                        t("Borrar"),
                        text(on(git_ops::stash_drop)),
                    ));
                }
            }
            Target::Worktree(path) => {
                if item(ui, Icon::Terminal, t("Abrir una terminal aquí"), true) {
                    self.terminal = Some(path.clone());
                }
            }
        }
    }

    /// El diálogo abierto, si hay uno, con el aspecto de las demás ventanas de Orion. Escape o
    /// un clic afuera lo cierran.
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let idle = self.idle();
        let Some(dialog) = &mut self.dialog else {
            // Cerrado, la entrada vuelve a cero: el próximo diálogo también entra animado.
            overlay::visible(ctx, "grafo-dialogo", false);
            return;
        };
        let escape = !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let (title, subtitle) = match &*dialog {
            Dialog::Confirm { title, .. } => (title.clone(), String::new()),
            Dialog::Name { kind, .. } => match kind {
                NameKind::Branch(at) => (t("Rama nueva").into(), at_text(at)),
                NameKind::Tag(at) => (t("Tag nuevo").into(), at_text(at)),
                NameKind::Rename(old) => (
                    tf("Renombrar {old}", &[("old", old.as_str())]),
                    String::new(),
                ),
            },
            Dialog::Pick { .. } => (t("¿A qué rama te cambias?").into(), String::new()),
            Dialog::Pr(form) => (
                tf("Pull request de {head}", &[("head", form.head.as_str())]),
                format!("{} → {}", form.head, form.base.trim()),
            ),
        };
        let mut state = DialogState {
            dialog,
            idle,
            run: None,
            close: escape,
        };
        let shown = overlay::show(
            ctx,
            "grafo-dialogo",
            true,
            WIDTH,
            overlay::SHEET_TOP,
            |ui| {
                let top = overlay::header(ui, &title, &subtitle, t("Cancelar (Esc)"));
                state.close |= top.close;
                overlay::divider(ui);
                let id = egui::Id::unique("grafo-dialogo: cuerpo");
                overlay::body_and_footer(
                    ui,
                    id,
                    overlay::SHEET_TOP,
                    &mut state,
                    dialog_body,
                    dialog_footer,
                );
            },
        );
        let DialogState { run, close, .. } = state;
        let mut close = close || shown.is_some_and(|s| s.clicked_outside);
        let mut run = run;
        if let Some(Dialog::Pick { picked, .. }) = &self.dialog
            && let Some(branch) = picked
        {
            let label = tf("Checkout de {branch}", &[("branch", branch)]);
            (run, close) = (Some((label, switch(branch))), true);
        }
        // El formulario de PR sigue abierto mientras gh trabaja: ahí se muestra el link.
        let keep = matches!(self.dialog, Some(Dialog::Pr(_))) && run.is_some();
        if let Some((label, job)) = run {
            self.start(ctx, label, job);
        }
        if close && !keep {
            self.dialog = None;
        }
    }
}

/// El ancho de los diálogos del Grafo: son cortos, más angostos que las otras ventanas.
const WIDTH: f32 = 460.0;

/// Lo que comparten el cuerpo y el pie de un diálogo.
struct DialogState<'a> {
    dialog: &'a mut Dialog,
    /// No hay otra operación de git en marcha.
    idle: bool,
    run: Option<(String, Job)>,
    close: bool,
}

/// "En main" (o el commit corto) debajo del título de una rama o un tag nuevos.
fn at_text(at: &str) -> String {
    tf(
        "En {at}",
        &[("at", if at == "HEAD" { "HEAD" } else { short(at) })],
    )
}

fn dialog_body(ui: &mut egui::Ui, state: &mut DialogState) {
    match &mut *state.dialog {
        Dialog::Confirm { text, .. } => overlay::paragraph(ui, text, overlay::dim_text()),
        Dialog::Name {
            kind,
            value,
            checkout,
        } => {
            let id = egui::Id::unique("grafo-dialogo: nombre");
            let edit = egui::TextEdit::singleline(value).hint_text(t("Nombre"));
            overlay::field(ui, id, edit).request_focus();
            if let NameKind::Branch(_) = kind {
                toggle(ui, t("Cambiarse a la rama"), checkout);
            }
        }
        Dialog::Pick { branches, picked } => {
            for branch in branches {
                if icon_text_button(ui, Icon::GitBranch, branch, state.idle).clicked() {
                    *picked = Some(branch.clone());
                }
            }
        }
        Dialog::Pr(form) => {
            overlay::field_label(ui, t("Título"));
            let id = egui::Id::unique("pr: título");
            overlay::field(ui, id, egui::TextEdit::singleline(&mut form.title));
            overlay::field_label(ui, t("Descripción"));
            let id = egui::Id::unique("pr: descripción");
            let body = egui::TextEdit::multiline(&mut form.body).desired_rows(5);
            overlay::field(ui, id, body);
            overlay::field_label(ui, t("Rama base"));
            let id = egui::Id::unique("pr: base");
            overlay::field(ui, id, egui::TextEdit::singleline(&mut form.base));
            let push = tf(
                "Subir {head} antes de crear el PR",
                &[("head", form.head.as_str())],
            );
            toggle(ui, &push, &mut form.push).on_hover_text(t(
                "GitHub solo puede abrir el PR si la rama está en el remoto",
            ));
            if let Some(link) = &form.link {
                overlay::field_label(ui, t("PR creado"));
                ui.add(egui::Label::new(RichText::new(link).monospace()).selectable(true));
                if icon_text_button(ui, Icon::ExternalLink, t("Abrir en el navegador"), true)
                    .clicked()
                {
                    links::open(Link::Url(link.clone()));
                }
            }
            if let Some((error, compare)) = &form.error {
                let text = RichText::new(error).monospace().color(theme().ansi[1]);
                ui.add(egui::Label::new(text).wrap().selectable(true));
                match compare {
                    Some(url) => {
                        overlay::paragraph(
                            ui,
                            t("Puedes abrirlo a mano en GitHub:"),
                            overlay::dim_text(),
                        );
                        if icon_text_button(ui, Icon::ExternalLink, t("Abrir la comparación"), true)
                            .clicked()
                        {
                            links::open(Link::Url(url.clone()));
                        }
                    }
                    None if error.contains("GitHub") => overlay::paragraph(
                        ui,
                        t("origin no es un repo de GitHub: no hay página para abrirlo a mano."),
                        overlay::dim_text(),
                    ),
                    None => {}
                }
            }
        }
    }
}

/// Cancelar a la izquierda y la acción a la derecha, como en las demás ventanas.
fn dialog_footer(ui: &mut egui::Ui, state: &mut DialogState) {
    let idle = state.idle;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(overlay::PAD, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                let cancel = match &*state.dialog {
                    Dialog::Pr(form) if form.link.is_some() => t("Cerrar"),
                    _ => t("Cancelar"),
                };
                if Button::new(cancel, Kind::Ghost).show(ui).clicked() {
                    state.close = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    dialog_action(ui, state, idle);
                });
            });
        });
}

/// El botón principal del diálogo y lo que pone en marcha.
fn dialog_action(ui: &mut egui::Ui, state: &mut DialogState, idle: bool) {
    match &mut *state.dialog {
        Dialog::Confirm {
            title, button, job, ..
        } => {
            let ok = Button::new(button, Kind::Primary).enabled(idle).show(ui);
            if ok.clicked() && idle {
                state.run = job.take().map(|job| (title.clone(), job));
                state.close = true;
            }
        }
        Dialog::Name {
            kind,
            value,
            checkout,
        } => {
            let name = value.trim().to_string();
            let ready = idle && !name.is_empty();
            let ok = if let NameKind::Rename(_) = kind {
                t("Renombrar")
            } else {
                t("Crear")
            };
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            let button = Button::new(ok, Kind::Primary)
                .keys("Enter")
                .enabled(ready)
                .show(ui);
            if (button.clicked() || enter) && ready {
                let checkout = *checkout;
                state.run = Some(match kind.clone() {
                    NameKind::Branch(at) => (
                        tf("Crear la rama {name}", &[("name", &name)]),
                        text(move |r| git_ops::create_branch(r, &name, &at, checkout)),
                    ),
                    NameKind::Tag(at) => (
                        tf("Crear el tag {name}", &[("name", &name)]),
                        text(move |r| git_ops::create_tag(r, &name, &at)),
                    ),
                    NameKind::Rename(old) => (
                        tf("Renombrar {old}", &[("old", old.as_str())]),
                        text(move |r| git_ops::rename_branch(r, &old, &name)),
                    ),
                });
                state.close = true;
            }
        }
        Dialog::Pick { .. } => {}
        Dialog::Pr(form) => {
            let ready = idle
                && form.link.is_none()
                && !form.title.trim().is_empty()
                && !form.base.trim().is_empty();
            let create = Button::new(t("Crear PR"), Kind::Primary)
                .icon(Icon::GitPullRequest)
                .enabled(ready)
                .show(ui);
            if create.clicked() && ready {
                form.error = None;
                let (title, body) = (form.title.trim().to_string(), form.body.clone());
                let (base, head) = (form.base.trim().to_string(), form.head.clone());
                let push = form.push;
                state.run = Some((
                    t("Crear PR").into(),
                    Box::new(move |r: &Path| {
                        if push && let Err(e) = git_ops::push(r, &head, false) {
                            return Done::Pr(Err((
                                tf(
                                    "El push de {head} falló:\n{e}",
                                    &[("head", head.as_str()), ("e", e.as_str())],
                                ),
                                None,
                            )));
                        }
                        Done::Pr(
                            git_ops::create_pr(r, &title, &body, &base)
                                .map_err(|e| (e, git_ops::compare_url(r, &base, &head))),
                        )
                    }),
                ));
            }
            if !idle {
                ui.spinner();
            }
        }
    }
}

/// De las ramas ya fusionadas, las que se pueden borrar: ni las de un plan en curso (`plans`) ni
/// las que tienen su worktree en `in_use` (un agente trabajando, o uno que se está creando).
fn deletable(merged: &[Merged], plans: &HashMap<String, Logo>, in_use: &[PathBuf]) -> Vec<Merged> {
    let busy: Vec<String> = in_use.iter().map(|p| crate::paths::key(p)).collect();
    (merged.iter())
        .filter(|m| !plans.contains_key(&m.branch))
        .filter(|m| (m.worktree.as_deref()).is_none_or(|p| !busy.contains(&crate::paths::key(p))))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borrar_fusionadas_respeta_las_pestanas_y_los_planes() {
        let base =
            std::env::temp_dir().join(format!("orion-fusionadas-uso-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let git = |dir: &Path, args: &[&str]| crate::agents::git(dir, args).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.name", "t"]);
        git(&repo, &["config", "user.email", "t@t"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "base"]);
        // Tres agentes que commitearon y ya se fusionaron: los tres aparecen como borrables.
        let mut trees = Vec::new();
        for name in ["a", "b", "c"] {
            let wt = crate::agents::create_worktree(&repo, name, None).unwrap();
            std::fs::write(wt.join(format!("{name}.txt")), name).unwrap();
            git(&wt, &["add", "."]);
            git(&wt, &["commit", "-q", "-m", name]);
            git(
                &repo,
                &["merge", "-q", "--no-edit", &format!("orion/{name}-1")],
            );
            trees.push(wt);
        }
        let merged = crate::agents::merged_branches(&repo);
        assert_eq!(merged.len(), 3);
        // `a` tiene una pestaña abierta (escrita con otras barras) y `b` es de un plan en curso.
        let open = PathBuf::from(trees[0].to_string_lossy().replace('\\', "/") + "/");
        let plans = HashMap::from([("orion/b-1".to_string(), Logo::Claude)]);
        let left = deletable(&merged, &plans, &[open]);
        let names: Vec<&str> = left.iter().map(|m| m.branch.as_str()).collect();
        assert_eq!(names, ["orion/c-1"]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn en_un_rebase_el_mio_es_theirs() {
        // Merge, cherry-pick y revert: "el mío" es ours.
        for op in [
            None,
            Some(InProgress::Merge),
            Some(InProgress::CherryPick),
            Some(InProgress::Revert),
        ] {
            assert!(take_ours(op, true), "{op:?}");
            assert!(!take_ours(op, false), "{op:?}");
        }
        // Rebase: "Usar el mío" → take(…, false); "Usar el de ellos" → take(…, true).
        assert!(!take_ours(Some(InProgress::Rebase), true));
        assert!(take_ours(Some(InProgress::Rebase), false));
    }

    #[test]
    fn el_wip_junta_los_cambios_sin_repetir_archivos() {
        let change = |path: &str| FileChange {
            path: path.into(),
            ..Default::default()
        };
        let state = State {
            status: WorkStatus {
                // `a.txt` está preparado y además editado otra vez.
                staged: vec![change("b.txt"), change("a.txt")],
                unstaged: vec![change("a.txt"), change("nuevo.txt")],
                conflicted: vec!["c.txt".into()],
                in_progress: None,
            },
            ..Default::default()
        };
        let paths: Vec<String> = state.changed().into_iter().map(|f| f.path).collect();
        assert_eq!(paths, ["a.txt", "b.txt", "c.txt", "nuevo.txt"]);
        assert!(State::default().changed().is_empty());
    }

    #[test]
    fn indice_de_stash_y_color_del_resumen() {
        assert_eq!(stash_index("stash@{0}: On main: x"), Some(0));
        assert_eq!(stash_index("stash@{12}: WIP on y"), Some(12));
        assert_eq!(stash_index("main"), None);
        assert_eq!(summary_color(50), theme().muted());
        assert_eq!(summary_color(51), theme().ansi[3]);
        assert_eq!(summary_color(72), theme().ansi[3]);
        assert_eq!(summary_color(73), theme().ansi[1]);
    }

    #[test]
    fn el_panel_de_commit_no_ensancha_un_panel_angosto() {
        let mut actions = Actions::new(PathBuf::from("."));
        actions.summary = "un resumen".into();
        actions.state.status = WorkStatus {
            staged: vec![FileChange {
                path: "a.txt".into(),
                ..Default::default()
            }],
            conflicted: vec!["c.txt".into()],
            in_progress: Some(InProgress::Merge),
            ..Default::default()
        };
        let width = 200.0;
        let mut used = 0.0;
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            let rect = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 2000.0));
            let mut narrow = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            actions.commit_panel(&mut narrow, None);
            used = narrow.min_rect().width();
        });
        assert!(used <= width + 0.5, "usó {used} de {width}");
        output.textures_delta.clear();
    }

    #[test]
    fn el_panel_de_commit_se_dibuja_con_conflictos() {
        let mut actions = Actions::new(PathBuf::from("."));
        let change = |path: &str| FileChange {
            path: path.into(),
            added: Some(1),
            removed: Some(0),
        };
        actions.state.status = WorkStatus {
            staged: vec![change("a.txt")],
            unstaged: vec![change("b.txt")],
            conflicted: vec!["c.txt".into()],
            in_progress: Some(InProgress::Rebase),
        };
        actions.error = Some(("Push".into(), "rechazado".into()));
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            actions.bar(ui, None);
            actions.messages(ui);
            actions.conflict_band(ui);
            assert_eq!(actions.commit_panel(ui, None), None);
        });
        let texts: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_string()),
                _ => None,
            })
            .collect();
        for expected in [
            "Rebase en curso · 1 conflicto",
            "Usar el mío",
            "Sin preparar",
            "Preparados",
            "Push falló",
            "rechazado",
        ] {
            assert!(texts.iter().any(|t| t == expected), "{expected}: {texts:?}");
        }
        assert!(actions.idle());
        output.textures_delta.clear();
    }

    #[test]
    fn el_tipo_de_commit_se_pone_cambia_y_quita() {
        assert_eq!(
            with_commit_type("agrega el grafo", "feat"),
            "feat: agrega el grafo"
        );
        assert_eq!(with_commit_type("feat: agrega", "fix"), "fix: agrega");
        // El alcance y el `!` se conservan; el mismo tipo otra vez lo quita.
        assert_eq!(
            with_commit_type("feat(grafo)!: agrega", "docs"),
            "docs(grafo)!: agrega"
        );
        assert_eq!(with_commit_type("feat: agrega", "feat"), "agrega");
        assert_eq!(commit_type("refactor(ui): x"), Some("refactor"));
        assert_eq!(commit_type("Merge: x"), None);
        assert_eq!(commit_type("nada: de esto"), None);
        assert_eq!(commit_type("feat sin dos puntos"), None);
        // Un texto con ": " que no es un prefijo no se toca.
        assert_eq!(
            with_commit_type("Nota (ver): x", "fix"),
            "fix: Nota (ver): x"
        );
    }

    #[test]
    fn ajustar_corta_solo_las_lineas_largas() {
        let long = "Cada rama corre por su carril y cambia de carril solo en la fila de un commit, con un codo redondeado.";
        let text = format!(
            "corta\n\n{long}\n- un ítem de lista que también es demasiado largo para una sola línea de setenta y dos"
        );
        assert_eq!(long_lines(&text), 2);
        let wrapped = wrap_message(&text);
        assert_eq!(long_lines(&wrapped), 0);
        let lines: Vec<&str> = wrapped.lines().collect();
        assert_eq!(
            &lines[..3],
            [
                "corta",
                "",
                "Cada rama corre por su carril y cambia de carril solo en la fila de un"
            ]
        );
        // La continuación del ítem va con sangría, y no se pierden palabras.
        assert!(lines.last().unwrap().starts_with("  "), "{wrapped}");
        let words = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(words(&wrapped), words(&text));
        assert_eq!(wrap_message("ya está bien"), "ya está bien");
    }

    #[test]
    fn hash_de_git_commit_y_texto_del_pr() {
        assert_eq!(
            commit_hash("[main 1a2b3c4] asunto\n 1 file changed"),
            Some("1a2b3c4")
        );
        assert_eq!(
            commit_hash("[main (root-commit) 1a2b3c4] asunto"),
            Some("1a2b3c4")
        );
        assert_eq!(commit_hash("nada"), None);
        let one = vec![("feat: uno".to_string(), "por qué".to_string())];
        assert_eq!(pr_text(&one, "x"), ("feat: uno".into(), "por qué".into()));
        let two = vec![
            ("a".to_string(), String::new()),
            ("b".to_string(), String::new()),
        ];
        assert_eq!(
            pr_text(&two, "x"),
            ("b".into(), "## Cambios\n\n- a\n- b".into())
        );
        assert_eq!(pr_text(&[], "último"), ("último".into(), String::new()));
    }

    /// Maneja la pestaña Grafo de verdad (clics, teclado, menús) con eventos de egui.
    struct Driver {
        ctx: egui::Context,
        tab: crate::app::graph::GraphTab,
        time: f64,
        /// Los textos pintados en el último frame, con su centro.
        texts: Vec<(String, egui::Pos2)>,
    }

    impl Driver {
        fn frame(&mut self, events: Vec<egui::Event>) {
            let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 900.0));
            let input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            self.time += 0.05;
            let tab = &mut self.tab;
            let mut output = self.ctx.run_ui(input, |ui| {
                tab.poll(ui.ctx(), true);
                tab.ui(ui);
            });
            self.texts = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_string(), t.pos + t.galley.size() / 2.0))
                    }
                    _ => None,
                })
                .collect();
            output.textures_delta.clear();
        }

        /// El de más arriba (lo último que se pintó).
        fn find(&self, text: &str) -> Option<egui::Pos2> {
            self.texts
                .iter()
                .rev()
                .find(|(t, _)| t == text)
                .map(|(_, p)| *p)
        }

        /// Hasta que `done` se cumple y no queda una operación, una recarga ni el cálculo de las
        /// ramas fusionadas en curso: un clic con git trabajando se ignora, uno sobre lo de antes
        /// de recargar se pierde, y si «Borrar fusionadas» aparece entre medio corre las filas y
        /// el clic cae en otra rama (así fallaba el release 1.0.0 en Linux).
        fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
            for _ in 0..1500 {
                self.frame(Vec::new());
                if done(self) && !self.tab.busy() && !self.tab.merging() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let texts: Vec<&str> = self.texts.iter().map(|(t, _)| t.as_str()).collect();
            panic!("no pasó: {what}\ntextos: {texts:?}");
        }

        fn wait_for(&mut self, text: &str) -> egui::Pos2 {
            self.wait(&format!("aparece «{text}»"), |d| d.find(text).is_some());
            self.find(text).unwrap()
        }

        fn wait_gone(&mut self, text: &str) {
            self.wait(&format!("se va «{text}»"), |d| d.find(text).is_none());
        }

        fn press(&mut self, pos: egui::Pos2, button: egui::PointerButton) {
            let event = |pressed| egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![event(true)]);
            self.frame(vec![event(false)]);
        }

        fn click_with(&mut self, text: &str, button: egui::PointerButton) {
            let pos = self.wait_for(text);
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.frame(Vec::new());
            self.press(pos, button);
            // Lejos del próximo clic: que no cuente como doble clic.
            self.time += 1.0;
            self.frame(Vec::new());
        }

        fn click(&mut self, text: &str) {
            self.click_with(text, egui::PointerButton::Primary);
        }

        /// Clic en la primera aparición pintada (el panel izquierdo), no en la de más arriba.
        fn click_first_with(&mut self, text: &str, button: egui::PointerButton) {
            self.wait_for(text);
            let pos = self.texts.iter().find(|(t, _)| t == text).unwrap().1;
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.frame(Vec::new());
            self.press(pos, button);
            // Lejos del próximo clic: que no cuente como doble clic.
            self.time += 1.0;
            self.frame(Vec::new());
        }

        /// `first`: el primero que se pintó (el del panel izquierdo) y no el de más arriba.
        fn double_click(&mut self, text: &str, first: bool) {
            let mut pos = self.wait_for(text);
            if first {
                pos = self.texts.iter().find(|(t, _)| t == text).unwrap().1;
            }
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.press(pos, egui::PointerButton::Primary);
            self.press(pos, egui::PointerButton::Primary);
            self.time += 1.0;
            self.frame(Vec::new());
        }

        fn key(&mut self, key: Key, modifiers: Modifiers) {
            let event = |pressed| egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            };
            self.frame(vec![egui::Event::ModifiersChanged(modifiers), event(true)]);
            self.frame(vec![
                event(false),
                egui::Event::ModifiersChanged(Modifiers::NONE),
            ]);
        }

        fn type_text(&mut self, text: &str) {
            self.frame(vec![egui::Event::Text(text.into())]);
        }
    }

    /// El recorrido de la tarea, contra un repo con un remoto bare: commit, push, una rama,
    /// un merge con conflicto y su resolución, todo con clics y teclado en la pestaña.
    #[test]
    fn recorrido_por_la_ui_contra_un_repo_de_verdad() {
        let git = |dir: &Path, args: &[&str]| crate::agents::git(dir, args).unwrap();
        let base = std::env::temp_dir().join(format!("orion-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (repo, bare) = (base.join("repo"), base.join("remoto.git"));
        std::fs::create_dir_all(&repo).unwrap();
        git(&base, &["init", "-q", "--bare", bare.to_str().unwrap()]);
        git(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        git(&repo, &["init", "-q"]);
        git(&repo, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        for (key, value) in [
            ("user.name", "t"),
            ("user.email", "t@t"),
            ("core.autocrlf", "false"),
            ("commit.gpgsign", "false"),
        ] {
            git(&repo, &["config", key, value]);
        }
        git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
        let write = |file: &str, text: &str| std::fs::write(repo.join(file), text).unwrap();
        write("a.txt", "raiz\n");
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "raiz"]);
        git(&repo, &["checkout", "-qb", "lateral"]);
        write("a.txt", "ellos\n");
        git(&repo, &["commit", "-qam", "ellos"]);
        git(&repo, &["checkout", "-q", "main"]);
        write("a.txt", "propio\n");
        write("b.txt", "nuevo\n");

        let mut d = Driver {
            ctx: egui::Context::default(),
            tab: crate::app::graph::GraphTab::new(repo.clone()),
            time: 0.0,
            texts: Vec::new(),
        };

        // Commit: fila WIP, «Preparar todo», el resumen y Ctrl+Enter.
        d.click("// WIP · 2 archivos");
        d.click("Preparar todo");
        d.wait("todo preparado", |_| {
            git(&repo, &["diff", "--name-only"]).is_empty()
        });
        d.wait_for("Quitar todo");
        d.click("Resumen: qué cambia, en una línea");
        d.type_text("propio");
        d.key(Key::Enter, Modifiers::COMMAND | Modifiers::CTRL);
        d.wait_gone("// WIP · 2 archivos");
        assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "propio");
        assert!(git(&repo, &["status", "--porcelain"]).is_empty());

        // Push: la rama no tiene upstream y la barra lo dice.
        d.wait_for("sin upstream");
        d.click("Push");
        d.wait_for("main no tiene upstream: se sube a origin y queda configurado.");
        d.click("Push de main");
        d.wait_gone("sin upstream");
        assert_eq!(
            git(&bare, &["rev-parse", "main"]),
            git(&repo, &["rev-parse", "HEAD"])
        );

        // Rama: Escape cancela el diálogo; Enter crea la rama y se cambia a ella.
        d.click("Rama");
        d.wait_for("Rama nueva");
        d.key(Key::Escape, Modifiers::NONE);
        d.wait_gone("Rama nueva");
        d.click("Rama");
        d.wait_for("Rama nueva");
        d.type_text("feature/x");
        d.key(Key::Enter, Modifiers::NONE);
        d.wait("checkout de feature/x", |_| {
            git(&repo, &["branch", "--show-current"]) == "feature/x"
        });
        // Doble clic en una rama del panel izquierdo: checkout.
        d.double_click("main", true);
        d.wait("checkout de main", |_| {
            git(&repo, &["branch", "--show-current"]) == "main"
        });

        // Merge con conflicto desde el menú de la rama: el error entero y la franja.
        d.click_first_with("lateral", egui::PointerButton::Secondary);
        d.click("Fusionar en main");
        d.wait_for("Merge de lateral falló");
        d.wait_for("Merge en curso · 1 conflicto");
        d.click("// WIP · 1 archivo");
        d.click("Usar el mío");
        d.wait_for("Merge en curso · 0 conflictos");
        d.click("Continuar");
        d.wait_gone("Merge en curso · 0 conflictos");
        let a = std::fs::read_to_string(repo.join("a.txt")).unwrap();
        assert_eq!(a, "propio\n");
        assert_eq!(
            git(&repo, &["rev-list", "--count", "--merges", "HEAD"]),
            "1"
        );
        assert!(git(&repo, &["status", "--porcelain"]).is_empty());

        // Stash y Pop.
        write("a.txt", "a medias\n");
        // La pestaña nota el cambio sola (mira el repo cada pocos segundos).
        d.wait_for("// WIP · 1 archivo");
        d.click("Stash");
        // Mientras la pestaña cambia la pila, `stash list` puede fallar ("bad revision
        // 'refs/stash'"): se reintenta.
        let stashes = || {
            crate::agents::git(&repo, &["stash", "list"])
                .ok()
                .map(|list| list.lines().count())
        };
        d.wait("stash guardado", |_| stashes() == Some(1));
        assert!(git(&repo, &["status", "--porcelain"]).is_empty());
        d.wait_for("stash");
        d.click("Pop");
        d.wait("stash aplicado", |_| stashes() == Some(0));
        let a = std::fs::read_to_string(repo.join("a.txt")).unwrap();
        assert_eq!(a, "a medias\n");

        // PR: origin no es de GitHub, así que gh falla, se ve su error y no hay página.
        d.click("Crear PR");
        d.wait_for("Pull request de main");
        d.click("Crear PR");
        d.wait_for("origin no es un repo de GitHub: no hay página para abrirlo a mano.");
        d.key(Key::Escape, Modifiers::NONE);
        d.wait_gone("Pull request de main");

        let _ = std::fs::remove_dir_all(&base);
    }

    /// El doble clic en la fila de un commit: su rama, la remota (crea la local), elegir entre
    /// varias, confirmar un commit suelto, el worktree de un agente y los cambios que chocan.
    #[test]
    fn doble_clic_en_la_fila_cambia_de_rama() {
        let git = |dir: &Path, args: &[&str]| crate::agents::git(dir, args).unwrap();
        let base = std::env::temp_dir().join(format!("orion-doble-clic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        for (key, value) in [
            ("user.name", "t"),
            ("user.email", "t@t"),
            ("core.autocrlf", "false"),
            ("commit.gpgsign", "false"),
        ] {
            git(&repo, &["config", key, value]);
        }
        git(&repo, &["remote", "add", "origin", "."]);
        let write = |text: &str| std::fs::write(repo.join("a.txt"), text).unwrap();
        let commit = |text: &str| {
            write(text);
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", text]);
        };
        commit("c-raiz");
        commit("c-main");
        // Una rama con commit propio cada una, y una que solo está en el remoto.
        for (branch, subject) in [("sola", "c-sola"), ("par", "c-par"), ("agente", "c-agente")] {
            git(&repo, &["checkout", "-qb", branch, "main"]);
            commit(subject);
        }
        git(&repo, &["branch", "par-dos", "par"]);
        git(&repo, &["checkout", "-qb", "nube", "main"]);
        commit("c-nube");
        git(&repo, &["update-ref", "refs/remotes/origin/nube", "nube"]);
        git(&repo, &["checkout", "-q", "main"]);
        git(&repo, &["branch", "-qD", "nube"]);
        let wt = base.join("wt");
        git(
            &repo,
            &["worktree", "add", "-q", wt.to_str().unwrap(), "agente"],
        );
        // Como la conoce la app: la ruta que da git (en macOS, la temporal pasa por un enlace).
        let wt = PathBuf::from(git(&wt, &["rev-parse", "--show-toplevel"]));

        let mut d = Driver {
            ctx: egui::Context::default(),
            tab: crate::app::graph::GraphTab::new(repo.clone()),
            time: 0.0,
            texts: Vec::new(),
        };
        let current = || git(&repo, &["branch", "--show-current"]);

        d.double_click("c-sola", false);
        d.wait("checkout de sola", |_| current() == "sola");
        d.double_click("c-nube", false);
        d.wait("se crea la local de origin/nube", |_| current() == "nube");
        assert_eq!(git(&repo, &["config", "branch.nube.remote"]), "origin");

        d.double_click("c-par", false);
        d.wait_for("¿A qué rama te cambias?");
        assert_eq!(current(), "nube");
        d.click("par-dos");
        d.wait("checkout de la elegida", |_| current() == "par-dos");

        d.double_click("c-raiz", false);
        d.wait_for("Checkout");
        assert_eq!(current(), "par-dos");
        d.click("Checkout");
        d.wait("HEAD suelto", |_| current().is_empty());

        // Sin pestaña ahí, ofrece una terminal; con una, la enfoca.
        d.double_click("c-agente", false);
        d.wait_for("agente está en otro worktree");
        d.key(Key::Escape, Modifiers::NONE);
        d.wait_gone("agente está en otro worktree");
        assert!(d.tab.take_go_to().is_none());
        d.tab.set_in_use(vec![wt.clone()]);
        d.double_click("c-agente", false);
        let mut went = None;
        for _ in 0..500 {
            d.frame(Vec::new());
            went = d.tab.take_go_to();
            if went.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let key = |p: &Path| crate::paths::key(p);
        assert_eq!(went.as_deref().map(key), Some(key(&wt)));

        // Un cambio que choca: no se pierde, se ofrece el stash.
        write("a medias");
        d.double_click("c-sola", false);
        d.wait_for("Guardar cambios y cambiar a sola");
        assert!(current().is_empty());
        d.click("Guardar en un stash y cambiar");
        d.wait("stash y checkout", |_| current() == "sola");
        assert_eq!(git(&repo, &["show", "stash@{0}:a.txt"]), "a medias");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Lo que más se usa a diario, de punta a punta contra un remoto: un commit con tipo y la
    /// descripción ajustada, commit y push, amend con push forzado, pull de lo que subió otro
    /// clon y un PR que sube la rama y llega escrito.
    #[test]
    fn commit_push_amend_pull_y_pr_contra_un_remoto() {
        let git = |dir: &Path, args: &[&str]| crate::agents::git(dir, args).unwrap();
        let base = std::env::temp_dir().join(format!("orion-flujo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (repo, bare, other) = (
            base.join("repo"),
            base.join("remoto.git"),
            base.join("otro"),
        );
        std::fs::create_dir_all(&repo).unwrap();
        git(&base, &["init", "-q", "--bare", bare.to_str().unwrap()]);
        git(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        git(&repo, &["init", "-q"]);
        git(&repo, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        let config = [
            ("user.name", "t"),
            ("user.email", "t@t"),
            ("core.autocrlf", "false"),
            ("commit.gpgsign", "false"),
        ];
        for (key, value) in config {
            git(&repo, &["config", key, value]);
        }
        git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
        let write =
            |dir: &Path, file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
        write(&repo, "a.txt", "raiz\n");
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "raiz"]);
        git(&repo, &["push", "-qu", "origin", "main"]);
        let remote_main = || git(&bare, &["rev-parse", "main"]);
        let head = || git(&repo, &["rev-parse", "HEAD"]);

        let mut d = Driver {
            ctx: egui::Context::default(),
            tab: crate::app::graph::GraphTab::new(repo.clone()),
            time: 0.0,
            texts: Vec::new(),
        };

        // Commit con tipo y descripción ajustada a 72, y push en el mismo clic.
        write(&repo, "a.txt", "uno\n");
        d.click("// WIP · 1 archivo");
        d.click("Preparar todo");
        d.wait_for("Quitar todo");
        d.click("Resumen: qué cambia, en una línea");
        d.type_text("agrega el grafo");
        d.click("feat");
        d.click("Descripción: por qué cambia y qué hay que saber para revisarlo");
        let why =
            "Cada rama corre recta por su carril y cambia de carril solo en la fila de un commit.";
        d.type_text(why);
        d.click("Ajustar a 72");
        d.wait_gone("1 línea pasa de 72 caracteres");
        d.click("Commit y push");
        d.wait("commit y push", |d| {
            d.texts.iter().any(|(t, _)| t.ends_with("hecho y subido"))
        });
        assert_eq!(remote_main(), head());
        let message = git(&repo, &["log", "-1", "--format=%B"]);
        assert_eq!(
            message,
            format!("feat: agrega el grafo\n\n{}", wrap_message(why))
        );

        // Amend: trae el mensaje anterior; después, push forzado (la rama se reescribió).
        write(&repo, "a.txt", "uno y medio\n");
        d.wait_for("// WIP · 1 archivo");
        d.click("// WIP · 1 archivo");
        d.click("Preparar todo");
        d.wait_for("Quitar todo");
        d.click("Amend");
        d.wait_for("feat: agrega el grafo");
        d.click("Commit");
        d.wait("amend", |d| {
            d.texts
                .iter()
                .any(|(t, _)| t.starts_with("Commit corregido"))
        });
        assert_eq!(git(&repo, &["rev-list", "--count", "HEAD"]), "2");
        d.click("Push ↑1");
        d.click("Push con force-with-lease…");
        d.click("Push forzado");
        d.wait("push forzado", |_| remote_main() == head());

        // Otro clon sube un commit: Fetch lo muestra en el botón y Pull lo trae.
        git(
            &base,
            &[
                "clone",
                "-q",
                bare.to_str().unwrap(),
                other.to_str().unwrap(),
            ],
        );
        for (key, value) in config {
            git(&other, &["config", key, value]);
        }
        write(&other, "b.txt", "de otro\n");
        git(&other, &["add", "."]);
        git(&other, &["commit", "-qm", "fix: desde otro clon"]);
        git(&other, &["push", "-q"]);
        d.click("Fetch");
        d.click("Pull ↓1");
        d.click("Pull (solo fast-forward)");
        d.wait("pull", |_| head() == remote_main());
        assert_eq!(
            git(&repo, &["log", "-1", "--format=%s"]),
            "fix: desde otro clon"
        );

        // PR de una rama con dos commits que no está en el remoto: llega escrito y la sube.
        git(&repo, &["checkout", "-qb", "feature"]);
        for (file, subject) in [("c.txt", "feat: uno"), ("d.txt", "feat: dos")] {
            write(&repo, file, subject);
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", subject]);
        }
        d.wait_for("feature");
        d.click("Crear PR");
        d.wait_for("Pull request de feature");
        d.wait_for("## Cambios\n\n- feat: uno\n- feat: dos");
        d.wait_for("Subir feature antes de crear el PR");
        d.click("Crear PR");
        d.wait_for("origin no es un repo de GitHub: no hay página para abrirlo a mano.");
        assert_eq!(git(&bare, &["rev-parse", "feature"]), head());
        d.key(Key::Escape, Modifiers::NONE);

        let _ = std::fs::remove_dir_all(&base);
    }
}
