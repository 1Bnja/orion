//! Perfiles de agente: una pestaña que lanza un comando (el agente), opcionalmente en un
//! git worktree propio para que varios agentes trabajen en paralelo sin pisarse.

pub(crate) use crate::git::git;
use crate::logo::Logo;
use crate::pty::ShellKind;
/// Los worktrees viven en su módulo; se reexportan para quien los pide por acá.
pub(crate) use crate::worktree::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Un CLI de agente que Orion sabe abrir. El perfil `[[agent]]` sigue siendo la vía libre para
/// cualquier otro comando; estos son los que ya vienen listos y se detectan solos.
pub(crate) struct Provider {
    /// Theme-aware icon; unsupported brand artwork uses the generic terminal mark.
    pub(crate) logo: Logo,
    /// Nombre para el menú y la paleta.
    pub(crate) name: &'static str,
    /// Programa base; en Windows se prueban `.exe`, `.cmd` y `.bat`.
    binary: &'static str,
    /// Lo que se escribe en la shell para abrirlo.
    pub(crate) command: &'static str,
    /// Una línea para el tooltip: quién lo hace y cómo instalarlo.
    pub(crate) about: &'static str,
    /// Plantilla interactiva con el prompt inicial enviado, nunca un modo de solo impresión.
    pub(crate) executor: Option<&'static str>,
    /// Para qué tareas conviene (le llega al planificador).
    pub(crate) use_for: &'static str,
    /// Comando o documentación oficial de instalación (se muestra en Configuración → Agentes).
    pub(crate) install: &'static str,
    /// Plantilla para lanzarlo con un id de sesión que elige Orion, con `{id}`. None = el CLI no
    /// deja fijarlo al crear la sesión.
    #[allow(dead_code)]
    pub(crate) launch_with_id: Option<&'static str>,
    /// Plantilla para retomarlo. Con `{id}`, retoma esa sesión exacta; sin él, la más reciente de
    /// la carpeta. None = no se puede retomar.
    #[allow(dead_code)]
    pub(crate) resume: Option<&'static str>,
}

