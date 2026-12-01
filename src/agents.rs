//! Perfiles de agente: una pestaña que lanza un comando (el agente), opcionalmente en un
//! git worktree propio para que varios agentes trabajen en paralelo sin pisarse.

use crate::logo::Logo;
use crate::pty::ShellKind;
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

/// Corre git en `dir` y devuelve lo que imprimió, o su mensaje de error.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = crate::update::quiet("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("no encuentro git ({e})"))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    if out.status.success() {
        Ok(text(&out.stdout))
    } else {
        // Algunos errores llegan por la salida normal: un `merge` que choca cuenta el conflicto
        // ahí y deja la de errores vacía.
        let err = text(&out.stderr);
        Err(if err.is_empty() {
            text(&out.stdout)
        } else {
            err
        })
    }
}

/// La carpeta raíz del repo git que contiene a `dir` (error si no está en uno).
pub(crate) fn repo_root(dir: &Path) -> Result<PathBuf, String> {
    git(dir, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

/// Crea un worktree en `<raíz del repo>/.orion/worktrees/agente-N`, en una rama nueva `orion/agente-N`.
/// `.orion/.gitignore` (con `*`) lo mantiene fuera del `git status` sin tocar el `.gitignore` del usuario.
/// Parte de `from` (una rama o commit) o, sin base, del HEAD del repo.
/// Después copia lo que liste `.worktreeinclude` (por ejemplo `.env`); si esa copia falla, el worktree queda igual.
/// ponytail: corre en el hilo de la ventana (git tarda poco); en repos enormes convendría un hilo aparte.
pub(crate) fn create_worktree(
    dir: &Path,
    agent: &str,
    from: Option<&str>,
) -> Result<PathBuf, String> {
    let root = repo_root(dir)?;
    let slug = slug(agent);
    let base = root.join(".orion");
    let folder = base.join("worktrees");
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("no pude crear {}: {e}", folder.display()))?;
    let ignore = base.join(".gitignore");
    if !ignore.exists() {
        let _ = std::fs::write(
            &ignore, "*
",
        );
    }
    for n in 1.. {
        let path = folder.join(format!("{slug}-{n}"));
        let branch = format!("orion/{slug}-{n}");
        let taken = git(
            &root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        );
        if path.exists() || taken.is_ok() {
            continue;
        }
        let target = path.to_string_lossy();
        let mut args = vec!["worktree", "add", "-b", &branch, &target];
        args.extend(from);
        git(&root, &args)?;
        copy_included(&root, &path);
        return Ok(path);
    }
    unreachable!()
}

/// La rama del worktree que `create_worktree` creó en `path`: la carpeta y la rama se nombran
/// juntas (`…/worktrees/agente-1` ↔ `orion/agente-1`), así que se deduce sin preguntarle a git.
/// None si la ruta no tiene nombre de carpeta.
pub(crate) fn worktree_branch(path: &Path) -> Option<String> {
    let folder = path.file_name()?.to_str()?;
    Some(format!("orion/{folder}"))
}

/// La carpeta del worktree de una rama `orion/…` de `repo` (lo inverso de `worktree_branch`).
pub(crate) fn worktree_path(repo: &Path, branch: &str) -> PathBuf {
    let folder = branch.strip_prefix("orion/").unwrap_or(branch);
    repo.join(".orion").join("worktrees").join(folder)
}

/// Copia al worktree lo que liste `<root>/.worktreeinclude`: una ruta relativa por línea (archivo o carpeta).
/// Salta lo vacío, los `#`, lo que no existe, las rutas absolutas y las que tengan `..`. Los errores se ignoran.
fn copy_included(root: &Path, worktree: &Path) {
    let Ok(list) = std::fs::read_to_string(root.join(".worktreeinclude")) else {
        return;
    };
    for line in list.lines().map(str::trim) {
        let rel = Path::new(line);
        let safe = rel
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        if line.is_empty() || line.starts_with('#') || !safe {
            continue;
        }
        let _ = copy_recursive(&root.join(rel), &worktree.join(rel));
    }
}

/// Copia un archivo o una carpeta entera (solo std). Si el origen no existe, no hace nada.
fn copy_recursive(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if from.is_file() {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(from, to)?;
    }
    Ok(())
}

/// Los worktrees que Orion creó en `repo` (los de ramas `orion/…`): su carpeta y su rama.
pub(crate) fn orion_worktrees(repo: &Path) -> Vec<(PathBuf, String)> {
    let Ok(text) = git(repo, &["worktree", "list", "--porcelain"]) else {
        return Vec::new();
    };
    let (mut found, mut path, mut branch) = (Vec::new(), None, None);
    // Un bloque por worktree, separados por una línea vacía (la última lleva el que cierra).
    for line in text.lines().chain([""]) {
        if let Some(p) = line.strip_prefix("worktree ") {
            path = Some(PathBuf::from(p));
        } else if let Some(b) = line.strip_prefix("branch refs/heads/") {
            branch = Some(b.to_string());
        } else if line.is_empty()
            && let (Some(p), Some(b)) = (path.take(), branch.take())
            && b.starts_with("orion/")
        {
            found.push((p, b));
        }
    }
    found
}

/// Si `branch` está abierta en un worktree de Orion, lo quita para que git deje borrar la rama.
/// Sin `--force`: con cambios sin guardar falla y no toca nada. Los worktrees ajenos no se tocan.
pub(crate) fn free_branch(repo: &Path, branch: &str) -> Result<(), String> {
    let Some((path, _)) = orion_worktrees(repo).into_iter().find(|(_, b)| b == branch) else {
        return Ok(());
    };
    // Con `status.showUntrackedFiles=no`, git borraría los archivos sin seguimiento sin avisar.
    let target = path.to_string_lossy();
    let args = [
        "-c",
        "status.showUntrackedFiles=normal",
        "worktree",
        "remove",
        &target,
    ];
    git(repo, &args).map(|_| ())
}

/// Quita un worktree y su rama. Sin `--force`: si hay cambios sin guardar, falla y no toca nada.
/// Devuelve si también se borró la rama (solo si está `integrated`; si no, se conserva).
/// En Windows la carpeta puede seguir bloqueada un momento tras cerrar su shell: reintenta.
pub(crate) fn remove_worktree(repo: &Path, path: &Path, branch: &str) -> Result<bool, String> {
    // None si git no responde: sin saberlo, no se borra nada a mano.
    let registered = || {
        let list = git(repo, &["worktree", "list", "--porcelain"]).ok()?;
        let line = format!("branch refs/heads/{branch}");
        Some(list.lines().any(|l| l == line))
    };
    let was_registered = registered() == Some(true);
    // Con `status.showUntrackedFiles=no`, git borraría los archivos sin seguimiento sin avisar.
    let target = path.to_string_lossy();
    let remove = [
        "-c",
        "status.showUntrackedFiles=normal",
        "worktree",
        "remove",
        &target,
    ];
    let mut tries = 0;
    while let Err(e) = git(repo, &remove) {
        // Si git ya lo dio de baja, pasó sus comprobaciones y solo falló al borrar la carpeta.
        if was_registered && registered() == Some(false) {
            for _ in 0..5 {
                if std::fs::remove_dir_all(path).is_ok() || !path.exists() {
                    break;
                }
                std::thread::sleep(RETRY_PAUSE);
            }
            break;
        }
        tries += 1;
        if tries == 5 || is_dirty(path) {
            return Err(e);
        }
        std::thread::sleep(RETRY_PAUSE);
    }
    Ok(delete_if_integrated(repo, branch))
}

/// La pausa entre intentos de borrar una carpeta.
const RETRY_PAUSE: std::time::Duration = std::time::Duration::from_millis(200);

/// Si el worktree tiene cambios sin commitear (o archivos sin seguimiento).
pub(crate) fn is_dirty(worktree: &Path) -> bool {
    let args = ["status", "--porcelain", "--untracked-files=normal"];
    git(worktree, &args).is_ok_and(|s| !s.is_empty())
}

/// Si la rama local `branch` existe.
pub(crate) fn branch_exists(repo: &Path, branch: &str) -> bool {
    let name = format!("refs/heads/{branch}");
    git(repo, &["rev-parse", "--verify", "--quiet", &name]).is_ok()
}

/// Borra la rama solo si su trabajo ya está en la rama actual. Devuelve si la borró.
pub(crate) fn delete_if_integrated(repo: &Path, branch: &str) -> bool {
    integrated(repo, branch) && git(repo, &["branch", "-D", branch]).is_ok()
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

/// La rama en la que está `dir` (el repo principal o un worktree). Error si está en HEAD suelto.
pub(crate) fn current_branch(dir: &Path) -> Result<String, String> {
    let branch = git(dir, &["branch", "--show-current"])?;
    if branch.is_empty() {
        return Err("el repo no está en ninguna rama (HEAD suelto)".into());
    }
    Ok(branch)
}

/// Lo que hizo el agente en su rama.
#[derive(Debug, PartialEq)]
pub(crate) struct BranchSummary {
    /// Un commit por línea (`hash título`), solo los de la rama respecto de la del repo.
    pub(crate) commits: Vec<String>,
    /// `git diff --stat` de esos commits.
    pub(crate) stat: String,
    /// Si el worktree tiene cambios sin commitear.
    pub(crate) dirty: bool,
}

/// Resume la rama `branch` de un worktree: sus commits desde el merge-base con la rama del repo.
/// Es lento con ramas grandes: el orquestador lo llama desde un hilo.
pub(crate) fn branch_summary(
    repo: &Path,
    worktree: &Path,
    branch: &str,
) -> Result<BranchSummary, String> {
    let base = git(repo, &["merge-base", &current_branch(repo)?, branch])?;
    let range = format!("{base}..{branch}");
    let commits = git(repo, &["log", "--oneline", &range])?;
    Ok(BranchSummary {
        commits: commits.lines().map(String::from).collect(),
        stat: git(repo, &["diff", "--stat", &base, branch])?,
        dirty: !git(worktree, &["status", "--porcelain"])?.is_empty(),
    })
}

/// Fusiona `branch` en la rama del repo principal. Pide el checkout limpio; si hay conflicto,
/// deshace la fusión y devuelve el error: el repo queda como estaba.
/// ponytail: corre en el hilo de la ventana (git tarda poco).
pub(crate) fn merge_branch(repo: &Path, branch: &str) -> Result<(), String> {
    if !git(repo, &["status", "--porcelain"])?.is_empty() {
        return Err(
            "el repo principal tiene cambios sin guardar: guárdalos antes de fusionar".into(),
        );
    }
    git(repo, &["merge", "--no-edit", branch]).map_err(|e| {
        let _ = git(repo, &["merge", "--abort"]);
        format!("conflicto al fusionar, se deshizo la fusión ({e})")
    })?;
    Ok(())
}

/// Crea `feat/<name>` desde la rama actual de `repo` (con `-2`, `-3`… si ya existe), la deja
/// activa y le fusiona `branches` en ese orden. Con un conflicto se detiene (la fusión se deshace,
/// la rama queda con lo ya fusionado) y el error dice cuál rama chocó. Devuelve la rama creada.
/// ponytail: sin push ni PR ni comprobación del proyecto; eso lo corre quien integra.
pub(crate) fn integrate(repo: &Path, name: &str, branches: &[String]) -> Result<String, String> {
    if !git(repo, &["status", "--porcelain"])?.is_empty() {
        return Err(
            "el repo principal tiene cambios sin guardar: guárdalos antes de integrar".into(),
        );
    }
    let name = slug(name);
    let mut target = format!("feat/{name}");
    for n in 2.. {
        if !branch_exists(repo, &target) {
            break;
        }
        target = format!("feat/{name}-{n}");
    }
    git(repo, &["checkout", "-q", "-b", &target])?;
    for (i, branch) in branches.iter().enumerate() {
        merge_branch(repo, branch).map_err(|e| {
            format!(
                "{branch} no entró en {target} (ya entraron {i} de {}): {e}",
                branches.len()
            )
        })?;
    }
    Ok(target)
}

/// Si el trabajo de `branch` ya está en la rama actual de `repo`, aunque haya entrado por
/// squash merge: es ancestro, o fusionarla no cambiaría el árbol de HEAD. Con HEAD suelto no hay
/// rama actual: siempre false.
pub(crate) fn integrated(repo: &Path, branch: &str) -> bool {
    if current_branch(repo).is_err() {
        return false;
    }
    // La ruta completa: un tag con el mismo nombre no debe contar.
    let branch = format!("refs/heads/{branch}");
    if git(repo, &["merge-base", "--is-ancestor", &branch, "HEAD"]).is_ok() {
        return true;
    }
    let Ok(head) = git(repo, &["rev-parse", "HEAD^{tree}"]) else {
        return false;
    };
    // En los dos sentidos: un driver `merge=ours` daría el árbol de HEAD aunque falte el trabajo.
    [("HEAD", branch.as_str()), (branch.as_str(), "HEAD")]
        .iter()
        .all(|(ours, theirs)| {
            git(repo, &["merge-tree", "--write-tree", ours, theirs])
                .is_ok_and(|out| out.lines().next() == Some(head.as_str()))
        })
}

/// Una rama local que ya está en la actual y se puede borrar.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Merged {
    pub(crate) branch: String,
    /// Su worktree de Orion, que se borra con ella.
    pub(crate) worktree: Option<PathBuf>,
}

/// Las ramas locales ya `integrated` que se pueden borrar sin perder nada. Quedan fuera la actual,
/// la principal (vista desde otra rama, `main` también figura como integrada) y las que están en un
/// worktree con cambios, en el checkout principal o en un worktree que no es de Orion.
/// ponytail: unos procesos de git por rama, de a 8 ramas a la vez; con cientos convendría
/// calcularlo aparte de la carga del grafo.
pub(crate) fn merged_branches(repo: &Path) -> Vec<Merged> {
    let Ok(current) = current_branch(repo) else {
        return Vec::new();
    };
    let head = "refs/remotes/origin/HEAD";
    let default = git(repo, &["symbolic-ref", "--quiet", head]).unwrap_or_default();
    let default = default.strip_prefix("refs/remotes/origin/");
    let keep = [
        Some(current.as_str()),
        default,
        Some("main"),
        Some("master"),
    ];
    let format = "--format=%(refname)%1f%(worktreepath)";
    let Ok(text) = git(repo, &["for-each-ref", format, "refs/heads"]) else {
        return Vec::new();
    };
    let candidates: Vec<Merged> = (text.lines())
        .filter_map(|line| {
            // Sin worktree el separador queda al final de la línea, y `git` puede recortarlo.
            let (full, path) = line.split_once('\x1f').unwrap_or((line, ""));
            let branch = full.strip_prefix("refs/heads/")?;
            if keep.contains(&Some(branch)) {
                return None;
            }
            let worktree = (!path.is_empty()).then(|| PathBuf::from(path));
            if let Some(path) = &worktree
                // En el checkout principal `.git` es una carpeta; en un worktree, un archivo.
                && (!branch.starts_with("orion/") || path.join(".git").is_dir() || is_dirty(path))
            {
                return None;
            }
            Some(Merged {
                branch: branch.to_string(),
                worktree,
            })
        })
        .collect();
    let mut merged = Vec::new();
    for chunk in candidates.chunks(8) {
        std::thread::scope(|s| {
            let checks: Vec<_> = (chunk.iter())
                .map(|m| s.spawn(|| integrated(repo, &m.branch)))
                .collect();
            for (m, check) in chunk.iter().zip(checks) {
                if check.join().unwrap_or(false) {
                    merged.push(m.clone());
                }
            }
        });
    }
    merged
}

/// Borra las ramas confirmadas (y sus worktrees). Vuelve a mirar el repo antes: la que dejó de
/// cumplir las condiciones desde que se listó no se toca, y se avisa.
pub(crate) fn delete_merged(repo: &Path, confirmed: &[Merged]) -> Result<String, String> {
    let now = merged_branches(repo);
    let mut problems = String::new();
    for m in confirmed {
        let branch = &m.branch;
        let result = match &m.worktree {
            _ if !now.contains(m) => Err("cambió desde que se listó".into()),
            Some(path) => remove_worktree(repo, path, branch),
            None => Ok(delete_if_integrated(repo, branch)),
        };
        match result {
            Ok(true) => {}
            Ok(false) => problems += &format!("\n{branch}: git no la borró"),
            Err(e) => problems += &format!("\n{branch}: {e}"),
        }
    }
    if problems.is_empty() {
        Ok(String::new())
    } else {
        Err(format!("Quedaron sin borrar:{problems}"))
    }
}

/// Borra el worktree (con sus cambios sin guardar) y su rama, fusionada o no.
/// ponytail: corre en el hilo de la ventana (git tarda poco).
pub(crate) fn discard_worktree(repo: &Path, path: &Path, branch: &str) -> Result<(), String> {
    git(
        repo,
        &["worktree", "remove", "--force", &path.to_string_lossy()],
    )?;
    git(repo, &["branch", "-D", branch]).map(|_| ())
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
    fn worktrees_get_their_own_folder_and_branch() {
        let base = std::env::temp_dir().join(format!("orion-wt-{}", std::process::id()));
        let repo = base.join("proyecto");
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

        let first = create_worktree(&repo, "Mi Agente", None).unwrap();
        let second = create_worktree(&repo.join("."), "Mi Agente", None).unwrap();
        // Dentro de `<repo>/.orion/worktrees`. Se compara por componentes y ya resuelto: git puede devolver
        // la ruta con otra forma (en macOS /private/var en vez de /var; en Windows nombres cortos 8.3).
        assert!(first.ends_with(".orion/worktrees/mi-agente-1"), "{first:?}");
        let (first_real, repo_real) = (first.canonicalize().unwrap(), repo.canonicalize().unwrap());
        assert!(first_real.starts_with(repo_real), "{first_real:?}");
        assert_eq!(second.file_name().unwrap(), "mi-agente-2");
        // `.orion` no ensucia el repo principal ni toca su .gitignore.
        assert_eq!(git(&repo, &["status", "--porcelain"]).unwrap(), "");
        assert!(!repo.join(".gitignore").exists());
        assert_eq!(
            git(&second, &["branch", "--show-current"]).unwrap(),
            "orion/mi-agente-2"
        );
        // La rama se deduce de la carpeta: la banda del agente no vuelve a llamar a git.
        assert_eq!(
            worktree_branch(&second).as_deref(),
            Some("orion/mi-agente-2")
        );
        // Fuera de un repo, un error claro en vez de un worktree a medias.
        assert!(create_worktree(&std::env::temp_dir(), "x", None).is_err());

        // Limpieza: los dos worktrees se listan; el que tiene cambios sin guardar se conserva.
        assert_eq!(orion_worktrees(&repo).len(), 2);
        std::fs::write(second.join("nuevo.txt"), "sin guardar").unwrap();
        assert!(remove_worktree(&repo, &second, "orion/mi-agente-2").is_err());
        assert!(second.exists());
        assert_eq!(
            remove_worktree(&repo, &first, "orion/mi-agente-1"),
            Ok(true)
        );
        assert!(!first.exists());
        assert_eq!(orion_worktrees(&repo).len(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn worktreeinclude_copies_files_and_folders_but_never_from_outside() {
        let base = std::env::temp_dir().join(format!("orion-inc-{}", std::process::id()));
        let (root, wt) = (base.join("repo"), base.join("wt"));
        std::fs::create_dir_all(root.join("config/sub")).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(root.join(".env"), "A=1").unwrap();
        std::fs::write(root.join("config/sub/x.txt"), "x").unwrap();
        std::fs::write(base.join("afuera.txt"), "secreto").unwrap();
        let absoluta = base.join("afuera.txt");
        let lista = format!(
            "# comentario

.env
config
no-existe
../afuera.txt
{}
",
            absoluta.display()
        );
        std::fs::write(root.join(".worktreeinclude"), lista).unwrap();

        copy_included(&root, &wt);
        assert_eq!(std::fs::read_to_string(wt.join(".env")).unwrap(), "A=1");
        assert!(wt.join("config/sub/x.txt").is_file());
        assert!(!wt.join("no-existe").exists());
        // Nada se escribió fuera del worktree ni con la ruta absoluta.
        assert_eq!(std::fs::read_dir(&wt).unwrap().count(), 2);
        assert!(!wt.join("afuera.txt").exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    /// Un repo temporal con un commit, y un worktree de agente en `orion/a-1`.
    fn repo_with_agent(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("orion-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("proyecto");
        std::fs::create_dir_all(&repo).unwrap();
        for args in [
            &["init", "-q"][..],
            &["config", "user.name", "t"],
            &["config", "user.email", "t@t"],
        ] {
            git(&repo, args).unwrap();
        }
        std::fs::write(repo.join("a.txt"), "uno\n").unwrap();
        git(&repo, &["add", "."]).unwrap();
        git(&repo, &["commit", "-q", "-m", "base"]).unwrap();
        let wt = create_worktree(&repo, "a", None).unwrap();
        (base, repo, wt)
    }

    fn commit_file(dir: &Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).unwrap();
        git(dir, &["add", "."]).unwrap();
        git(dir, &["commit", "-q", "-m", &format!("cambia {file}")]).unwrap();
    }

    #[test]
    fn summary_lists_own_commits_and_dirty_state() {
        let (base, repo, wt) = repo_with_agent("sum");
        let branch = current_branch(&wt).unwrap();
        assert_eq!(branch, "orion/a-1");
        let empty = branch_summary(&repo, &wt, &branch).unwrap();
        assert!(empty.commits.is_empty() && empty.stat.is_empty() && !empty.dirty);
        commit_file(&wt, "b.txt", "hola\n");
        std::fs::write(wt.join("c.txt"), "sin commitear").unwrap();
        let s = branch_summary(&repo, &wt, &branch).unwrap();
        assert_eq!(s.commits.len(), 1);
        assert!(s.commits[0].ends_with("cambia b.txt"));
        assert!(s.stat.contains("b.txt"));
        assert!(s.dirty);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn merge_brings_the_agent_work() {
        let (base, repo, wt) = repo_with_agent("merge");
        commit_file(&wt, "b.txt", "hola\n");
        merge_branch(&repo, "orion/a-1").unwrap();
        assert!(repo.join("b.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn merge_refuses_a_dirty_main_checkout() {
        let (base, repo, wt) = repo_with_agent("dirty");
        commit_file(&wt, "b.txt", "hola\n");
        std::fs::write(repo.join("a.txt"), "editado\n").unwrap();
        let err = merge_branch(&repo, "orion/a-1").unwrap_err();
        assert!(err.contains("sin guardar"), "{err}");
        assert!(!repo.join("b.txt").exists());
        assert_eq!(git(&repo, &["status", "--porcelain"]).unwrap(), "M a.txt");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn merge_conflict_is_aborted() {
        let (base, repo, wt) = repo_with_agent("conflict");
        commit_file(&wt, "a.txt", "del agente\n");
        commit_file(&repo, "a.txt", "del repo\n");
        let err = merge_branch(&repo, "orion/a-1").unwrap_err();
        assert!(err.contains("conflicto"), "{err}");
        assert_eq!(git(&repo, &["status", "--porcelain"]).unwrap(), "");
        let kept = std::fs::read_to_string(repo.join("a.txt")).unwrap();
        assert_eq!(kept.trim(), "del repo");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn integrate_merges_in_order_and_stops_on_conflict() {
        let (base, repo, wt) = repo_with_agent("integrate");
        let wt2 = create_worktree(&repo, "b", None).unwrap();
        commit_file(
            &wt, "b.txt", "hola
",
        );
        commit_file(
            &wt2,
            "a.txt",
            "del otro
",
        );
        let both = ["orion/a-1".to_string(), "orion/b-1".to_string()];
        assert_eq!(integrate(&repo, "Mi plan", &both).unwrap(), "feat/mi-plan");
        assert_eq!(current_branch(&repo).unwrap(), "feat/mi-plan");
        assert!(integrated(&repo, "orion/a-1") && integrated(&repo, "orion/b-1"));
        // Con la rama ya tomada, una nueva; y un conflicto avisa cuál chocó y cuántas entraron.
        git(&repo, &["checkout", "-q", "-"]).unwrap();
        commit_file(
            &wt,
            "a.txt",
            "del agente
",
        );
        let err = integrate(&repo, "Mi plan", &both).unwrap_err();
        assert!(
            err.contains("orion/b-1") && err.contains("ya entraron 1 de 2"),
            "{err}"
        );
        assert_eq!(current_branch(&repo).unwrap(), "feat/mi-plan-2");
        assert_eq!(git(&repo, &["status", "--porcelain"]).unwrap(), "");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn integrated_detects_a_normally_merged_branch() {
        let (base, repo, wt) = repo_with_agent("integrated-merge");
        commit_file(&wt, "b.txt", "hola\n");
        assert!(!integrated(&repo, "orion/a-1"));
        merge_branch(&repo, "orion/a-1").unwrap();
        assert!(integrated(&repo, "orion/a-1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn integrated_detects_a_squash_merged_branch() {
        let (base, repo, wt) = repo_with_agent("integrated-squash");
        commit_file(&wt, "b.txt", "hola\n");
        commit_file(&wt, "c.txt", "dos\n");
        git(&repo, &["merge", "--squash", "orion/a-1"]).unwrap();
        git(&repo, &["commit", "-q", "-m", "squash"]).unwrap();
        assert!(integrated(&repo, "orion/a-1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn integrated_is_false_for_an_unmerged_commit() {
        let (base, repo, wt) = repo_with_agent("integrated-no");
        commit_file(&wt, "b.txt", "hola\n");
        assert!(!integrated(&repo, "orion/a-1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn integrated_is_false_on_conflict_detached_head_or_ours_driver() {
        let (base, repo, wt) = repo_with_agent("integrated-trampas");
        commit_file(&repo, "b.txt", "base\n");
        let main = current_branch(&repo).unwrap();
        git(&wt, &["merge", "-q", &main]).unwrap();
        commit_file(&wt, "b.txt", "agente\n");
        commit_file(&repo, "b.txt", "principal\n");
        assert!(!integrated(&repo, "orion/a-1"));
        git(&repo, &["config", "merge.ours.driver", "true"]).unwrap();
        std::fs::write(repo.join(".git/info/attributes"), "b.txt merge=ours\n").unwrap();
        assert!(!integrated(&repo, "orion/a-1"));
        // Con HEAD suelto, ni siquiera sobre la propia punta de la rama.
        git(&repo, &["checkout", "-q", "--detach", "orion/a-1"]).unwrap();
        assert!(!integrated(&repo, "orion/a-1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn free_branch_removes_a_clean_worktree_but_not_a_dirty_one() {
        let (base, repo, wt) = repo_with_agent("free-branch");
        std::fs::write(wt.join("nuevo.txt"), "sin guardar\n").unwrap();
        assert!(free_branch(&repo, "orion/a-1").is_err());
        assert!(wt.join("nuevo.txt").exists());
        std::fs::remove_file(wt.join("nuevo.txt")).unwrap();
        free_branch(&repo, "orion/a-1").unwrap();
        assert!(!wt.exists());
        git(&repo, &["branch", "-d", "orion/a-1"]).unwrap();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_keeps_untracked_files_even_if_status_hides_them() {
        let (base, repo, wt) = repo_with_agent("remove-ocultos");
        git(&repo, &["config", "status.showUntrackedFiles", "no"]).unwrap();
        std::fs::write(wt.join("nuevo.txt"), "sin commitear").unwrap();
        assert!(is_dirty(&wt));
        assert!(remove_worktree(&repo, &wt, "orion/a-1").is_err());
        assert!(wt.join("nuevo.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_deletes_only_integrated_branches() {
        let (base, repo, wt) = repo_with_agent("remove-squash");
        commit_file(&wt, "b.txt", "hola\n");
        git(&repo, &["merge", "--squash", "orion/a-1"]).unwrap();
        git(&repo, &["commit", "-q", "-m", "squash"]).unwrap();
        assert_eq!(remove_worktree(&repo, &wt, "orion/a-1"), Ok(true));
        assert!(!branch_exists(&repo, "orion/a-1"));

        let other = create_worktree(&repo, "b", None).unwrap();
        commit_file(&other, "c.txt", "sin fusionar\n");
        assert_eq!(remove_worktree(&repo, &other, "orion/b-1"), Ok(false));
        assert!(!other.exists());
        assert!(branch_exists(&repo, "orion/b-1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn merged_branches_skips_current_main_and_dirty_worktrees() {
        let (base, repo, wt) = repo_with_agent("fusionadas");
        let main = current_branch(&repo).unwrap();
        commit_file(&wt, "b.txt", "hola\n");
        git(&repo, &["merge", "--squash", "orion/a-1"]).unwrap();
        git(&repo, &["commit", "-q", "-m", "squash"]).unwrap();
        let dirty = create_worktree(&repo, "b", None).unwrap();
        std::fs::write(dirty.join("nuevo.txt"), "sin commitear").unwrap();
        git(&repo, &["branch", "vieja"]).unwrap();
        git(&repo, &["checkout", "-q", "-b", "pendiente"]).unwrap();
        commit_file(&repo, "c.txt", "sin fusionar\n");
        git(&repo, &["checkout", "-q", "-b", "actual", &main]).unwrap();

        let found = merged_branches(&repo);
        let names: Vec<&str> = found.iter().map(|m| m.branch.as_str()).collect();
        assert_eq!(names, ["orion/a-1", "vieja"]);
        assert!(found[0].worktree.is_some() && found[1].worktree.is_none());

        // Se ensució después de listarla: se conservan el worktree y la rama.
        std::fs::write(wt.join("tarde.txt"), "x").unwrap();
        let err = delete_merged(&repo, &found).unwrap_err();
        assert!(err.contains("orion/a-1"), "{err}");
        assert!(wt.exists() && branch_exists(&repo, "orion/a-1"));
        assert!(!branch_exists(&repo, "vieja"));

        std::fs::remove_file(wt.join("tarde.txt")).unwrap();
        delete_merged(&repo, &merged_branches(&repo)).unwrap();
        assert!(!wt.exists() && !branch_exists(&repo, "orion/a-1"));
        for kept in [main.as_str(), "actual", "pendiente", "orion/b-1"] {
            assert!(branch_exists(&repo, kept), "{kept}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn discard_removes_worktree_and_branch() {
        let (base, repo, wt) = repo_with_agent("discard");
        commit_file(&wt, "b.txt", "hola\n");
        std::fs::write(wt.join("c.txt"), "sin commitear").unwrap();
        discard_worktree(&repo, &wt, "orion/a-1").unwrap();
        assert!(!wt.exists());
        assert!(git(&repo, &["rev-parse", "--verify", "orion/a-1"]).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
