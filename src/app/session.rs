//! Una pestaña: su shell, su grilla, sus bloques y lo que pasa con el teclado adentro.
//!
//! Cada pestaña es independiente: tiene su propio PowerShell, su historial y sus bloques.
//! Las que no se ven siguen recibiendo la salida de su shell (ej. un build que corre en otra pestaña).

use super::MAC;
use super::render::BlockAction;
use crate::blocks::{
    Blocks, Mark, MarkScanner, Piece, Status, grid_line_of, neighbor_block, scroll_to_show,
};
use crate::grid::term_size;
use crate::i18n::{t, tf};
use crate::input::{key_bytes, paste_bytes};
use crate::pty::{Error, Replies, SHELLS, Shell, pty_size, spawn_reader};
use alacritty_terminal::Term;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle, Processor};
use eframe::egui;
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

pub(super) struct Session {
    pub(super) shell: Shell,
    rx: Receiver<Vec<u8>>,
    /// Imágenes pegadas que se están guardando: cada una llega por su canal con la ruta de su PNG
    /// (ver `save_pasted_image`).
    pasted: Vec<Receiver<PathBuf>>,
    /// Parser VT: convierte bytes en acciones (escribir, mover cursor, borrar…) que aplica sobre el Term.
    /// Guarda estado entre trozos: una secuencia o un carácter UTF-8 puede llegar partido en dos lecturas.
    processor: Processor,
    /// La grilla de celdas + cursor + historial. Es el "estado de la pantalla".
    pub(super) term: Term<Replies>,
    /// Columnas y filas actuales. Se compara cada frame para redimensionar solo si cambia.
    pub(super) grid: (u16, u16),
    /// Desde cuándo cuenta el parpadeo. Se reinicia al teclear: el cursor queda visible mientras escribes.
    pub(super) blink_epoch: Instant,
    /// Fracción de línea de scroll pendiente (ver `scroll_lines`).
    pub(super) scroll_acc: f32,
    /// Botón apretado mientras la app recibe el mouse (para informar arrastres).
    pub(super) mouse_button: Option<u8>,
    /// Última celda informada a la app: solo avisamos movimientos cuando cambia.
    pub(super) mouse_cell: Option<(usize, usize)>,
    /// No cambiar el tamaño de la grilla en este frame aunque cambie el del panel (se recorta).
    pub(super) hold_grid: bool,
    /// Separa las marcas OSC 133 del resto de la salida.
    marks: MarkScanner,
    /// Un bloque por comando: lo que escribiste, dónde está su salida, código y duración.
    pub(super) blocks: Blocks,
    /// Bloque sobre el que se hizo clic derecho (el menú lo usa mientras está abierto).
    pub(super) context_block: Option<usize>,
    /// Bloque marcado al navegar con Ctrl+↑/↓ (se resalta y Ctrl+C copia su salida).
    pub(super) marked_block: Option<usize>,
    /// Lo que el dibujo con egui guarda entre frames (las filas ya armadas).
    pub(super) egui_grid: super::render::EguiGrid,
    /// Las filas de la foto anterior de la grilla, para reusar las que no cambiaron.
    pub(super) grid_cache: super::render::grid_build::GridCache,
    /// Título que pone la shell (OSC 0). La integración pone el nombre de la carpeta actual.
    title: Rc<RefCell<Option<String>>>,
    /// Aviso pendiente ("Salida copiada"); la app lo toma y lo muestra.
    pub(super) toast: Option<String>,
    /// Qué shell corre (índice en `SHELLS`). Un split del panel abre la misma.
    pub(super) kind: usize,
    /// Identifica el panel (para el foco entre splits). Único mientras corre la app.
    pub(super) id: u64,
    /// Se pidió dividir este panel desde el menú de clic derecho: Some(true) = a la derecha.
    pub(super) split_request: Option<bool>,
    /// Campana (BEL) del Term; se lee en `process_output`.
    bell: Rc<Cell<bool>>,
    /// Texto que un programa copió (OSC 52); la app lo lleva al portapapeles con `take_copied`.
    copied: Rc<RefCell<Option<String>>>,
    /// Algo pidió atención en este frame (un aviso, la campana o un comando largo que terminó).
    /// La app decide si lo estás mirando; si no, lo pasa a `attention`.
    pub(super) alert: Option<String>,
    /// Pide atención y todavía no lo miraste: marca la pestaña y el panel. El texto va en el tooltip.
    pub(super) attention: Option<String>,
    /// Carpeta actual, si la shell la informa (OSC 9;9). Para abrir rutas relativas.
    pub(super) cwd: Option<std::path::PathBuf>,
    /// El agente que Orion escribió en este panel, seguido por las marcas de la shell.
    pub(super) agent: Option<AgentWatch>,
    /// Si la salida de su programa es trabajo o solo reacción a algo de Orion (ver `busy`).
    /// En una `Cell`: `write` toma `&self` y también la toca.
    pulse: Cell<Pulse>,
    /// Lo que dicen las filas de abajo (ver `bottom`), con la vista en que se miró: se vuelve
    /// a mirar solo si llegó salida (`process_output_until` lo borra) o si cambió la vista
    /// (scroll o tamaño). Lo consultan varias veces por frame la barra lateral y la banda.
    /// ponytail: algo que cambie la grilla sin salida ni cambio de vista (hoy no hay nada así)
    /// dejaría el resultado viejo; si aparece, que también lo borre.
    bottom: Cell<Option<(View, Bottom)>>,
    /// Ya hay un repaint pedido por salida nueva: el lector no pide otro por cada trozo.
    repaint_asked: Arc<AtomicBool>,
    /// El asistente: qué comando falló y qué propone (ver `assist`).
    pub(super) assist: super::assist::Assist,
    /// Si el asistente está activado en la configuración (lo pone `update_assist`).
    pub(super) assist_on: bool,
}

