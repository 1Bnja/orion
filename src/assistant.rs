//! Asistente de la terminal: cuando un comando falla y se lo pides (Cmd+I, o Ctrl+Shift+I), le
//! pregunta a un modelo de lenguaje por qué y qué escribir para arreglarlo. La respuesta aparece
//! junto al prompt (`app::assist`) y → la escribe en la línea, sin ejecutarla: el Enter siempre
//! lo das tú.
//!
//! Habla dos protocolos, que cubren casi todo:
//! - **Ollama** (`/api/chat`): local, gratis y sin red.
//! - **Compatible con OpenAI** (`/chat/completions`): DeepSeek, OpenAI, Groq, LM Studio, vLLM o
//!   un servidor propio.
//!
//! Igual que `update`, usa el `curl` del sistema y no una librería de red. Toda la petición (la
//! URL, la clave y el cuerpo) va por stdin como archivo de configuración de curl (`-K -`): así la
//! clave no se ve en la lista de procesos y la salida de tus comandos no toca el disco.
//!
//! La clave no se guarda en config.toml: ahí va el *nombre* de una variable de entorno.
//!
//! Todo corre en un hilo aparte que avisa por un canal; la sesión lo mira en cada frame.

use crate::i18n::{t, tf};
use serde_json::{Value, json};
use std::io::Write;
use std::process::Stdio;
use std::sync::mpsc::{Receiver, channel};

/// Con qué protocolo se habla con el modelo.
#[derive(serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Protocol {
    #[default]
    Ollama,
    /// Compatible con la API de OpenAI (DeepSeek, OpenAI, Groq, LM Studio, vLLM…).
    OpenAi,
}

impl Protocol {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::OpenAi => "openai",
        }
    }
}

/// La sección `[assistant]` de config.toml.
#[derive(serde::Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct AssistantSettings {
    /// Apagado por defecto: es opcional y, con un proveedor en la nube, la salida sale de tu equipo.
    pub(crate) enabled: bool,
    pub(crate) provider: Protocol,
    /// Vacío = la de Ollama en este equipo (`OLLAMA_URL`). Con OpenAI hay que darla.
    pub(crate) base_url: String,
    pub(crate) model: String,
    /// Nombre de la variable de entorno con la clave (ej. `DEEPSEEK_API_KEY`). Vacío = sin clave.
    pub(crate) api_key_env: String,
    /// Preguntar solo cuando un comando falla, sin esperar al atajo (Cmd+I / Ctrl+Shift+I).
    /// Apagado por defecto: así no se gasta ni se espera por errores que ya entiendes.
    pub(crate) auto_suggest: bool,
    /// Cuántas líneas del final de la salida se mandan.
    pub(crate) max_output_lines: usize,
}

impl Default for AssistantSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: Protocol::Ollama,
            base_url: String::new(),
            model: String::new(),
            api_key_env: String::new(),
            auto_suggest: false,
            max_output_lines: 60,
        }
    }
}

/// Dónde escucha Ollama si no se dice otra cosa.
pub(crate) const OLLAMA_URL: &str = "http://localhost:11434";

/// Un proveedor con sus valores de partida, para llenar la configuración de un clic.
pub(crate) struct Preset {
    pub(crate) name: &'static str,
    pub(crate) provider: Protocol,
    pub(crate) base_url: &'static str,
    pub(crate) model: &'static str,
    pub(crate) api_key_env: &'static str,
}

/// ponytail: los nombres de modelo de cada proveedor cambian con el tiempo; estos son solo un
/// punto de partida y se pueden editar en Configuración → Asistente.
pub(crate) const PRESETS: [Preset; 3] = [
    Preset {
        name: "Ollama (local)",
        provider: Protocol::Ollama,
        base_url: "",
        model: "",
        api_key_env: "",
    },
    Preset {
        name: "DeepSeek",
        provider: Protocol::OpenAi,
        base_url: "https://api.deepseek.com",
        model: "deepseek-chat",
        api_key_env: "DEEPSEEK_API_KEY",
    },
    Preset {
        name: "Compatible con OpenAI",
        provider: Protocol::OpenAi,
        base_url: "https://api.openai.com/v1",
        model: "",
        api_key_env: "OPENAI_API_KEY",
    },
];