/// Los agentes que Orion reconoce sin configurar nada. Para cualquier otro, un `[[agent]]`.
pub(crate) static PROVIDERS: &[Provider] = &[
    Provider {
        name: "Claude Code",
        binary: "claude",
        logo: Logo::Claude,
        command: "claude",
        about: "Anthropic · code.claude.com",
        executor: Some("claude {prompt}"),
        use_for: "programar, revisar código y resolver tareas complejas con Claude",
        install: "https://code.claude.com/docs/en/setup",
        launch_with_id: Some("claude --session-id {id}"),
        resume: Some("claude --resume {id}"),
    },
    Provider {
        name: "Gemini CLI",
        binary: "gemini",
        logo: Logo::Gemini,
        command: "gemini",
        about: "Google · npm i -g @google/gemini-cli",
        executor: Some("gemini --prompt-interactive {prompt}"),
        use_for: "explorar repositorios, programar y revisar código con Gemini",
        install: "https://geminicli.com/docs/get-started/installation/",
        launch_with_id: Some("gemini --session-id {id}"),
        // ponytail: `--resume` solo recibe "latest" o un índice, no un id: retoma la última de la carpeta.
        resume: Some("gemini --resume latest"),
    },
    Provider {
        name: "Antigravity CLI",
        binary: "agy",
        logo: Logo::Generic,
        command: "agy",
        about: "Google · antigravity.google/docs/cli",
        // -i ejecuta el prompt inicial y sigue la sesión interactiva; -p es headless y termina.
        executor: Some("agy -i {prompt}"),
        use_for: "programar, explorar repositorios y revisar código con Antigravity",
        install: "https://antigravity.google/docs/cli/reference/",
        // ponytail: `agy` no fija el id al crear la sesión; solo retoma una conversación existente por id (`--conversation`).
        launch_with_id: None,
        // ponytail: «la más reciente» según `agy --help`; no comprobé si es por carpeta o global.
        resume: Some("agy --continue"),
    },
    Provider {
        name: "Codex",
        binary: "codex",
        logo: Logo::Codex,
        command: "codex",
        about: "OpenAI · npm i -g @openai/codex",
        executor: Some("codex {prompt}"),
        use_for: "implementar cambios, depurar y escribir tests con Codex",
        install: "https://github.com/openai/codex#installation-and-setup",
        // ponytail: `codex` no fija el id al crear la sesión.
        launch_with_id: None,
        // ponytail: no instalado aquí; sacado de la referencia oficial de Codex, no de `codex --help`.
        resume: Some("codex resume --last"),
    },
    Provider {
        name: "OpenCode",
        binary: "opencode",
        logo: Logo::OpenCode,
        command: "opencode",
        about: "open source · opencode.ai",
        executor: Some("opencode --prompt {prompt}"),
        use_for: "programar con el modelo configurado en OpenCode, incluido DeepSeek",
        install: "https://opencode.ai/docs/",
        // ponytail: `opencode --session <id>` retoma una sesión existente; no hay flag para fijar el id al crear.
        launch_with_id: None,
        resume: Some("opencode --continue"),
    },
    Provider {
        name: "Aider",
        binary: "aider",
        logo: Logo::Aider,
        command: "aider",
        about: "cualquier modelo, incluido DeepSeek · aider.chat",
        // --message procesa la respuesta y termina; no abre un chat interactivo.
        executor: None,
        use_for: "editar código con distintos modelos, incluidos DeepSeek y modelos locales",
        install: "https://aider.chat/docs/install.html",
        // ponytail: no hay id de sesión; el historial vive por carpeta.
        launch_with_id: None,
        // ponytail: retoma el historial del repo (`.aider.chat.history.md`), no una sesión; sacado de la referencia de opciones, no de `aider --help`.
        resume: Some("aider --restore-chat-history"),
    },
    Provider {
        name: "Qwen Code",
        binary: "qwen",
        logo: Logo::Qwen,
        command: "qwen",
        about: "Qwen · github.com/QwenLM/qwen-code",
        executor: Some("qwen --prompt-interactive {prompt}"),
        use_for: "implementar cambios y tests con Qwen Code",
        install: "https://github.com/QwenLM/qwen-code#installation",
        // ponytail: `--session-id` aparece solo en una hoja de trucos de terceros, no en la doc oficial.
        launch_with_id: None,
        // ponytail: no instalado aquí; sin id capturado solo sirve «la última». La doc oficial documenta `--resume <id>`.
        resume: Some("qwen --continue"),
    },
    Provider {
        name: "Copilot",
        binary: "copilot",
        logo: Logo::Copilot,
        command: "copilot",
        about: "GitHub · github.com/github/copilot-cli",
        executor: Some("copilot -i {prompt}"),
        use_for: "programar y revisar cambios con GitHub Copilot",
        install: "https://github.com/github/copilot-cli#installation",
        // ponytail: no hay flag para fijar el id al crear; `--resume <id>` existe, pero Orion no captura ids.
        launch_with_id: None,
        // ponytail: no instalado aquí; sacado de la documentación de GitHub Copilot CLI (búsqueda), no de `copilot --help`.
        resume: Some("copilot --continue"),
    },
    Provider {
        name: "Cursor Agent",
        binary: "cursor-agent",
        logo: Logo::Cursor,
        command: "cursor-agent",
        about: "Cursor · cursor.com/docs/cli",
        executor: Some("cursor-agent {prompt}"),
        use_for: "implementar, refactorizar y revisar código con Cursor",
        install: "https://cursor.com/docs/cli/installation",
        // ponytail: no hay flag para fijar el id al crear.
        launch_with_id: None,
        // ponytail: no instalado aquí; la doc oficial muestra `agent --continue` (el binario nuevo se llama `agent`).
        resume: Some("cursor-agent --continue"),
    },
    Provider {
        name: "Goose",
        binary: "goose",
        logo: Logo::Goose,
        command: "goose session",
        about: "open source · github.com/aaif-goose/goose",
        executor: Some("goose run --interactive --text {prompt}"),
        use_for: "programar y automatizar tareas con las herramientas configuradas en Goose",
        install: "https://github.com/aaif-goose/goose#install",
        // ponytail: `--session-id` solo retoma (formato AAAAMMDD_HHMMSS); no fija el id al crear.
        launch_with_id: None,
        // ponytail: sin `--name` ni `--session-id`, retoma la última usada; sacado de docs espejo, no de `goose --help`.
        resume: Some("goose session --resume"),
    },
    Provider {
        name: "Kimi CLI",
        binary: "kimi",
        logo: Logo::Kimi,
        command: "kimi",
        about: "Moonshot AI · moonshotai.github.io/kimi-cli",
        // --prompt sale después de procesar la consulta.
        executor: None,
        use_for: "programar y automatizar tareas con Kimi",
        install: "https://moonshotai.github.io/kimi-cli/en/",
        // ponytail: las docs de kimi-cli y kimi-code no coinciden en las opciones de sesión; sin confirmar con `kimi --help`.
        launch_with_id: None,
        // ponytail: las docs de kimi-cli y kimi-code no coinciden en las opciones de sesión; sin confirmar con `kimi --help`.
        resume: None,
    },
    Provider {
        name: "Ollama",
        binary: "ollama",
        logo: Logo::Ollama,
        // Selector interactivo de integraciones; no fija ni descarga un modelo.
        command: "ollama launch",
        about: "modelos locales e integraciones · ollama.com",
        executor: None,
        use_for: "abrir un agente de código conectado a modelos locales de Ollama",
        install: "https://ollama.com/download",
        // ponytail: `ollama launch` no documenta retomar; pasar `--resume` a Claude Code es una receta sin verificar.
        launch_with_id: None,
        // ponytail: `ollama launch` no documenta retomar; pasar `--resume` a Claude Code es una receta sin verificar.
        resume: None,
    },
];