/// Un comando que terminó en una pestaña que no miras avisa solo si tardó al menos esto
/// (que `dir` termine no es noticia; que termine un build de 2 minutos, sí).
const LONG_COMMAND: Duration = Duration::from_secs(10);

/// Lo que escriben los agentes cuando te piden algo (en minúsculas): el menú de un permiso, un
/// sí o no, una confirmación. Son las opciones o la tecla, no la pregunta: «¿Quieres que…?»
/// también sale en una respuesta normal, y entonces no necesita nada de ti.
/// ponytail: es el texto de cada agente y cambia con sus versiones; uno que pregunte con otras
/// palabras se va a ver «Terminó». Si un agente avisa por OSC 9 (`attention`), eso también cuenta.
const ASKS: [&str; 9] = [
    "1. yes",                 // Claude Code, Codex y Gemini: «❯ 1. Yes», «› 1. Yes, proceed»
    "press enter to confirm", // Codex
    "esc to cancel",          // Claude Code y Codex, en sus diálogos
    "allow execution",        // Gemini CLI
    "apply this change",      // Gemini CLI
    "permission required",    // OpenCode
    "(y)es",                  // Aider: «(Y)es/(N)o»
    "(y/n)",
    "[y/n]",
];

/// Cuántas filas del fondo de la pantalla se miran: ahí ponen los agentes sus diálogos. Más
/// arriba quedan respuestas viejas, que ya no piden nada.
const ASK_ROWS: usize = 14;

/// Si una fila le pide algo a la persona (ver `ASKS`).
fn asks(row: &str) -> bool {
    let row = row.to_lowercase();
    ASKS.iter().any(|ask| row.contains(ask))
}

/// La vista con que se miraron las filas de abajo: scroll, filas y columnas.
type View = (usize, usize, usize);

/// Lo que dicen las filas de abajo de la pantalla.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Bottom {
    /// Alguna te pide algo (ver `ASKS`).
    asks: bool,
    /// Alguna muestra el indicador de trabajo de un agente (ver `WORKING`).
    working: bool,
}

/// Mira las últimas `ASK_ROWS` filas de la pantalla (contando el scroll) leyendo solo esas
/// de la grilla, sin copiar las demás como hace `grid::visible_rows`.
fn scan_bottom<T: alacritty_terminal::event::EventListener>(term: &Term<T>) -> Bottom {
    let grid = term.grid();
    let (lines, offset) = (grid.screen_lines(), grid.display_offset() as i32);
    let mut bottom = Bottom::default();
    let mut text = String::new();
    for row in lines.saturating_sub(ASK_ROWS)..lines {
        let cells = &grid[Line(row as i32 - offset)];
        text.clear();
        let cells = (0..grid.columns()).map(|col| &cells[Column(col)]);
        text.extend(cells.filter(|c| !crate::grid::is_spacer(c)).map(|c| c.c));
        let row = text.to_lowercase();
        bottom.asks |= asks(&row);
        bottom.working |= WORKING.iter().any(|marker| row.contains(marker));
    }
    bottom
}

/// Sin salida durante este rato, un agente dejó de trabajar: te está esperando. Dos segundos
/// aguantan las pausas de un modelo entre una herramienta y la siguiente.
const QUIET: Duration = Duration::from_secs(2);

/// La salida que llega hasta este rato después de algo que hizo Orion (una tecla, el aviso de
/// foco, un cambio de tamaño) es la respuesta del programa a eso, no trabajo propio.
const REACTION: Duration = Duration::from_millis(400);

/// Lo que tiene que durar una racha de salida para contar como trabajo. Un agente que trabaja
/// anima su indicador sin parar; un redibujo suelto dura unas decenas de milisegundos.
const SUSTAIN: Duration = Duration::from_millis(600);

/// Lo que escriben los agentes mientras trabajan (en minúsculas): con esto a la vista están
/// trabajando aunque la salida se pause. Claude Code: «✻ Thinking… (esc to interrupt)»;
/// Codex: «Working (5s • Esc to interrupt)».
/// ponytail: es el texto de cada agente; uno que lo diga distinto depende solo de la racha.
const WORKING: [&str; 1] = ["esc to interrupt"];

