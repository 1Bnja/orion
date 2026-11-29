//! Consumo: cuántos tokens gastó cada agente y cuánto cuestan, leyendo lo que cada herramienta
//! deja en disco, sin pedirle nada a ninguna API.
//!
//! - Claude Code: `~/.claude/projects/<carpeta>/**/*.jsonl`. La carpeta sale del directorio donde
//!   corrió, así que el worktree identifica al agente.
//! - Codex: `~/.codex/sessions/**/*.jsonl`. El directorio viene dentro de cada sesión.
//! - Los demás ejecutores no se leen: salen como «sin datos».
//!
//! Se guardan tokens, no dólares: el costo se calcula al mostrarlo, así un precio cambiado en
//! config.toml se ve al instante. Los formatos son de cada herramienta y pueden cambiar: lo que
//! no se entiende se salta.
//!
//! ponytail: cada refresco vuelve a leer enteros los archivos tocados desde la fecha que interesa;
//! si pesa, guardar lo leído por (archivo, fecha de modificación).

use crate::config::Price;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CLAUDE: &str = "Claude Code";
const CODEX: &str = "Codex";

/// Cada cuánto se vuelve a mirar el disco.
const REFRESH: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct Tokens {
    /// Entrada que no salió de la caché.
    input: u64,
    output: u64,
    cache_read: u64,
    /// Escritura de caché de 5 minutos y de 1 hora: se cobran distinto.
    cache_write: u64,
    cache_write_1h: u64,
}

impl Tokens {
    fn total(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write + self.cache_write_1h
    }

    fn add(&mut self, o: Tokens) {
        self.input += o.input;
        self.output += o.output;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
        self.cache_write_1h += o.cache_write_1h;
    }

    fn cost(&self, p: &Price) -> f64 {
        let read = p.cache_read.unwrap_or(p.input);
        let write = p.cache_write.unwrap_or(p.input);
        let write_1h = p.cache_write_1h.unwrap_or(write);
        (self.input as f64 * p.input
            + self.output as f64 * p.output
            + self.cache_read as f64 * read
            + self.cache_write as f64 * write
            + self.cache_write_1h as f64 * write_1h)
            / 1e6
    }
}

/// Los tokens por (herramienta, modelo).
pub(crate) type Tally = BTreeMap<(&'static str, String), Tokens>;

/// Una respuesta de un modelo: cuándo (segundos desde 1970) y qué gastó.
#[derive(Debug)]
struct Record {
    at: i64,
    tool: &'static str,
    model: String,
    tokens: Tokens,
}

fn tally<'a>(records: impl IntoIterator<Item = &'a Record>, since: i64) -> Tally {
    let mut total = Tally::new();
    for r in records.into_iter().filter(|r| r.at >= since) {
        let key = (r.tool, r.model.clone());
        total.entry(key).or_default().add(r.tokens);
    }
    total
}

pub(crate) fn merge<'a>(tallies: impl IntoIterator<Item = &'a Tally>) -> Tally {
    let mut total = Tally::new();
    for (key, tokens) in tallies.into_iter().flatten() {
        total.entry(key.clone()).or_default().add(*tokens);
    }
    total
}

// --- Precios y texto ---

/// USD por millón de tokens de los modelos de Claude (API de Anthropic, noviembre de 2026):
/// (modelo, entrada, salida, lectura de caché). Escribir en caché cuesta 1,25× la entrada
/// (5 minutos) o 2× (1 hora). De los demás no hay precio: se agregan con [[price]].
/// ponytail: Haiku 5.5 cobra más sobre 100 mil tokens de prompt; acá va el tramo barato.
const DEFAULTS: [(&str, f64, f64, f64); 15] = [
    ("claude-fable-5-2", 8.0, 40.0, 0.2),
    ("claude-mythos-5-2", 8.0, 40.0, 0.2),
    ("claude-fable-5-1", 10.0, 50.0, 1.0),
    ("claude-mythos-5-1", 10.0, 50.0, 1.0),
    ("claude-fable-5", 10.0, 50.0, 1.0),
    ("claude-opus-5-5", 4.0, 20.0, 0.2),
    ("claude-opus-5", 5.0, 25.0, 0.5),
    ("claude-opus-4-8", 5.0, 25.0, 0.5),
    ("claude-opus-4-7", 5.0, 25.0, 0.5),
    ("claude-opus-4-6", 5.0, 25.0, 0.5),
    ("claude-sonnet-5-5", 2.0, 10.0, 0.1),
    ("claude-sonnet-5", 2.0, 10.0, 0.2),
    ("claude-sonnet-4-6", 3.0, 15.0, 0.3),
    ("claude-haiku-5-5", 0.1, 0.5, 0.01),
    ("claude-haiku-4-5", 1.0, 5.0, 0.1),
];