/// El nombre del programa que abre `command`, sin carpeta, versión ni extensión:
/// `& "C:\Mis apps\claude.exe" -p` es "claude".
fn program_name(command: &str) -> String {
    let mut rest = command.trim();
    rest = rest.strip_prefix('&').unwrap_or(rest).trim_start();
    // Con `npx paquete` y parecidos, el agente es el paquete.
    for runner in ["npx ", "bunx ", "uvx "] {
        rest = rest.strip_prefix(runner).unwrap_or(rest).trim_start();
    }
    let program = match rest.chars().next() {
        Some(quote @ ('"' | '\'')) => rest[1..].split(quote).next(),
        _ => rest.split_whitespace().next(),
    };
    let file = program.unwrap_or_default().rsplit(['/', '\\']).next();
    let name = file.unwrap_or_default().to_ascii_lowercase();
    let name = name.split('@').next().unwrap_or_default();
    let extensions = [".exe", ".cmd", ".bat", ".ps1"];
    let bare = extensions.iter().find_map(|e| name.strip_suffix(e));
    bare.unwrap_or(name).to_string()
}

/// El agente de `PROVIDERS` que abre `command` (venga de un `[[agent]]`, de un ejecutor o de lo
/// que escribiste en la terminal); None si es otro programa.
pub(crate) fn provider_for(command: &str) -> Option<&'static Provider> {
    let name = program_name(command);
    // Los paquetes de npm y pip no siempre se llaman como el programa que instalan.
    let name = match name.as_str() {
        "claude-code" => "claude",
        "gemini-cli" => "gemini",
        "opencode-ai" => "opencode",
        "aider-chat" => "aider",
        other => other,
    };
    PROVIDERS.iter().find(|p| p.binary == name)
}

/// El logo del agente que abre `command`; el genérico si no se reconoce.
pub(crate) fn logo_for(command: &str) -> Logo {
    provider_for(command).map_or(Logo::Generic, |p| p.logo)
}

/// Identificador estable para perfiles y ramas: minúsculas y separadores simples.
pub(crate) fn slug(name: &str) -> String {
    let mut ascii = String::with_capacity(name.len());
    for c in name.to_lowercase().chars() {
        fold(c, &mut ascii);
    }
    let slug = ascii
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() {
        "agent".into()
    } else {
        slug
    }
}