/// Si un agente está trabajando, por su salida. Antes bastaba con cualquier salida en los
/// últimos `QUIET`, y los agentes de pantalla completa redibujan aunque esperen: al ganar o
/// perder la ventana el foco, al cambiar de tamaño el panel o con el eco de lo que escribes.
/// Cada redibujo se veía como dos segundos de «Trabajando». Ahora la salida que responde a
/// algo de Orion no cuenta, y la que llega sola tiene que sostenerse un rato.
#[derive(Clone, Copy, Default)]
struct Pulse {
    /// Lo último que Orion le mandó o le cambió al programa.
    poked: Option<Instant>,
    /// La racha de salida en curso: cuándo empezó y cuándo llegó lo último.
    burst: Option<(Instant, Instant)>,
}

impl Pulse {
    fn poke(&mut self, at: Instant) {
        self.poked = Some(at);
    }

    fn output(&mut self, at: Instant) {
        if self
            .poked
            .is_some_and(|poked| at.saturating_duration_since(poked) < REACTION)
        {
            return;
        }
        match &mut self.burst {
            Some((_, last)) if at.saturating_duration_since(*last) < QUIET => *last = at,
            burst => *burst = Some((at, at)),
        }
    }

    fn working(&self, now: Instant) -> bool {
        self.burst.is_some_and(|(start, last)| {
            now.saturating_duration_since(last) < QUIET
                && last.saturating_duration_since(start) >= SUSTAIN
        })
    }
}

/// Tiempo máximo por frame para procesar la salida de *todas* las shells juntas. El resto queda
/// para el próximo frame. A ~60 MB/s son unos 600 KB por frame: de sobra para cualquier uso normal.
/// Es uno solo y no uno por panel: con tres agentes escribiendo, tres topes eran 30 ms por frame.
pub(super) const OUTPUT_BUDGET: Duration = Duration::from_millis(10);

/// Próximo `id` de panel.
/// Dónde se guarda una imagen pegada: nombre único por fecha y contador (dos pegados en el mismo segundo).
fn paste_image_path(dir: &Path, secs: u64, n: u64) -> PathBuf {
    dir.join(format!("imagen-{secs}-{n}.png"))
}

/// Guarda una imagen pegada como PNG en una carpeta temporal y devuelve el canal por el que llega
/// su ruta. Lo usan las terminales y el orquestador (la tarea). Va en un hilo: codificar una captura
/// de pantalla grande tarda y no debe congelar la ventana; `ctx` la repinta cuando queda guardada.
/// ponytail: los PNG quedan en la carpeta temporal del sistema; no se borran (el SO la limpia).
pub(super) fn save_pasted_image(
    ctx: &egui::Context,
    image: std::sync::Arc<egui::ColorImage>,
) -> Receiver<PathBuf> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let dir = std::env::temp_dir().join("orion-paste");
    let path = paste_image_path(&dir, secs, COUNTER.fetch_add(1, Ordering::Relaxed));
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        // egui guarda alfa premultiplicado; el PNG lo quiere sin multiplicar.
        let bytes: Vec<u8> = image
            .pixels
            .iter()
            .flat_map(|c| c.to_srgba_unmultiplied())
            .collect();
        let [w, h] = image.size;
        let saved = std::fs::create_dir_all(&dir).is_ok()
            && image::RgbaImage::from_raw(w as u32, h as u32, bytes)
                .is_some_and(|img| img.save(&path).is_ok());
        if saved && tx.send(path).is_ok() {
            ctx.request_repaint();
        }
    });
    rx
}

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

impl super::panes::Leaf for Session {
    fn id(&self) -> u64 {
        self.id
    }
}

impl Session {
    /// Lanza la shell `kind` (índice en `SHELLS`) del tamaño `grid`, en `cwd` (None = la carpeta de
    /// Orion), sin escribirle un `cd` que quede a la vista.
    /// PowerShell arranca con la integración de Orion: marca cada prompt y comando con OSC 133.
    pub(super) fn new_in(
        ctx: &egui::Context,
        grid: (u16, u16),
        kind: usize,
        cwd: Option<&std::path::Path>,
    ) -> Result<Self, Error> {
        let shell = SHELLS[kind].spawn(pty_size(grid), cwd)?;
        // El Context de egui se puede clonar y usar desde otro hilo para pedir un repaint.
        let ctx = ctx.clone();
        let repaint_asked = Arc::new(AtomicBool::new(false));
        let asked = repaint_asked.clone();
        // Un trozo es de 4 KB: un agente que escribe manda muchos por frame, y cada pedido
        // despierta al hilo de la ventana. Basta uno hasta que la sesión lea la salida.
        let rx = spawn_reader(&*shell.master, move || {
            if !asked.swap(true, Ordering::AcqRel) {
                ctx.request_repaint();
            }
        })?;
        // Cursor por defecto: bloque que parpadea. Las apps pueden cambiarlo con ESC[n q (DECSCUSR).
        let config = Config {
            default_cursor_style: CursorStyle {
                shape: CursorShape::Block,
                blinking: true,
            },
            ..Config::default()
        };
        let title = Rc::new(RefCell::new(None));
        let bell = Rc::new(Cell::new(false));
        let copied = Rc::new(RefCell::new(None));
        let replies = Replies {
            writer: shell.writer.clone(),
            title: title.clone(),
            bell: bell.clone(),
            copied: copied.clone(),
        };
        let term = Term::new(config, &term_size(grid), replies);
        Ok(Self {
            shell,
            rx,
            pasted: Vec::new(),
            processor: Processor::new(),
            term,
            grid,
            blink_epoch: Instant::now(),
            scroll_acc: 0.0,
            mouse_button: None,
            mouse_cell: None,
            hold_grid: false,
            marks: MarkScanner::default(),
            blocks: Blocks::default(),
            context_block: None,
            marked_block: None,
            egui_grid: Default::default(),
            grid_cache: Default::default(),
            title,
            toast: None,
            kind,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            split_request: None,
            bell,
            copied,
            alert: None,
            attention: None,
            cwd: None,
            agent: None,
            pulse: Cell::new(Pulse::default()),
            bottom: Cell::new(None),
            repaint_asked,
            assist: Default::default(),
            assist_on: false,
        })
    }