/// El nombre sin la fecha: "claude-haiku-4-5-20251001" → "claude-haiku-4-5".
fn undated(model: &str) -> &str {
    match model.rsplit_once('-') {
        Some((name, date)) if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => model,
    }
}

/// El precio de un modelo: el de config.toml y, si no está ahí, el de fábrica.
fn price(model: &str, custom: &[Price]) -> Option<Price> {
    let is = |name: &str| name == model || name == undated(model);
    if let Some(p) = custom.iter().find(|p| is(&p.model)) {
        return Some(p.clone());
    }
    let &(name, input, output, read) = DEFAULTS.iter().find(|d| is(d.0))?;
    Some(Price {
        model: name.into(),
        input,
        output,
        cache_read: Some(read),
        cache_write: Some(input * 1.25),
        cache_write_1h: Some(input * 2.0),
    })
}

/// "950", "12,3 mil", "1,2 M".
fn count(n: u64) -> String {
    let short = |v: f64, unit: &str| format!("{v:.1} {unit}").replace('.', ",");
    match n {
        0..1_000 => n.to_string(),
        1_000..999_950 => short(n as f64 / 1e3, "mil"),
        _ => short(n as f64 / 1e6, "M"),
    }
}

/// El costo de lo que tiene precio; si a algún modelo le falta, lo dice.
fn money(tally: &Tally, prices: &[Price]) -> String {
    let (mut total, mut priced, mut missing) = (0.0, false, false);
    for ((_, model), tokens) in tally {
        match price(model, prices) {
            Some(p) => (total, priced) = (total + tokens.cost(&p), true),
            None => missing = true,
        }
    }
    let dollars = format!("US$ {total:.2}").replace('.', ",");
    match (priced, missing) {
        (true, false) => dollars,
        (true, true) => format!("{dollars} + modelos sin precio"),
        (false, _) => "sin precio".into(),
    }
}

/// "1,2 M tokens · US$ 3,45", o «sin datos».
pub(crate) fn summary(tally: &Tally, prices: &[Price]) -> String {
    if tally.is_empty() {
        return "sin datos".into();
    }
    let total = tally.values().map(Tokens::total).sum();
    format!("{} tokens · {}", count(total), money(tally, prices))
}

/// El desglose por herramienta y modelo, para el globo de ayuda.
pub(crate) fn breakdown(tally: &Tally, prices: &[Price]) -> String {
    let mut text = String::new();
    let mut last = "";
    for (key @ (tool, model), t) in tally {
        if *tool != last {
            let same = tally.iter().filter(|((other, _), _)| other == tool);
            let same: Tally = same.map(|(k, v)| (k.clone(), *v)).collect();
            text += &format!("{tool}: {}\n", summary(&same, prices));
            last = tool;
        }
        let one = Tally::from([(key.clone(), *t)]);
        text += &format!(
            "  {model}: {}\n    entrada {} · salida {} · caché leída {} · caché escrita {}\n",
            money(&one, prices),
            count(t.input),
            count(t.output),
            count(t.cache_read),
            count(t.cache_write + t.cache_write_1h),
        );
    }
    text + "Costo estimado con la tabla de precios ([[price]] en config.toml)."
}

// --- Lectura ---