impl AssistantSettings {
    /// Lo que falta para poder preguntar, o None si está listo.
    pub(crate) fn missing(&self) -> Option<&'static str> {
        if self.model.trim().is_empty() {
            return Some(t("Elige un modelo"));
        }
        if self.provider == Protocol::OpenAi && self.base_url.trim().is_empty() {
            return Some(t("Falta la URL de la API"));
        }
        None
    }

    /// Si los datos salen de este equipo. Solo se distingue el caso obvio (localhost).
    pub(crate) fn is_remote(&self) -> bool {
        let url = self.url_base();
        !["://localhost", "://127.0.0.1", "://[::1]"]
            .iter()
            .any(|local| url.contains(local))
    }

    fn url_base(&self) -> String {
        let base = self.base_url.trim().trim_end_matches('/');
        if base.is_empty() && self.provider == Protocol::Ollama {
            OLLAMA_URL.into()
        } else {
            base.into()
        }
    }

    fn endpoint(&self) -> String {
        let base = self.url_base();
        match self.provider {
            Protocol::Ollama => format!("{base}/api/chat"),
            Protocol::OpenAi => format!("{base}/chat/completions"),
        }
    }
}

/// Un comando que terminó con error: lo que se le cuenta al modelo.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Failure {
    pub(crate) command: String,
    pub(crate) exit_code: i32,
    pub(crate) output: String,
    pub(crate) cwd: Option<String>,
    pub(crate) shell: &'static str,
}

/// Lo que propone el modelo.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Suggestion {
    /// Por qué falló, en una frase.
    pub(crate) explanation: String,
    /// Qué escribir para arreglarlo; vacío si el modelo no tiene uno seguro.
    pub(crate) command: String,
}

const SYSTEM_PROMPT: &str = "Eres el asistente de una terminal. Un comando acaba de fallar. \
Responde SOLO con un objeto JSON, sin texto alrededor: \
{\"explicacion\": \"...\", \"comando\": \"...\"}. \
\"explicacion\": por qué falló y qué hace el arreglo, en español, en una o dos frases cortas \
(35 palabras como mucho). \
\"comando\": un único comando, en una sola línea, para la shell y el sistema indicados, que \
arregle el error o sea el siguiente paso; \"\" si no hay uno claro y seguro. \
La persona lo revisa antes de ejecutarlo. No agregues sudo, --force ni -f si el error no lo pide, \
y si el arreglo borra o sobrescribe algo, que toque solo lo que el comando original quería tocar.";

/// Los mensajes de la conversación: instrucciones y el comando que falló.
fn messages(failure: &Failure, max_lines: usize) -> Value {
    let output = tail(&redact(&failure.output), max_lines.max(1));
    let cwd = failure.cwd.as_deref().map(redact).unwrap_or_default();
    let user = format!(
        "Shell: {} · Sistema: {} · Carpeta: {}\nComando: {}\nCódigo de salida: {}\n\
         Salida (últimas líneas):\n{}",
        failure.shell,
        std::env::consts::OS,
        if cwd.is_empty() { "?" } else { &cwd },
        redact(&failure.command),
        failure.exit_code,
        if output.is_empty() {
            "(sin salida)"
        } else {
            &output
        },
    );
    json!([
        {"role": "system", "content": SYSTEM_PROMPT},
        {"role": "user", "content": user},
    ])
}