    /// El nombre que se muestra en la pestaña: el que puso la shell, o el de la shell.
    pub(super) fn title(&self) -> String {
        let title = self.title.borrow().clone();
        title.unwrap_or_else(|| SHELLS[self.kind].name.into())
    }

    /// Estado para el punto de la pestaña: si algo corre, o cómo terminó el último comando.
    /// None = todavía no se ejecutó nada.
    pub(super) fn activity(&self) -> Option<Status> {
        let mut statuses = self.blocks.list.iter().rev().map(|b| b.status());
        statuses.find(|s| !matches!(s, Status::Editing))
    }

    /// El último comando que se ejecutó (para el tooltip de la pestaña).
    pub(super) fn last_command(&self) -> Option<&str> {
        let mut commands = self.blocks.list.iter().rev().map(|b| b.command.as_str());
        commands.find(|c| !c.is_empty())
    }

    /// Procesa lo que la shell imprimió desde el último frame (sin bloquear).
    /// Con mucha salida (un `cat` de un archivo enorme) para a los `OUTPUT_BUDGET`:
    /// así la ventana se sigue dibujando y Ctrl+C llega. Devuelve true si quedó salida pendiente.
    #[cfg(all(test, windows))] // lo usan los tests con una shell real, que son de Windows
    pub(super) fn process_output(&mut self) -> bool {
        self.process_output_until(Instant::now() + OUTPUT_BUDGET)
    }

    /// Procesa la salida que llegó hasta `deadline`. Devuelve si quedó salida por procesar.
    pub(super) fn process_output_until(&mut self, deadline: Instant) -> bool {
        let start = Instant::now();
        // Antes de vaciar el canal: un trozo que llegue después pide su propio repaint.
        self.repaint_asked.store(false, Ordering::Release);
        // try_recv no bloquea: si no hay nada (o el lector terminó), se sale del while.
        while let Ok(chunk) = self.rx.try_recv() {
            let mut pulse = self.pulse.get();
            pulse.output(start);
            self.pulse.set(pulse);
            self.bottom.set(None);
            for piece in self.marks.feed(&chunk) {
                match piece {
                    Piece::Data(bytes) => self.processor.advance(&mut self.term, &bytes),
                    Piece::Mark(Mark::Notify(text)) => self.alert = Some(text),
                    Piece::Mark(Mark::Cwd(dir)) => self.cwd = Some(dir.into()),
                    // La marca se aplica al llegar: el cursor está justo donde la shell la puso.
                    Piece::Mark(mark) => {
                        if let Some(agent) = &mut self.agent {
                            agent.on_mark(&mark);
                        }
                        let finished = match mark {
                            Mark::Finished(code) => Some(code),
                            _ => None,
                        };
                        if mark == Mark::OutputStart {
                            self.forget_assist();
                        }
                        self.blocks.on_mark(mark, &self.term);
                        if let Some(block) = self.blocks.list.last().filter(|_| finished.is_some())
                            && block.duration.is_some_and(|d| d >= LONG_COMMAND)
                        {
                            self.alert = Some(tf(
                                "Terminó: {comando}",
                                &[("comando", block.command.as_str())],
                            ));
                        }
                        if let Some(code) = finished {
                            self.note_finished(code);
                        }
                    }
                }
            }
            if self.bell.take() {
                self.alert.get_or_insert_with(|| t("Pide atención").into());
            }
            self.blocks.after_output(&self.term);
            // Un `cls` vacía la lista: la marca no puede quedar apuntando a un bloque que ya no existe.
            if self
                .marked_block
                .is_some_and(|i| i >= self.blocks.list.len())
            {
                self.marked_block = None;
            }
            if Instant::now() >= deadline {
                return true;
            }
        }
        false
    }

    /// Si su programa está escribiendo ahora mismo. Un agente sigue siendo el mismo comando
    /// desde que arranca hasta que escribes `/exit`, así que las marcas de la shell no separan
    /// «pensando» de «ya te contestó y espera»: lo que las separa es si sigue saliendo texto.
    /// ponytail: mira si llegaron bytes, no si cambió la pantalla; un programa que se redibuja
    /// solo, sin cambiar nada, se vería como si trabajara.
    pub(super) fn busy(&self) -> bool {
        self.pulse.get().working(Instant::now()) || self.bottom().working
    }