/// "2026-11-29T17:18:59.189Z" → segundos desde 1970. Las dos herramientas escriben en UTC.
fn epoch(iso: &str) -> Option<i64> {
    if !iso.ends_with('Z') {
        return None;
    }
    let n = |from: usize, to: usize| iso.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    // Días desde 1970 (calendario gregoriano), contando los años desde marzo.
    let year = year - i64::from(month <= 2);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = year * 365 + year / 4 - year / 100 + year / 400 + of_year - 719_468;
    Some(days * 86_400 + n(11, 13)? * 3_600 + n(14, 16)? * 60 + n(17, 19)?)
}

/// Una línea de Claude Code con consumo, y la clave de su respuesta: la misma respuesta se
/// repite (una línea por bloque, y otra vez en la sesión que la retoma) y se cuenta una.
fn claude_line(line: &str) -> Option<(String, Record)> {
    if !line.contains("\"usage\"") {
        return None;
    }
    let json: Value = serde_json::from_str(line).ok()?;
    let message = json.get("message")?;
    let usage = message.get("usage")?;
    let n = |v: &Value, key: &str| v.get(key).and_then(Value::as_u64).unwrap_or(0);
    let written = n(usage, "cache_creation_input_tokens");
    let hour = usage
        .get("cache_creation")
        .map_or(0, |c| n(c, "ephemeral_1h_input_tokens"));
    let tokens = Tokens {
        input: n(usage, "input_tokens"),
        output: n(usage, "output_tokens"),
        cache_read: n(usage, "cache_read_input_tokens"),
        cache_write: written.saturating_sub(hour),
        cache_write_1h: hour,
    };
    if tokens.total() == 0 {
        return None;
    }
    let text = |v: &Value, key: &str| Some(v.get(key)?.as_str()?.to_string());
    let id = text(message, "id")?;
    let request = text(&json, "requestId").unwrap_or_default();
    let record = Record {
        at: epoch(&text(&json, "timestamp")?)?,
        tool: CLAUDE,
        model: text(message, "model")?,
        tokens,
    };
    Some((format!("{id} {request}"), record))
}

/// Una sesión de Codex: el directorio donde corrió y lo que gastó. Cada evento trae el
/// acumulado de la sesión, así que cada respuesta es la diferencia con el anterior.
fn codex_session(text: &str) -> (String, Vec<Record>) {
    let (mut cwd, mut model) = (String::new(), String::from("modelo desconocido"));
    let mut before = [0u64; 3];
    let mut records = Vec::new();
    for line in text.lines() {
        let wanted = ["session_meta", "turn_context", "token_count"];
        if !wanted.iter().any(|w| line.contains(w)) {
            continue;
        }
        let Ok(json) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let payload = &json["payload"];
        match (json["type"].as_str(), payload["type"].as_str()) {
            (Some("session_meta"), _) => {
                cwd = payload["cwd"].as_str().unwrap_or_default().to_string();
            }
            (Some("turn_context"), _) => {
                if let Some(m) = payload["model"].as_str() {
                    model = m.to_string();
                }
            }
            (_, Some("token_count")) => {
                let total = &payload["info"]["total_token_usage"];
                if !total.is_object() {
                    continue;
                }
                let now = ["input_tokens", "cached_input_tokens", "output_tokens"]
                    .map(|key| total[key].as_u64().unwrap_or(0));
                // Un acumulado que baja es una cuenta que volvió a empezar.
                let reset = (0..3).any(|i| now[i] < before[i]);
                let [input, cached, output] =
                    [0, 1, 2].map(|i| now[i] - if reset { 0 } else { before[i] });
                before = now;
                let at = json["timestamp"].as_str().and_then(epoch);
                // La entrada de Codex ya incluye lo que salió de la caché.
                let tokens = Tokens {
                    input: input.saturating_sub(cached),
                    output,
                    cache_read: cached,
                    ..Tokens::default()
                };
                if let Some(at) = at
                    && tokens.total() > 0
                {
                    records.push(Record {
                        at,
                        tool: CODEX,
                        model: model.clone(),
                        tokens,
                    });
                }
            }
            _ => {}
        }
    }
    (cwd, records)
}