/// El cuerpo JSON de la petición.
fn request_body(settings: &AssistantSettings, messages: Value) -> Value {
    let model = settings.model.trim();
    match settings.provider {
        // `format: json` obliga a Ollama a devolver JSON válido.
        Protocol::Ollama => json!({
            "model": model,
            "messages": messages,
            "stream": false,
            "format": "json",
            "options": {"temperature": 0.2},
        }),
        // Sin `response_format`: no todos los servidores compatibles lo aceptan; el prompt basta
        // y `parse_suggestion` tolera texto alrededor del JSON.
        Protocol::OpenAi => json!({
            "model": model,
            "messages": messages,
            "temperature": 0.2,
            "stream": false,
        }),
    }
}

/// Un valor entre comillas para el archivo de configuración de curl (admite `\\` y `\"`).
fn curl_quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Marca que separa la respuesta del código HTTP que escribe curl al final (`write-out`).
const STATUS_MARK: &str = "\n@@orion-http:";

/// El archivo de configuración de curl con toda la petición. Va por stdin, nunca a disco.
fn curl_config(settings: &AssistantSettings, key: Option<&str>, body: &Value) -> String {
    let mut lines = vec![
        format!("url = {}", curl_quote(&settings.endpoint())),
        "silent".into(),
        "show-error".into(),
        "connect-timeout = 5".into(),
        // Ollama carga el modelo en memoria la primera vez: puede tardar.
        "max-time = 90".into(),
        "header = \"Content-Type: application/json\"".into(),
        format!(
            "write-out = {}",
            curl_quote(&format!("{STATUS_MARK}%{{http_code}}"))
        ),
        format!("data-binary = {}", curl_quote(&body.to_string())),
    ];
    if let Some(key) = key {
        lines.push(format!(
            "header = {}",
            curl_quote(&format!("Authorization: Bearer {key}"))
        ));
    }
    lines.join("\n") + "\n"
}

/// La clave de la API, leída de la variable de entorno configurada.
fn api_key(settings: &AssistantSettings) -> Result<Option<String>, String> {
    let name = settings.api_key_env.trim();
    if name.is_empty() {
        return Ok(None);
    }
    let found = std::env::var(name)
        .ok()
        .filter(|k| !k.trim().is_empty())
        .or_else(|| login_shell_var(name));
    match found {
        Some(key) => Ok(Some(key.trim().to_string())),
        None => Err(tf(
            "Falta la variable de entorno {variable}",
            &[("variable", name)],
        )),
    }
}

/// Una variable tal como la ve tu shell. En macOS, Orion abierto desde el Dock no hereda lo que
/// exportas en `.zshrc`; se le pregunta a la shell una vez y se recuerda mientras Orion siga abierto.
/// ponytail: corre tu perfil entero (-l -i), con un tope de 5 s; un perfil que pida algo por
/// teclado no llega a contestar y la variable se da por faltante.
#[cfg(unix)]
fn login_shell_var(name: &str) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CACHE: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    if let Some(known) = CACHE.lock().ok()?.get_or_insert_default().get(name) {
        return known.clone();
    }
    const MARK: &str = "@@orion-var:";
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let script = format!("printf '\\n{MARK}%s' \"${{{name}}}\"");
    let mut child = std::process::Command::new(shell)
        .args(["-l", "-i", "-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    let value = loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let mut out = String::new();
                std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
                let value = out.rsplit_once(MARK).map(|(_, v)| v.trim().to_string());
                break value.filter(|v| !v.is_empty());
            }
            Ok(None) if start.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                break None;
            }
        }
    };
    CACHE
        .lock()
        .ok()?
        .get_or_insert_default()
        .insert(name.into(), value.clone());
    value
}

/// En Windows las variables del usuario ya llegan a Orion (las lee del registro al abrir).
#[cfg(not(unix))]
fn login_shell_var(_name: &str) -> Option<String> {
    None
}