/// La letra sin su acento (`á` → `a`, `ñ` → `n`, `ß` → `ss`). El slug nombra una rama y una
/// carpeta: git acepta los acentos, pero los escapa al listar los worktrees y cualquier script que
/// arme la ruta a mano se tropieza. Lo que no es una letra latina (cirílico, kanji) hace de
/// separador; si no queda nada, `slug` usa "agent".
fn fold(c: char, out: &mut String) {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => out.push('a'),
        'é' | 'è' | 'ê' | 'ë' => out.push('e'),
        'í' | 'ì' | 'î' | 'ï' => out.push('i'),
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => out.push('o'),
        'ú' | 'ù' | 'û' | 'ü' => out.push('u'),
        'ý' | 'ÿ' => out.push('y'),
        'ñ' => out.push('n'),
        'ç' => out.push('c'),
        'ß' => out.push_str("ss"),
        'æ' => out.push_str("ae"),
        'œ' => out.push_str("oe"),
        c if c.is_ascii_alphanumeric() => out.push(c),
        _ => out.push('-'),
    }
}

/// Carpetas donde buscar los CLIs: el PATH y donde los dejan los instaladores.
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    // En Windows no hay HOME: la carpeta personal es USERPROFILE.
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    if let Some(home) = home {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local/bin"));
        dirs.push(home.join(".npm-global/bin"));
        dirs.push(home.join(".bun/bin"));
        dirs.push(home.join(".claude/local"));
    }
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(appdata).join("npm"));
    }
    #[cfg(windows)]
    if let Some(dir) = crate::pty::antigravity_bin_dir() {
        dirs.push(dir);
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs
}

/// Los nombres que puede tener el ejecutable en este sistema.
fn candidates(base: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        vec![
            format!("{base}.exe"),
            format!("{base}.cmd"),
            format!("{base}.bat"),
        ]
    }
    #[cfg(not(windows))]
    {
        vec![base.to_string()]
    }
}

/// El ejecutable de `base` en la primera carpeta que lo tenga (mismo orden que el PATH).
fn find_binary(base: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    candidates(base)
        .into_iter()
        .flat_map(|name| dirs.iter().map(move |d| d.join(&name)))
        .find(|p| p.is_file())
}

/// Un CLI encontrado: listo para usar, o con un shim cuyo destino ya no existe.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Located {
    Ready(PathBuf),
    Broken { missing: PathBuf },
}

/// La primera ruta `"%dp0%\…"` de un shim `.cmd`/`.bat` de npm que no existe.
/// Las líneas `IF EXIST` son opcionales (p. ej. el `node.exe` junto al shim): se saltan.
fn missing_target(shim: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(shim).ok()?;
    let dir = shim.parent()?;
    text.lines()
        .filter(|l| !l.to_ascii_lowercase().contains("if exist"))
        .flat_map(|l| l.split('"').skip(1).step_by(2)) // lo que va entre comillas
        .filter_map(|q| q.strip_prefix("%dp0%"))
        .map(|rest| dir.join(rest.trim_start_matches(['\\', '/'])))
        .find(|p| !p.exists())
}

fn check(path: PathBuf) -> Located {
    let is_shim = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    match is_shim.then(|| missing_target(&path)).flatten() {
        Some(missing) => Located::Broken { missing },
        None => Located::Ready(path),
    }
}

/// Cada cuánto se vuelve a buscar un CLI: así uno recién instalado aparece sin reabrir Orion.
const RESCAN: Duration = Duration::from_secs(5);