    /// Orion le mandó algo al programa o le cambió algo: lo que conteste enseguida es una
    /// reacción, no trabajo (ver `Pulse`).
    pub(super) fn poke(&self) {
        let mut pulse = self.pulse.get();
        pulse.poke(Instant::now());
        self.pulse.set(pulse);
    }

    /// Lo que dicen las filas de abajo de la pantalla, donde los agentes ponen sus diálogos y su
    /// indicador de trabajo. Guardado hasta que cambia la pantalla (ver el campo `bottom`).
    fn bottom(&self) -> Bottom {
        let grid = self.term.grid();
        let view = (grid.display_offset(), grid.screen_lines(), grid.columns());
        if let Some((seen, bottom)) = self.bottom.get()
            && seen == view
        {
            return bottom;
        }
        let bottom = scan_bottom(&self.term);
        self.bottom.set(Some((view, bottom)));
        bottom
    }

    /// Si su programa te está pidiendo que hagas algo: aprobar un comando, aceptar un cambio,
    /// contestar sí o no. Se mira el fondo de la pantalla, donde los agentes ponen esas
    /// preguntas, y el último aviso que mandó si habla de un permiso.
    pub(super) fn asks_for_action(&self) -> bool {
        let permission = |text: &str| {
            let text = text.to_lowercase();
            ["permission", "permiso", "approv", "aprob"]
                .iter()
                .any(|word| text.contains(word))
        };
        if self.attention.as_deref().is_some_and(permission) {
            return true;
        }
        self.bottom().asks
    }

    /// Lo que un programa copió desde el último frame (OSC 52), si copió algo.
    pub(super) fn take_copied(&self) -> Option<String> {
        self.copied.borrow_mut().take()
    }

    /// ¿La shell terminó? (escribiste `exit`, o se cerró sola).
    /// Se pregunta al proceso: con ConPTY, la lectura no termina sola aunque la shell haya salido.
    pub(super) fn exited(&mut self) -> bool {
        matches!(self.shell.child.try_wait(), Ok(Some(_)))
    }

    /// Manda bytes a la shell. Si ya terminó, escribir falla; no hay nada que hacer con el error.
    pub(super) fn write(&self, bytes: &[u8]) {
        self.poke();
        let _ = self.shell.writer.borrow_mut().write_all(bytes);
    }

    /// Copia la selección al portapapeles y la quita (señal visual de que se copió).
    /// Devuelve false si no había nada seleccionado.
    pub(super) fn copy_selection(&mut self, ctx: &egui::Context) -> bool {
        match self.term.selection_to_string() {
            Some(text) if !text.is_empty() => {
                ctx.copy_text(text);
                self.term.selection = None;
                true
            }
            _ => false,
        }
    }

    /// Ctrl+C / Ctrl+Shift+C (Cmd+C en Mac): copia la selección; si no hay, la salida del bloque marcado.
    /// Devuelve false si no había nada que copiar.
    fn copy(&mut self, ctx: &egui::Context) -> bool {
        if self.copy_selection(ctx) {
            return true;
        }
        let Some(index) = self.marked_block else {
            return false;
        };
        self.apply_block_action(ctx, BlockAction::CopyOutput(index));
        true
    }

    /// Ctrl+↑ / Ctrl+↓: marca el bloque anterior o el siguiente y mueve la vista para que se vea.
    /// Pasado el último, se quita la marca y se vuelve abajo, al prompt.
    fn jump_to_block(&mut self, up: bool) {
        let done: Vec<usize> = (0..self.blocks.list.len())
            .filter(|&i| matches!(self.blocks.list[i].status(), Status::Done(..)))
            .collect();
        // Si la marca apunta a un bloque que ya no existe (por un `cls`), se empieza de cero.
        let marked = self.marked_block.filter(|&i| i < self.blocks.list.len());
        self.marked_block = neighbor_block(&done, marked, up);
        let Some(index) = self.marked_block else {
            self.term.scroll_display(Scroll::Bottom);
            return;
        };
        let prompt = self.blocks.list[index].prompt;
        let Some(line) = grid_line_of(&self.term, prompt) else {
            return; // ya no está en el historial
        };
        let grid = self.term.grid();
        let (offset, screen) = (grid.display_offset(), grid.screen_lines());
        if let Some(target) = scroll_to_show(line.0, offset, screen, grid.history_size()) {
            let delta = target as i32 - offset as i32;
            self.term.scroll_display(Scroll::Delta(delta));
        }
    }