/// Manda la petición y devuelve el texto que contestó el modelo. Bloquea: va en un hilo.
fn chat(settings: &AssistantSettings, messages: Value) -> Result<String, String> {
    if let Some(missing) = settings.missing() {
        return Err(missing.into());
    }
    let key = api_key(settings)?;
    let config = curl_config(settings, key.as_deref(), &request_body(settings, messages));
    let mut child = crate::process::quiet(crate::process::CURL)
        .args(["-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            tf(
                "No pude ejecutar curl: {error}",
                &[("error", &e.to_string())],
            )
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(config.as_bytes()).map_err(|e| {
            tf(
                "No pude hablar con curl: {error}",
                &[("error", &e.to_string())],
            )
        })?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| tf("curl falló: {error}", &[("error", &e.to_string())]))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let Some((body, status)) = stdout.rsplit_once(STATUS_MARK) else {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(match err.trim() {
            "" => t("No hubo respuesta").into(),
            e => connection_error(settings, e),
        });
    };
    let status: u16 = status.trim().parse().unwrap_or(0);
    if status == 0 {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(connection_error(settings, err.trim()));
    }
    let json: Value = serde_json::from_str(body).map_err(|_| {
        tf(
            "Respuesta inesperada (HTTP {estado})",
            &[("estado", &status.to_string())],
        )
    })?;
    if !(200..300).contains(&status) {
        return Err(api_error(&json)
            .unwrap_or_else(|| tf("Error HTTP {estado}", &[("estado", &status.to_string())])));
    }
    reply_text(settings.provider, &json).ok_or_else(|| t("La respuesta no trae texto").into())
}

/// Un error de conexión, dicho de forma útil (sin Ollama en marcha es lo más común).
fn connection_error(settings: &AssistantSettings, curl_error: &str) -> String {
    if settings.provider == Protocol::Ollama && !settings.is_remote() {
        t("Ollama no responde: ¿está en marcha? (ollama serve)").into()
    } else {
        // curl: (6) Could not resolve host: … → sin el prefijo.
        let text = curl_error.split_once(") ").map_or(curl_error, |(_, t)| t);
        tf("Sin conexión: {detalle}", &[("detalle", text)])
    }
}

/// El mensaje de error que devuelve la API: `{"error": "…"}` (Ollama) o
/// `{"error": {"message": "…"}}` (OpenAI).
fn api_error(json: &Value) -> Option<String> {
    let error = json.get("error")?;
    let text = error
        .as_str()
        .or_else(|| error.get("message")?.as_str())?
        .trim();
    (!text.is_empty()).then(|| text.chars().take(160).collect())
}

/// El texto de la respuesta según el protocolo.
fn reply_text(provider: Protocol, json: &Value) -> Option<String> {
    let text = match provider {
        Protocol::Ollama => json.pointer("/message/content"),
        Protocol::OpenAi => json.pointer("/choices/0/message/content"),
    }?;
    Some(text.as_str()?.to_string())
}

/// Lee `{"explicacion": …, "comando": …}` del texto del modelo. Tolera un bloque ```json,
/// texto antes o después y las claves en inglés.
pub(crate) fn parse_suggestion(text: &str) -> Option<Suggestion> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    let json: Value = serde_json::from_str(text.get(start..=end)?).ok()?;
    let field = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| json.get(k)?.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let explanation = one_line(&field(&["explicacion", "explicación", "explanation"]), 400);
    let command = clean_command(&field(&["comando", "command"]));
    (!explanation.is_empty() || !command.is_empty()).then_some(Suggestion {
        explanation,
        command,
    })
}

/// Un comando que se puede escribir en la shell: una sola línea, sin caracteres de control.
/// Si el modelo devolvió varias líneas, no se adivina cuál: no hay comando.
fn clean_command(text: &str) -> String {
    let text = text.trim().trim_matches('`').trim();
    let text = text.strip_prefix("$ ").unwrap_or(text);
    if text.lines().count() > 1 || text.chars().count() > 400 {
        return String::new();
    }
    text.chars().filter(|c| !c.is_control()).collect()
}

/// Una línea de como mucho `max` caracteres.
fn one_line(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    flat.chars().take(max - 1).collect::<String>() + "…"
}