/// Dónde está `base` y si sirve; `None` si no está instalado.
/// Buscar recorre todo el PATH (en Windows, miles de archivos: cientos de ms) y la ventana lo
/// pregunta en cada frame. Así que solo la primera vez se busca en el momento; después se
/// contesta con lo último que se encontró y, si tiene más de `RESCAN`, se busca de nuevo en un
/// hilo. La ventana nunca espera.
pub(crate) fn locate(base: &str) -> Option<Located> {
    type Found = HashMap<String, (Instant, Option<Located>)>;
    static CACHE: LazyLock<Mutex<Found>> = LazyLock::new(Default::default);
    static SEARCHING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
    let lock = || CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cached = lock().get(base).cloned();
    let Some((at, found)) = cached else {
        let found = find_binary(base, &search_dirs()).map(check);
        lock().insert(base.into(), (Instant::now(), found.clone()));
        return found;
    };
    let mut searching = SEARCHING.lock().unwrap_or_else(|e| e.into_inner());
    if at.elapsed() >= RESCAN && searching.insert(base.to_string()) {
        let base = base.to_string();
        std::thread::spawn(move || {
            let found = find_binary(&base, &search_dirs()).map(check);
            lock().insert(base.clone(), (Instant::now(), found));
            (SEARCHING.lock().unwrap_or_else(|e| e.into_inner())).remove(&base);
        });
    }
    found
}

/// Qué hay de cada agente de `PROVIDERS`. Se pregunta en cada frame: como `locate`, solo la
/// primera vez busca en el momento; después contesta con lo último y renueva en un hilo.
fn scan() -> Vec<Option<Located>> {
    static CACHE: Mutex<Option<(Instant, Vec<Option<Located>>)>> = Mutex::new(None);
    static SEARCHING: AtomicBool = AtomicBool::new(false);
    let lookup = || {
        let dirs = search_dirs();
        (PROVIDERS.iter())
            .map(|p| find_binary(p.binary, &dirs).map(check))
            .collect::<Vec<_>>()
    };
    let lock = || CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cached = lock().clone();
    let Some((at, found)) = cached else {
        let found = lookup();
        *lock() = Some((Instant::now(), found.clone()));
        return found;
    };
    if at.elapsed() >= RESCAN && !SEARCHING.swap(true, Ordering::AcqRel) {
        std::thread::spawn(move || {
            let found = lookup();
            *lock() = Some((Instant::now(), found));
            SEARCHING.store(false, Ordering::Release);
        });
    }
    found
}

/// Los índices de `PROVIDERS` instalados y sanos, en el mismo orden.
pub(crate) fn installed() -> Vec<usize> {
    let ready = |l: &Option<Located>| matches!(l, Some(Located::Ready(_)));
    let found = scan();
    (0..found.len()).filter(|&i| ready(&found[i])).collect()
}

/// Los agentes con el binario roto: su índice en `PROVIDERS` y la ruta que falta.
pub(crate) fn broken() -> Vec<(usize, PathBuf)> {
    scan()
        .into_iter()
        .enumerate()
        .filter_map(|(i, l)| match l {
            Some(Located::Broken { missing }) => Some((i, missing)),
            _ => None,
        })
        .collect()
}

/// Lo que se escribe en la shell nueva: ir a `dir` (si hay) y lanzar el agente. Una línea por paso,
/// así sirve igual en PowerShell, cmd y WSL.
pub(crate) fn launch_input(shell: &ShellKind, dir: Option<&Path>, command: &str) -> String {
    let cd = dir.map(|d| {
        let quoted = shell.quote_path(&d.to_string_lossy());
        if shell.powershell {
            format!("Set-Location -LiteralPath {quoted}\r")
        } else if shell.name == "cmd" {
            format!("cd /d {quoted}\r") // /d: también cambia de disco
        } else {
            format!("cd {quoted}\r") // WSL, zsh, bash, fish
        }
    });
    // Sin comando (una terminal sola en esa carpeta) no hace falta el Enter de más.
    let run = if command.is_empty() {
        String::new()
    } else {
        format!("{command}\r")
    };
    format!("{}{run}", cd.unwrap_or_default())
}