/// El nombre con que Claude Code guarda las sesiones de un directorio: todo lo que no sea una
/// letra o un número ASCII pasa a ser `-`.
/// ponytail: con rutas de más de ~200 caracteres Claude Code recorta y agrega un hash, y ese
/// agente sale «sin datos».
fn project_folder(dir: &Path) -> String {
    let keep = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    dir.to_string_lossy().chars().map(keep).collect()
}

/// Los `.jsonl` bajo `dir` (las sesiones y sus subagentes) tocados desde `since`.
fn logs(dir: &Path, since: i64, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            logs(&path, since, out);
        } else if path.extension().is_some_and(|e| e == "jsonl")
            && entry
                .metadata()
                .and_then(|m| m.modified())
                .map_or(true, |t| seconds(t) >= since)
        {
            out.push(path);
        }
    }
}

fn claude_records(dir: &Path, since: i64) -> HashMap<String, Record> {
    let mut files = Vec::new();
    logs(dir, since, &mut files);
    files.sort();
    let mut records = HashMap::new();
    for file in files {
        let Ok(bytes) = std::fs::read(file) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        records.extend(text.lines().filter_map(claude_line));
    }
    records
}

/// Lo gastado hoy en todo el equipo y, por worktree, lo de cada agente.
#[derive(Default)]
pub(crate) struct Report {
    /// None hasta la primera lectura.
    pub(crate) today: Option<Tally>,
    pub(crate) agents: HashMap<PathBuf, Tally>,
}

/// Las carpetas de Claude Code y de Codex.
struct Homes {
    claude: PathBuf,
    codex: PathBuf,
}

impl Homes {
    fn find() -> Option<Self> {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
        let of = |var: &str, folder: &str| {
            std::env::var_os(var).map_or_else(|| Path::new(&home).join(folder), PathBuf::from)
        };
        Some(Self {
            claude: of("CLAUDE_CONFIG_DIR", ".claude"),
            codex: of("CODEX_HOME", ".codex"),
        })
    }
}