    /// Teclado y portapapeles → shell.
    pub(super) fn send_input(&mut self, ui: &egui::Ui) {
        let bracketed = self.term.mode().contains(TermMode::BRACKETED_PASTE);
        let app_cursor = self.term.mode().contains(TermMode::APP_CURSOR);
        let alt = ui.input(|i| i.modifiers.alt);
        // Una imagen pegada ya guardada: su ruta se pega como texto.
        let mut saved = Vec::new();
        self.pasted.retain(|rx| match rx.try_recv() {
            Ok(path) => {
                saved.push(path);
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => false,
        });
        for path in saved {
            let quoted = SHELLS[self.kind].quote_path(&path.to_string_lossy());
            self.write(&paste_bytes(&format!("{quoted} "), bracketed));
        }
        // En apps de pantalla completa (vim, micro) no hay bloques: Ctrl+↑/↓ siguen yendo a la app.
        let alt_screen = self.term.mode().contains(TermMode::ALT_SCREEN);
        // El teclado va en ui y no en logic: con la ventana oculta, logic vería otra vez los eventos del último frame.
        for event in ui.input(|i| i.events.clone()) {
            let bytes = match event {
                // Ctrl+↑ / Ctrl+↓ (Cmd en Mac): saltar entre bloques.
                egui::Event::Key {
                    key: key @ (egui::Key::ArrowUp | egui::Key::ArrowDown),
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command && !modifiers.shift && !modifiers.alt && !alt_screen => {
                    self.jump_to_block(key == egui::Key::ArrowUp);
                    continue;
                }
                // Cmd+I (Ctrl+Shift+I en Windows y Linux): preguntarle al asistente por el error.
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if !alt_screen && super::assist::is_shortcut(key, modifiers) => {
                    self.ask_assist();
                    continue;
                }
                // → con una sugerencia del asistente a la vista: se escribe en la línea, sin Enter.
                // Va como pegado: la shell la inserta tal cual, sin interpretar nada.
                egui::Event::Key {
                    key: egui::Key::ArrowRight,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.is_none() && self.ghost_command().is_some() => {
                    match self.take_assist_command() {
                        Some(command) => paste_bytes(&command, bracketed),
                        None => continue,
                    }
                }
                // Escape con una sugerencia a la vista: se quita (no se manda a la shell).
                egui::Event::Key {
                    key: egui::Key::Escape,
                    pressed: true,
                    ..
                } if self.dismiss_assist() => continue,
                // Escape con un bloque marcado: quitar la marca y volver al prompt (no se manda a la shell).
                egui::Event::Key {
                    key: egui::Key::Escape,
                    pressed: true,
                    ..
                } if self.marked_block.is_some() => {
                    self.marked_block = None;
                    self.term.scroll_display(Scroll::Bottom);
                    continue;
                }
                // Alt+letra también llega como texto; ya la manda key_bytes con su ESC adelante.
                // (Alt+número cambia de pestaña: tampoco se escribe.)
                egui::Event::Text(t)
                    if alt && t.len() == 1 && t.as_bytes()[0].is_ascii_alphanumeric() =>
                {
                    continue;
                }
                egui::Event::Text(t) => t.into_bytes(),
                egui::Event::Paste(t) => paste_bytes(&t, bracketed),
                // El portapapeles tiene una imagen y no texto (egui-winit ya lo decidió, también
                // para el «Pegar» del menú). Los agentes (Claude Code, Codex) adjuntan una ruta
                // a imagen pegada, que es lo más parejo entre CLIs; reenviar Ctrl+V (0x16) dependería
                // de que cada CLI sepa leer el portapapeles del sistema (no en SSH, WSL ni Linux sin X).
                egui::Event::PasteImage(image) => {
                    self.pasted.push(save_pasted_image(ui.ctx(), image));
                    continue;
                }
                // egui convierte Ctrl+C (Cmd+C en Mac) en Copy. Si hay selección (o un bloque
                // marcado) copia; si no, en Windows es la interrupción de siempre (ETX).
                // En Mac, Cmd+C solo copia: Ctrl+C llega como tecla e interrumpe por key_bytes.
                egui::Event::Copy => {
                    if self.copy(ui.ctx()) || MAC {
                        continue;
                    }
                    vec![0x03]
                }
                // Cmd+X en Mac no es nada para la shell (Ctrl+X llega como tecla).
                egui::Event::Cut if MAC => continue,
                egui::Event::Cut => vec![0x18],
                // Ctrl+Shift+C / Ctrl+Shift+V: copiar y pegar sin chocar con Ctrl+C (interrumpir).
                // En Mac no hace falta (Cmd+C / Cmd+V): ahí Control es todo de la terminal.
                egui::Event::Key {
                    key: egui::Key::C,
                    pressed: true,
                    modifiers,
                    ..
                } if !MAC && modifiers.ctrl && modifiers.shift => {
                    self.copy(ui.ctx());
                    continue;
                }
                egui::Event::Key {
                    key: egui::Key::V,
                    pressed: true,
                    modifiers,
                    ..
                } if !MAC && modifiers.ctrl && modifiers.shift => {
                    // egui lee el portapapeles y nos lo devuelve como Event::Paste en un próximo frame.
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                    continue;
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => match key_bytes(key, modifiers, app_cursor) {
                    Some(b) => b,
                    None => continue,
                },
                _ => continue,
            };
            self.write(&bytes);
            self.blink_epoch = Instant::now();
            // Si estabas mirando el historial, escribir te devuelve abajo, a donde está el prompt.
            self.term.scroll_display(Scroll::Bottom);
            self.term.selection = None;
            self.marked_block = None; // escribir vuelve al modo normal
        }
    }
}

// Usan PowerShell de verdad: por ahora, solo en Windows.
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::Duration;

    /// De punta a punta, como en la app: un PowerShell real copia con OSC 52 y la sesión lo recibe.
    #[test]
    fn a_real_shell_can_copy_through_the_session() {
        let ctx = egui::Context::default();
        let mut session =
            Session::new_in(&ctx, (80, 24), crate::pty::usable_shell(0), None).unwrap();
        let wait = |session: &mut Session, done: &dyn Fn(&Session) -> bool| {
            let start = Instant::now();
            while !done(session) {
                assert!(
                    start.elapsed() < Duration::from_secs(15),
                    "se acabó el tiempo"
                );
                session.process_output();
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        // Esperar el primer prompt (hay un bloque abierto).
        wait(&mut session, &|s| !s.blocks.list.is_empty());
        // [char]27 también funciona en Windows PowerShell 5.1, que no reconoce `e.
        session.write(b"[Console]::Write([char]27 + \"]52;c;aG9sYQ==`a\")\r");
        let mut copied = None;
        let start = Instant::now();
        while copied.is_none() {
            assert!(
                start.elapsed() < Duration::from_secs(15),
                "no llegó lo copiado"
            );
            session.process_output();
            copied = session.take_copied();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(copied.as_deref(), Some("hola"));
        let _ = session.shell.child.kill();
    }

    /// Una pestaña abierta en una carpeta arranca ahí, sin `cd` de por medio: lo que se escribe
    /// después (el agente, cuando su worktree esté listo) ya corre en ella y no en el home (#122).
    #[test]
    fn a_tab_opened_in_a_folder_starts_there() {
        let dir = std::env::temp_dir().join(format!("orion carpeta {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        let kind = crate::pty::usable_shell(0);
        let mut session = Session::new_in(&ctx, (80, 24), kind, Some(&dir)).unwrap();
        let shell = &crate::pty::SHELLS[kind];
        let command = "'ok' | Set-Content listo.txt";
        session.write(crate::agents::launch_input(shell, None, command).as_bytes());
        let start = Instant::now();
        while !dir.join("listo.txt").exists() {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "no corrió en {dir:?}"
            );
            session.process_output();
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = session.shell.child.kill();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Un agente se escribe apenas se abre la pestaña, antes del primer prompt: no se pierde,
    /// corre en su carpeta y la sesión se entera de la carpeta (OSC 9;9).
    #[test]
    fn an_agent_typed_before_the_prompt_runs_in_its_folder() {
        let dir = std::env::temp_dir().join(format!("orion agente {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        let kind = crate::pty::usable_shell(0);
        let mut session = Session::new_in(&ctx, (80, 24), kind, None).unwrap();
        let shell = &crate::pty::SHELLS[kind];
        let command = "'ok' | Set-Content listo.txt";
        session.write(crate::agents::launch_input(shell, Some(&dir), command).as_bytes());
        session.agent = Some(AgentWatch::new(1)); // antes va el `cd`
        let start = Instant::now();
        // Comparadas ya resueltas: TEMP puede venir con nombres cortos (RUNNER~1) y la shell da los largos.
        let same =
            |a: &std::path::Path| std::fs::canonicalize(a).ok() == std::fs::canonicalize(&dir).ok();
        let done = |s: &Session| s.agent.map(|a| a.status) == Some(AgentStatus::Done(Some(0)));
        while !dir.join("listo.txt").exists()
            || !session.cwd.as_deref().is_some_and(same)
            || !done(&session)
        {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "cwd: {:?}, agente: {:?}",
                session.cwd,
                session.agent
            );
            session.process_output();
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = session.shell.child.kill();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Cómo va un agente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AgentStatus {
    /// Todavía no arrancó su comando.
    Starting,
    Running,
    /// Terminó, con su código si la shell lo informó.
    Done(Option<i32>),
}

/// Sigue el comando de un agente por las marcas OSC 133, no por la pantalla: un programa de
/// pantalla completa o un `clear` borran lo que se ve, pero las marcas llegan igual. El comando
/// del agente es el que arranca (marca C) después de saltar `skip` comandos: el `cd` que Orion
/// escribe antes. Solo PowerShell y zsh mandan marcas: en cmd y WSL se queda en `Starting`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AgentWatch {
    skip: usize,
    pub(super) status: AgentStatus,
}

impl AgentWatch {
    pub(super) fn new(skip: usize) -> Self {
        Self {
            skip,
            status: AgentStatus::Starting,
        }
    }

    fn on_mark(&mut self, mark: &Mark) {
        match (mark, self.status) {
            (Mark::OutputStart, AgentStatus::Starting) if self.skip > 0 => self.skip -= 1,
            (Mark::OutputStart, AgentStatus::Starting) => self.status = AgentStatus::Running,
            (Mark::Finished(code), AgentStatus::Running) => self.status = AgentStatus::Done(*code),
            _ => {}
        }
    }
}

#[cfg(test)]
mod asks_tests {
    use super::asks;

    #[test]
    fn a_permission_menu_asks_and_an_answer_does_not() {
        // Los diálogos de cada agente, como se ven en la terminal.
        assert!(asks("│ ❯ 1. Yes                                   │"));
        assert!(asks("› 1. Yes, proceed (y)"));
        assert!(asks("Press enter to confirm or esc to cancel"));
        assert!(asks("Allow execution of: 'ls'?"));
        assert!(asks("Run shell command? (Y)es/(N)o [Yes]:"));
        // Una respuesta normal, aunque termine en pregunta, no necesita nada de ti.
        assert!(!asks("¿Quieres que agregue también los tests?"));
        assert!(!asks("Do you want me to explain the code?"));
        assert!(!asks("? for shortcuts"));
        assert!(!asks(""));
    }
}

#[cfg(test)]
mod agent_tests {
    use super::*;

    #[test]
    fn the_agent_is_the_command_after_the_cd() {
        let mut watch = AgentWatch::new(1);
        let mut feed = |marks: &[Mark]| {
            for mark in marks {
                watch.on_mark(mark);
            }
            watch.status
        };
        let prompt = [Mark::PromptStart, Mark::CommandStart];
        assert_eq!(feed(&prompt), AgentStatus::Starting);
        // El `cd`: arranca y termina, pero no es el agente.
        let cd = [Mark::OutputStart, Mark::Finished(Some(0))];
        assert_eq!(feed(&cd), AgentStatus::Starting);
        // Un Enter vacío (D sin C) tampoco.
        assert_eq!(feed(&prompt), AgentStatus::Starting);
        assert_eq!(feed(&[Mark::Finished(None)]), AgentStatus::Starting);
        assert_eq!(feed(&prompt), AgentStatus::Starting);
        assert_eq!(feed(&[Mark::OutputStart]), AgentStatus::Running);
        assert_eq!(feed(&[Mark::Finished(Some(2))]), AgentStatus::Done(Some(2)));
        // Lo que se escriba después no cambia cómo terminó.
        assert_eq!(feed(&prompt), AgentStatus::Done(Some(2)));
        let again = [Mark::OutputStart, Mark::Finished(Some(0))];
        assert_eq!(feed(&again), AgentStatus::Done(Some(2)));
    }
}

#[cfg(test)]
mod pulse_tests {
    use super::*;

    /// La salida en estos milisegundos desde `t0`.
    fn feed(pulse: &mut Pulse, t0: Instant, at_ms: impl IntoIterator<Item = u64>) {
        for ms in at_ms {
            pulse.output(t0 + Duration::from_millis(ms));
        }
    }

    #[test]
    fn un_redibujo_por_el_foco_o_una_tecla_no_es_trabajo() {
        let t0 = Instant::now();
        let mut pulse = Pulse::default();
        pulse.poke(t0);
        feed(&mut pulse, t0, [10, 40, 120, 300]);
        assert!(!pulse.working(t0 + Duration::from_millis(350)));
    }

    #[test]
    fn un_redibujo_suelto_tampoco() {
        let t0 = Instant::now();
        let mut pulse = Pulse::default();
        feed(&mut pulse, t0, [0, 30, 60]);
        assert!(!pulse.working(t0 + Duration::from_millis(100)));
    }

    #[test]
    fn la_salida_sostenida_si_y_se_apaga_al_callar() {
        let t0 = Instant::now();
        let mut pulse = Pulse::default();
        // Un indicador que se anima cada 100 ms durante un segundo.
        feed(&mut pulse, t0, (0..=10).map(|i| i * 100));
        assert!(pulse.working(t0 + Duration::from_millis(1_050)));
        assert!(!pulse.working(t0 + Duration::from_millis(1_000) + QUIET));
    }

    #[test]
    fn escribir_mientras_trabaja_no_corta_la_racha() {
        let t0 = Instant::now();
        let mut pulse = Pulse::default();
        feed(&mut pulse, t0, (0..=5).map(|i| i * 100));
        pulse.poke(t0 + Duration::from_millis(550));
        feed(&mut pulse, t0, [600, 700, 1_000, 1_100]);
        assert!(pulse.working(t0 + Duration::from_millis(1_150)));
    }
}

#[cfg(test)]
mod bottom_tests {
    use super::*;

    /// Lo que se guardó de las filas de abajo se tira al llegar salida: si no, un permiso que
    /// aparece después de mirar una pantalla vacía no se vería nunca.
    #[test]
    fn la_salida_nueva_vuelve_a_mirar_las_filas_de_abajo() {
        let ctx = egui::Context::default();
        let kind = crate::pty::usable_shell(0);
        let mut session = Session::new_in(&ctx, (80, 10), kind, None).unwrap();
        // Menos filas que `ASK_ROWS`: todas cuentan como «de abajo».
        // La salida la manda el test, no la shell.
        let (tx, rx) = channel();
        session.rx = rx;
        let process = |session: &mut Session| {
            session.process_output_until(Instant::now() + OUTPUT_BUDGET);
        };
        assert!(!session.asks_for_action() && !session.busy()); // guarda «nada»
        tx.send(b"Allow this? (y/n)\r\n".to_vec()).unwrap();
        process(&mut session);
        assert!(session.asks_for_action());
        tx.send(b"Thinking (esc to interrupt)".to_vec()).unwrap();
        process(&mut session);
        assert!(session.busy());
        let _ = session.shell.child.kill();
    }
}