/// Las últimas `n` líneas.
fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Prefijos de claves conocidas (OpenAI, GitHub, Slack, AWS, GitLab…).
const SECRET_PREFIXES: [&str; 9] = [
    "sk-",
    "ghp_",
    "gho_",
    "ghs_",
    "github_pat_",
    "xoxb-",
    "xoxp-",
    "AKIA",
    "glpat-",
];

/// Palabras que, como nombre de una variable o cabecera, anuncian un secreto.
const SECRET_NAMES: [&str; 6] = ["key", "token", "secret", "password", "passwd", "pwd"];

const HIDDEN: &str = "[oculto]";

/// Tapa los secretos obvios antes de mandar el texto: `API_KEY=…`, `password: …`,
/// `Authorization: Bearer …` y claves con prefijos conocidos.
/// ponytail: son reglas simples, palabra por palabra; un secreto sin nombre ni prefijo
/// reconocible pasa igual. Por eso la configuración avisa antes de usar un proveedor remoto.
pub(crate) fn redact(text: &str) -> String {
    text.lines().map(redact_line).collect::<Vec<_>>().join("\n")
}

fn redact_line(line: &str) -> String {
    let words: Vec<&str> = line.split(' ').collect();
    let mut out = Vec::with_capacity(words.len());
    // La palabra anterior anunciaba un secreto (`password:`, `Bearer`): esta es el valor.
    let mut hide_next = false;
    for word in words {
        if word.is_empty() {
            out.push(String::new());
            continue;
        }
        if hide_next {
            hide_next = false;
            out.push(HIDDEN.into());
            continue;
        }
        let bare = word.trim_matches(|c: char| "\"'`(),;".contains(c));
        if bare.len() >= 12 && SECRET_PREFIXES.iter().any(|p| bare.starts_with(p)) {
            out.push(word.replace(bare, HIDDEN));
            continue;
        }
        if bare.eq_ignore_ascii_case("bearer") || bare.eq_ignore_ascii_case("basic") {
            hide_next = true;
            out.push(word.into());
            continue;
        }
        if let Some(at) = word.find(['=', ':']) {
            let (name, value) = (&word[..at], &word[at + 1..]);
            let named = {
                let name = name.to_ascii_lowercase();
                SECRET_NAMES.iter().any(|s| name.contains(s))
            };
            if named {
                let value = value.trim_matches(|c: char| "\"'".contains(c));
                if value.is_empty() {
                    hide_next = true; // `password: hunter2`
                    out.push(word.into());
                } else {
                    out.push(format!("{}{HIDDEN}", &word[..=at]));
                }
                continue;
            }
        }
        out.push(word.into());
    }
    out.join(" ")
}

/// Pide en un hilo aparte la sugerencia para un comando que falló. `done` se llama al terminar
/// (para pedir un repintado); el resultado llega por el canal.
pub(crate) fn suggest(
    settings: AssistantSettings,
    failure: Failure,
    done: impl FnOnce() + Send + 'static,
) -> Receiver<Result<Suggestion, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let messages = messages(&failure, settings.max_output_lines);
        let result = chat(&settings, messages).and_then(|text| {
            parse_suggestion(&text).ok_or_else(|| t("El modelo no devolvió una sugerencia").into())
        });
        // Si la sesión ya no espera esta respuesta (otro comando, se cerró), nadie la recibe.
        let _ = tx.send(result);
        done();
    });
    rx
}