/// Una ruta en una forma comparable (git usa `/` y Windows no distingue mayúsculas).
fn path_key(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

/// `agents` son los worktrees a mirar y desde cuándo cuenta cada uno; `midnight`, el comienzo
/// de hoy.
fn scan(homes: &Homes, agents: &[(PathBuf, i64)], midnight: i64) -> Report {
    let projects = homes.claude.join("projects");
    let oldest = agents.iter().map(|a| a.1).fold(midnight, i64::min);
    let mut files = Vec::new();
    logs(&homes.codex.join("sessions"), oldest, &mut files);
    let codex: Vec<(String, Vec<Record>)> = (files.iter())
        .filter_map(|file| std::fs::read(file).ok())
        .map(|bytes| codex_session(&String::from_utf8_lossy(&bytes)))
        .collect();

    let claude = claude_records(&projects, midnight);
    let all = claude.values().chain(codex.iter().flat_map(|s| &s.1));
    let today = tally(all, midnight);

    let agents = (agents.iter())
        .map(|(dir, since)| {
            let own = claude_records(&projects.join(project_folder(dir)), *since);
            let key = path_key(&dir.to_string_lossy());
            let sessions = codex.iter().filter(|(cwd, _)| path_key(cwd) == key);
            let records = own.values().chain(sessions.flat_map(|s| &s.1));
            (dir.clone(), tally(records, *since))
        })
        .collect();
    Report {
        today: Some(today),
        agents,
    }
}

fn seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// "Nombre <correo> 1764000000 -0300" → -10800.
fn offset(ident: &str) -> Option<i64> {
    let zone = ident.split_whitespace().last()?;
    let n: i64 = zone.get(1..)?.parse().ok()?;
    let secs = (n / 100) * 3_600 + (n % 100) * 60;
    Some(if zone.starts_with('-') { -secs } else { secs })
}

/// Cuándo empezó hoy en la hora local. La stdlib no sabe de zonas horarias, pero git sí; sin
/// git, el día es el de UTC.
/// ponytail: el día en que cambia el horario de verano, el corte se corre una hora.
fn midnight(now: i64) -> i64 {
    let ident = crate::update::quiet("git")
        .args(["var", "GIT_COMMITTER_IDENT"])
        // Que responda aunque git no tenga nombre ni correo configurados.
        .env("GIT_COMMITTER_NAME", "orion")
        .env("GIT_COMMITTER_EMAIL", "orion@localhost")
        .env_remove("GIT_COMMITTER_DATE")
        .output();
    let zone = ident
        .ok()
        .and_then(|o| offset(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or(0);
    (now + zone).div_euclid(86_400) * 86_400 - zone
}

/// Mantiene el informe al día desde un hilo aparte.
#[derive(Default)]
pub(crate) struct Monitor {
    pub(crate) report: Report,
    pending: Option<Receiver<Report>>,
    asked: Option<Instant>,
    /// Los worktrees de la última lectura pedida.
    dirs: Vec<PathBuf>,
}

impl Monitor {
    /// Una vez por frame: recoge la lectura que terminó y, cada `REFRESH` (o apenas cambian los
    /// worktrees del plan), pide otra.
    pub(crate) fn poll(&mut self, ctx: &eframe::egui::Context, dirs: Vec<PathBuf>) {
        // Los tests no leen las sesiones del usuario.
        if cfg!(test) {
            return;
        }
        // Otro frame cuando toque volver a leer, aunque nadie toque nada.
        ctx.request_repaint_after(REFRESH);
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(report) => (self.report, self.pending) = (report, None),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.pending = None,
            }
        }
        let fresh = self.asked.is_some_and(|at| at.elapsed() < REFRESH);
        if fresh && self.dirs == dirs {
            return;
        }
        let Some(homes) = Homes::find() else { return };
        (self.asked, self.dirs) = (Some(Instant::now()), dirs.clone());
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Un worktree que reusa el nombre de uno borrado no hereda su consumo: solo cuenta
            // lo posterior a la creación de su carpeta.
            // ponytail: si la carpeta ya no está (o el disco no guarda esa fecha), cuenta todo.
            let agents: Vec<(PathBuf, i64)> = (dirs.into_iter())
                .map(|dir| {
                    let created = std::fs::metadata(&dir).and_then(|m| m.created());
                    (dir, created.map_or(0, seconds))
                })
                .collect();
            let now = seconds(SystemTime::now());
            let _ = tx.send(scan(&homes, &agents, midnight(now)));
            ctx.request_repaint();
        });
        self.pending = Some(rx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude(id: &str, at: &str, output: u64) -> String {
        format!(
            r#"{{"timestamp":"{at}","requestId":"r","message":{{"id":"{id}","model":"claude-opus-5-5","usage":{{"input_tokens":1000000,"output_tokens":{output},"cache_read_input_tokens":1000000,"cache_creation_input_tokens":2000000,"cache_creation":{{"ephemeral_1h_input_tokens":1000000}}}}}}}}"#
        )
    }

    const CODEX_LOG: &str = r#"{"timestamp":"2026-11-29T10:00:00Z","type":"session_meta","payload":{"cwd":"C:\\repo\\wt"}}
{"timestamp":"2026-11-29T10:00:01Z","type":"turn_context","payload":{"model":"gpt-x"}}
{"timestamp":"2026-11-29T10:00:02Z","type":"event_msg","payload":{"type":"token_count","info":null}}
{"timestamp":"2026-11-29T10:00:03Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":40,"output_tokens":10}}}}
{"timestamp":"2026-11-29T10:00:04Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":40,"output_tokens":10}}}}
{"timestamp":"2026-11-29T10:00:05Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":250,"cached_input_tokens":140,"output_tokens":30}}}}"#;

    #[test]
    fn timestamps_and_zones() {
        assert_eq!(epoch("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(epoch("2024-02-29T12:30:05.5Z"), Some(1_709_209_805));
        assert_eq!(epoch("2026-01-01T00:00:00Z"), Some(1_767_225_600));
        assert_eq!(epoch("ayer"), None);
        assert_eq!(offset("a <b> 1 -0330"), Some(-12_600));
        assert_eq!(offset("a <b> 1 +0200"), Some(7_200));
    }

    #[test]
    fn codex_totals_become_one_record_per_answer() {
        let (cwd, records) = codex_session(CODEX_LOG);
        assert_eq!(cwd, r"C:\repo\wt");
        // El evento repetido no suma.
        assert_eq!(records.len(), 2);
        let total = tally(&records, 0)[&(CODEX, "gpt-x".to_string())];
        assert_eq!(
            (total.input, total.cache_read, total.output),
            (110, 140, 30)
        );
    }

    #[test]
    fn each_worktree_gets_its_own_usage_since_it_was_created() {
        let root = std::env::temp_dir().join(format!("orion-usage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let homes = Homes {
            claude: root.join("claude"),
            codex: root.join("codex"),
        };
        let wt = PathBuf::from(r"C:\repo\wt");
        assert_eq!(project_folder(&wt.join("ñ.1")).replace('/', "-").len(), 14);
        let project = homes.claude.join("projects").join(project_folder(&wt));
        let other = homes.claude.join("projects").join("otro");
        let sessions = homes.codex.join("sessions/2026/11/29");
        for dir in [&project.join("s/subagents"), &other, &sessions] {
            std::fs::create_dir_all(dir).unwrap();
        }
        // La respuesta "a" va repetida (y copiada en otra sesión): cuenta su última línea.
        let a = claude("a", "2026-11-29T10:00:00Z", 1);
        let last = claude("a", "2026-11-29T10:00:00Z", 1_000_000);
        let old = claude("viejo", "2026-11-01T10:00:00Z", 5);
        std::fs::write(project.join("1.jsonl"), format!("{old}\n{a}\nroto\n")).unwrap();
        std::fs::write(project.join("2.jsonl"), &last).unwrap();
        let sub = claude("b", "2026-11-29T11:00:00Z", 0);
        std::fs::write(project.join("s/subagents/x.jsonl"), sub).unwrap();
        std::fs::write(
            other.join("3.jsonl"),
            claude("c", "2026-11-29T09:00:00Z", 0),
        )
        .unwrap();
        std::fs::write(sessions.join("r.jsonl"), CODEX_LOG).unwrap();

        let day = epoch("2026-11-29T00:00:00Z").unwrap();
        let report = scan(&homes, &[(wt.clone(), day)], day);
        std::fs::remove_dir_all(&root).unwrap();

        let key = (CLAUDE, "claude-opus-5-5".to_string());
        let mine = &report.agents[&wt];
        assert_eq!(mine[&key].output, 1_000_000);
        assert_eq!(mine[&key].input, 2_000_000);
        assert_eq!(mine.len(), 2); // Claude y Codex
        assert_eq!(report.today.unwrap()[&key].input, 3_000_000);
    }

    #[test]
    fn cost_uses_the_cache_prices_and_config_wins() {
        let (_, record) = claude_line(&claude("a", "2026-11-29T10:00:00Z", 1_000_000)).unwrap();
        let mine = tally([&record], 0);
        // 4 entrada + 20 salida + 0,2 lectura + 5 (5 min) + 8 (1 h).
        assert_eq!(summary(&mine, &[]), "5,0 M tokens · US$ 37,20");
        let custom = [Price {
            model: "claude-opus-5-5".into(),
            input: 1.0,
            output: 1.0,
            cache_read: None,
            cache_write: None,
            cache_write_1h: None,
        }];
        assert_eq!(summary(&mine, &custom), "5,0 M tokens · US$ 5,00");
        assert!(price("claude-haiku-4-5-20251001", &[]).is_some());
        // Un modelo desconocido no toma el precio de uno parecido.
        assert!(price("claude-opus-5-9", &[]).is_none());
        assert_eq!(summary(&Tally::new(), &[]), "sin datos");
        let unknown = codex_session(CODEX_LOG).1;
        let both = merge([&mine, &tally(&unknown, 0)]);
        assert!(summary(&both, &[]).ends_with("US$ 37,20 + modelos sin precio"));
        assert!(summary(&tally(&unknown, 0), &[]).ends_with("sin precio"));
    }
}