/// Un id de sesión nuevo: un UUID v4 en texto. Sin `uuid` ni `rand`: cada `RandomState` nuevo trae
/// claves que el sistema siembra al azar, y el hash de nada con esas claves da 64 bits.
// ponytail: no es criptográfico ni secreto; basta para que dos sesiones no compartan id.
// ponytail: estas funciones y los dos campos de `Provider` los usa la restauración de pestañas;
// hasta que se integre, `allow(dead_code)` evita que clippy (-D warnings) falle. Quitarlo al integrar.
#[allow(dead_code)]
pub(crate) fn new_session_id() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut bytes = [0u8; 16];
    for chunk in bytes.chunks_mut(8) {
        let word = RandomState::new().build_hasher().finish();
        chunk.copy_from_slice(&word.to_be_bytes());
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40; // versión 4
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // variante RFC 4122
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// Lo que se escribe para lanzar el agente con el id `id`: reemplaza `{id}` en la plantilla.
#[allow(dead_code)]
pub(crate) fn launch_command_with_id(template: &str, id: &str) -> String {
    template.replace("{id}", id)
}

/// Lo que se escribe para retomar un agente. Con `{id}` y un id, retoma esa sesión; sin `{id}`,
/// retoma la más reciente de la carpeta; sin plantilla, o con `{id}` pero sin id, relanza `original`.
#[allow(dead_code)]
pub(crate) fn resume_command(
    resume: Option<&str>,
    original: &str,
    session_id: Option<&str>,
) -> String {
    match (resume, session_id) {
        (None, _) => original.into(),
        (Some(t), _) if !t.contains("{id}") => t.into(),
        (Some(t), Some(id)) => launch_command_with_id(t, id),
        (Some(_), None) => original.into(),
    }
}

/// La plantilla de retomar del agente `name`, el nombre que guarda la pestaña. Gana el `[[agent]]`
/// con ese nombre (aunque su `resume` sea None); si no hay, el de `PROVIDERS`.
#[allow(dead_code)]
pub(crate) fn resume_template_for(name: &str, agents: &[crate::config::Agent]) -> Option<String> {
    match agents.iter().find(|a| a.name == name) {
        Some(agent) => agent.resume.clone(),
        None => PROVIDERS
            .iter()
            .find(|p| p.name == name)?
            .resume
            .map(String::from),
    }
}

/// Lo mismo que `resume_template_for`, para la plantilla de lanzar con un id.
#[allow(dead_code)]
pub(crate) fn launch_template_for(name: &str, agents: &[crate::config::Agent]) -> Option<String> {
    match agents.iter().find(|a| a.name == name) {
        Some(agent) => agent.launch_with_id.clone(),
        None => PROVIDERS
            .iter()
            .find(|p| p.name == name)?
            .launch_with_id
            .map(String::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pty::SHELLS;

    #[cfg(windows)]
    #[test]
    fn launch_goes_to_the_folder_first() {
        let dir = Some(Path::new(r"C:\repo agente"));
        assert_eq!(
            launch_input(&SHELLS[0], dir, "mi-agente"),
            "Set-Location -LiteralPath 'C:\\repo agente'\rmi-agente\r"
        );
        assert_eq!(
            launch_input(&SHELLS[2], dir, "a"),
            "cd /d \"C:\\repo agente\"\ra\r"
        );
        assert_eq!(
            launch_input(&SHELLS[3], dir, "a"),
            "cd '/mnt/c/repo agente'\ra\r"
        );
        assert_eq!(launch_input(&SHELLS[0], None, "a"), "a\r");
    }

    #[cfg(not(windows))]
    #[test]
    fn launch_goes_to_the_folder_first_on_mac() {
        let dir = Some(Path::new("/Users/ana/mi repo"));
        let zsh = &SHELLS[0];
        assert_eq!(launch_input(zsh, dir, "a"), "cd '/Users/ana/mi repo'\ra\r");
    }

    #[test]
    fn a_provider_is_found_in_the_first_folder_that_has_it() {
        let base = std::env::temp_dir().join(format!("orion-prov-{}", std::process::id()));
        let (a, b) = (base.join("a"), base.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let name = candidates("foo")[0].clone();
        std::fs::write(b.join(&name), "").unwrap();
        assert_eq!(
            find_binary("foo", &[a.clone(), b.clone()]),
            Some(b.join(&name))
        );
        assert_eq!(find_binary("nope", &[a, b]), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(windows)]
    #[test]
    fn cmd_shims_are_ready_or_broken_by_their_target() {
        let base = std::env::temp_dir().join(format!("orion-shim-{}", std::process::id()));
        let exe = base.join(r"node_modules\x\claude.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let shim = |name: &str, body: &str| {
            let p = base.join(name);
            std::fs::write(&p, body).unwrap();
            p
        };
        let body = "@ECHO off\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n)\r\n\"%dp0%\\node_modules\\x\\claude.exe\"   %*\r\n";

        // El destino no existe todavía: roto, y dice cuál falta (el node.exe opcional no cuenta).
        let p = shim("a.cmd", body);
        assert_eq!(
            check(p),
            Located::Broken {
                missing: base.join(r"node_modules\x\claude.exe")
            }
        );

        std::fs::write(&exe, "").unwrap();
        let p = shim("b.cmd", body);
        assert_eq!(check(p.clone()), Located::Ready(p));

        let p = shim("c.cmd", "@echo hola\r\n");
        assert_eq!(check(p.clone()), Located::Ready(p));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn every_provider_has_a_unique_name() {
        let mut names: Vec<&str> = PROVIDERS.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PROVIDERS.len());
    }

    #[test]
    fn providers_draw_their_logo_or_the_generic_fallback() {
        let mut seen = Vec::new();
        for p in PROVIDERS {
            if p.logo != Logo::Generic {
                assert!(!seen.contains(&p.logo), "{}", p.name);
                seen.push(p.logo);
            }
            assert!(p.logo.coverage(16).iter().any(|&a| a > 0), "{}", p.name);
            assert_eq!(logo_for(p.command), p.logo, "{}", p.name);
        }
    }

    #[test]
    fn the_logo_comes_from_the_program_of_the_command() {
        for (command, logo) in [
            ("claude --model claude-sonnet-5-5 'usa codex'", Logo::Claude),
            ("  codex  ", Logo::Codex),
            (r#"& "C:\Mis apps\Claude.EXE" -p"#, Logo::Claude),
            ("/opt/homebrew/bin/aider --model x", Logo::Aider),
            (r".\gemini.cmd", Logo::Gemini),
            ("npx @google/gemini-cli@latest", Logo::Gemini),
            ("opencode -m deepseek/deepseek-v4-pro", Logo::OpenCode),
            ("mi-agente --usa claude", Logo::Generic),
            ("claudex", Logo::Generic),
            ("", Logo::Generic),
            ("\"", Logo::Generic),
        ] {
            assert_eq!(logo_for(command), logo, "{command}");
        }
    }

    #[test]
    fn provider_ids_and_binaries_are_unique() {
        let ids: std::collections::HashSet<_> = PROVIDERS.iter().map(|p| slug(p.name)).collect();
        let binaries: std::collections::HashSet<_> = PROVIDERS.iter().map(|p| p.binary).collect();
        assert_eq!(ids.len(), PROVIDERS.len());
        assert_eq!(binaries.len(), PROVIDERS.len());
        for provider in PROVIDERS {
            assert!(!provider.use_for.is_empty());
            assert!(!provider.install.is_empty());
            if let Some(template) = provider.executor {
                assert!(template.contains("{prompt}"), "{}", provider.name);
                assert_eq!(template.split_whitespace().next(), Some(provider.binary));
            }
            for template in [provider.launch_with_id, provider.resume]
                .into_iter()
                .flatten()
            {
                assert_eq!(template.split_whitespace().next(), Some(provider.binary));
            }
            if let Some(template) = provider.launch_with_id {
                assert!(template.contains("{id}"), "{}", provider.name);
            }
        }
    }

    #[test]
    fn slugs_normalize_separators_and_drop_accents() {
        assert_eq!(slug("Gemini CLI"), "gemini-cli");
        assert_eq!(slug("  Mi__Agente / rápido! "), "mi-agente-rapido");
        // Una rama y una carpeta en ASCII, aunque el título venga con tildes.
        assert_eq!(slug("Agregar pie de página"), "agregar-pie-de-pagina");
        assert_eq!(slug("Año nuevo, ¿qué tal?"), "ano-nuevo-que-tal");
        assert_eq!(slug("Straße für Köln"), "strasse-fur-koln");
        // Lo que no es latino no deja nada que nombrar.
        assert_eq!(slug("日本語"), "agent");
        assert_eq!(slug("---"), "agent");
        assert_eq!(slug(""), "agent");
    }

    #[test]
    fn an_accented_title_still_gives_an_ascii_folder_and_branch() {
        let repo = std::env::temp_dir().join(format!("orion-tilde-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();
        let run = |args: &[&str]| git(&repo, args).unwrap();
        run(&["init", "-q"]);
        run(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "x",
        ]);

        // Los títulos los escribe el planificador, y en español vienen con tildes.
        let wt = create_worktree(&repo, "Agregar pie de página", None).unwrap();
        assert_eq!(wt.file_name().unwrap(), "agregar-pie-de-pagina-1");
        assert_eq!(
            git(&wt, &["branch", "--show-current"]).unwrap(),
            "orion/agregar-pie-de-pagina-1"
        );
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn resume_command_resumes_the_exact_session_or_the_last_one_or_relaunches() {
        // Con {id} y un id, retoma esa sesión exacta.
        assert_eq!(
            resume_command(Some("claude --resume {id}"), "claude", Some("abc")),
            "claude --resume abc"
        );
        // Con {id} y sin id no hay sesión que retomar: se relanza de cero.
        assert_eq!(
            resume_command(Some("claude --resume {id}"), "claude", None),
            "claude"
        );
        // Sin {id} retoma «la última» de la carpeta, tenga o no id.
        assert_eq!(
            resume_command(Some("codex resume --last"), "codex", None),
            "codex resume --last"
        );
        assert_eq!(
            resume_command(Some("codex resume --last"), "codex", Some("abc")),
            "codex resume --last"
        );
        // Sin plantilla, el CLI no se puede retomar: se relanza el comando original.
        assert_eq!(resume_command(None, "aider", Some("abc")), "aider");
    }

    #[test]
    fn launch_command_with_id_fills_the_placeholder() {
        assert_eq!(
            launch_command_with_id("claude --session-id {id}", "1234"),
            "claude --session-id 1234"
        );
        assert_eq!(launch_command_with_id("codex", "1234"), "codex");
    }

    #[test]
    fn session_ids_are_uuid_v4_and_differ() {
        let (a, b) = (new_session_id(), new_session_id());
        assert_ne!(a, b);
        for id in [&a, &b] {
            let parts: Vec<&str> = id.split('-').collect();
            let lengths: Vec<usize> = parts.iter().map(|p| p.len()).collect();
            assert_eq!(lengths, [8, 4, 4, 4, 12], "{id}");
            assert!(
                id.chars()
                    .all(|c| c == '-' || (c.is_ascii_hexdigit() && !c.is_ascii_uppercase())),
                "{id}"
            );
            assert!(parts[2].starts_with('4'), "{id}");
            assert!(
                matches!(parts[3].chars().next(), Some('8' | '9' | 'a' | 'b')),
                "{id}"
            );
        }
    }

    #[test]
    fn claude_code_resumes_its_exact_session() {
        let claude = PROVIDERS.iter().find(|p| p.name == "Claude Code").unwrap();
        assert_eq!(claude.launch_with_id, Some("claude --session-id {id}"));
        assert!(claude.resume.is_some_and(|t| t.contains("{id}")));
    }

    #[test]
    fn a_profile_with_the_name_of_a_tab_overrides_the_provider() {
        let profile = crate::config::Agent {
            name: "Claude Code".into(),
            id: None,
            use_for: None,
            executor: None,
            command: "claude --model x".into(),
            worktree: false,
            resume: None,
            launch_with_id: Some("claude --session-id {id}".into()),
        };
        // El perfil manda: sin resume propio, no se retoma (aunque el proveedor sí pueda).
        assert_eq!(
            resume_template_for("Claude Code", std::slice::from_ref(&profile)),
            None
        );
        assert_eq!(
            launch_template_for("Claude Code", std::slice::from_ref(&profile)).as_deref(),
            Some("claude --session-id {id}")
        );
        assert_eq!(
            resume_template_for("Claude Code", &[]).as_deref(),
            Some("claude --resume {id}")
        );
        assert_eq!(resume_template_for("Nadie", &[]), None);
    }
}