/// Una pregunta corta para «Probar» en Configuración: confirma la URL, la clave y el modelo.
pub(crate) fn test(
    settings: AssistantSettings,
    done: impl FnOnce() + Send + 'static,
) -> Receiver<Result<String, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let messages = json!([{"role": "user", "content": "Responde solo con: {\"ok\": true}"}]);
        let result = chat(&settings, messages).map(|_| t("Responde bien").to_string());
        let _ = tx.send(result);
        done();
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure() -> Failure {
        Failure {
            command: "rm build".into(),
            exit_code: 1,
            output: "rm: build: is a directory".into(),
            cwd: Some("/tmp/proyecto".into()),
            shell: "zsh",
        }
    }

    #[test]
    fn reads_the_suggestion_with_noise_around() {
        let text = "Claro:\n```json\n{\"explicacion\": \"build es una carpeta\", \
                    \"comando\": \"rm -r build\"}\n```";
        let s = parse_suggestion(text).unwrap();
        assert_eq!(s.explanation, "build es una carpeta");
        assert_eq!(s.command, "rm -r build");
        // En inglés también.
        let s = parse_suggestion(r#"{"explanation": "x", "command": "`ls -la`"}"#).unwrap();
        assert_eq!(s.command, "ls -la");
        assert!(parse_suggestion("sin json").is_none());
        assert!(parse_suggestion(r#"{"explicacion": "", "comando": ""}"#).is_none());
    }

    #[test]
    fn a_command_is_one_clean_line() {
        assert_eq!(clean_command("$ git status"), "git status");
        assert_eq!(clean_command("cd ..\nrm -r build"), "");
        assert_eq!(clean_command("echo hola\x1b[31m"), "echo hola[31m");
        assert_eq!(clean_command("x\r"), "x");
    }

    #[test]
    fn hides_obvious_secrets() {
        assert_eq!(redact("API_KEY=abc123"), "API_KEY=[oculto]");
        assert_eq!(
            redact("export GITHUB_TOKEN=\"abc\""),
            "export GITHUB_TOKEN=[oculto]"
        );
        assert_eq!(
            redact("curl -H \"Authorization: Bearer abcdef\" url"),
            "curl -H \"Authorization: Bearer [oculto] url"
        );
        assert_eq!(redact("password: hunter2 ok"), "password: [oculto] ok");
        assert_eq!(redact("usa sk-abcdefghijklmnop ya"), "usa [oculto] ya");
        // Lo normal queda igual, espacios incluidos.
        let plain = "rm: build:  is a directory\n  linea 2";
        assert_eq!(redact(plain), plain);
    }

    #[test]
    fn sends_only_the_tail_of_the_output() {
        let mut f = failure();
        f.output = (1..=100)
            .map(|i| format!("línea {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let msgs = messages(&f, 3);
        let user = msgs[1]["content"].as_str().unwrap();
        assert!(user.contains("línea 98\nlínea 99\nlínea 100"));
        assert!(!user.contains("línea 97"));
        assert!(user.contains("Comando: rm build"));
        assert!(user.contains("Código de salida: 1"));
    }

    #[test]
    fn the_curl_config_quotes_everything() {
        let settings = AssistantSettings {
            provider: Protocol::OpenAi,
            base_url: "https://api.deepseek.com/".into(),
            model: "deepseek-chat".into(),
            ..Default::default()
        };
        let body = json!({"texto": "con \"comillas\" y \\ y\nsalto"});
        let config = curl_config(&settings, Some("k\"ey"), &body);
        assert!(config.contains("url = \"https://api.deepseek.com/chat/completions\""));
        assert!(config.contains(r#"header = "Authorization: Bearer k\"ey""#));
        // El cuerpo: una línea, con las barras y comillas del JSON escapadas otra vez.
        let data = config
            .lines()
            .find(|l| l.starts_with("data-binary"))
            .unwrap();
        assert_eq!(
            data,
            r#"data-binary = "{\"texto\":\"con \\\"comillas\\\" y \\\\ y\\nsalto\"}""#
        );
        // Sin clave, no hay cabecera.
        assert!(!curl_config(&settings, None, &body).contains("Authorization"));
    }

    #[test]
    fn ollama_is_local_by_default() {
        let s = AssistantSettings::default();
        assert_eq!(s.endpoint(), "http://localhost:11434/api/chat");
        assert!(!s.is_remote());
        assert_eq!(s.missing(), Some("Elige un modelo"));
        let remote = AssistantSettings {
            provider: Protocol::OpenAi,
            model: "m".into(),
            ..Default::default()
        };
        assert_eq!(remote.missing(), Some("Falta la URL de la API"));
    }

    #[test]
    fn reads_replies_and_errors_of_both_protocols() {
        let ollama = json!({"message": {"role": "assistant", "content": "hola"}});
        assert_eq!(
            reply_text(Protocol::Ollama, &ollama).as_deref(),
            Some("hola")
        );
        let openai = json!({"choices": [{"message": {"content": "hola"}}]});
        assert_eq!(
            reply_text(Protocol::OpenAi, &openai).as_deref(),
            Some("hola")
        );
        assert_eq!(
            api_error(&json!({"error": "model not found"})).as_deref(),
            Some("model not found")
        );
        assert_eq!(
            api_error(&json!({"error": {"message": "Invalid API key"}})).as_deref(),
            Some("Invalid API key")
        );
    }

    /// Un servidor HTTP de una sola respuesta en 127.0.0.1: devuelve su URL y, al terminar, la
    /// petición que recibió (cabeceras y cuerpo).
    fn one_shot_server(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{BufRead, BufReader, Read};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        );
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
                head += &line;
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            reader.get_mut().write_all(response.as_bytes()).unwrap();
            head + &String::from_utf8(body).unwrap()
        });
        (url, handle)
    }

    // Habla con el curl del sistema, contra un servidor en este mismo proceso: prueba que curl
    // entiende la petición que le llega por stdin.
    #[test]
    fn a_real_curl_sends_the_request_and_reads_the_reply() {
        let reply = json!({"choices": [{"message": {
            "content": "{\"explicacion\": \"build es una carpeta\", \"comando\": \"rm -r build\"}"
        }}]});
        let (url, server) = one_shot_server("200 OK", &reply.to_string());
        // Una variable que existe en cualquier sistema hace de clave.
        let settings = AssistantSettings {
            provider: Protocol::OpenAi,
            base_url: url,
            model: "modelo-de-prueba".into(),
            api_key_env: "PATH".into(),
            ..Default::default()
        };
        let text = chat(&settings, messages(&failure(), 10)).unwrap();
        let request = server.join().unwrap();
        assert!(request.starts_with("POST /chat/completions "), "{request}");
        let path = std::env::var("PATH").unwrap();
        assert!(request.contains(&format!("Authorization: Bearer {}", path.trim())));
        let body = &request[request.find('{').unwrap()..];
        let body: Value = serde_json::from_str(body).unwrap();
        assert_eq!(body["model"], "modelo-de-prueba");
        assert!(
            body["messages"][1]["content"]
                .as_str()
                .unwrap()
                .contains("Comando: rm build")
        );
        let s = parse_suggestion(&text).unwrap();
        assert_eq!(s.command, "rm -r build");
    }

    #[test]
    fn a_real_curl_reports_the_api_error() {
        let error = json!({"error": {"message": "Invalid API key"}});
        let (url, server) = one_shot_server("401 Unauthorized", &error.to_string());
        let settings = AssistantSettings {
            provider: Protocol::Ollama,
            base_url: url,
            model: "m".into(),
            ..Default::default()
        };
        let result = chat(&settings, messages(&failure(), 10));
        server.join().unwrap();
        assert_eq!(result, Err("Invalid API key".into()));
    }

    // A mano, con Ollama en marcha: ORION_TEST_MODEL=llama3.1:8b cargo test real_ollama -- --ignored
    #[test]
    #[ignore]
    fn real_ollama_suggests_a_fix() {
        let settings = AssistantSettings {
            enabled: true,
            model: std::env::var("ORION_TEST_MODEL").unwrap_or_else(|_| "llama3.1:8b".into()),
            ..Default::default()
        };
        let text = chat(&settings, messages(&failure(), 10)).unwrap();
        let s = parse_suggestion(&text).unwrap_or_else(|| panic!("sin sugerencia: {text}"));
        println!("{s:?}");
        assert!(!s.command.is_empty() || !s.explanation.is_empty());
    }
}
