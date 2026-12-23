//! Interfaz de línea de comandos de Orion (`orion graph ...`).
//!
//! Cuando Orion se invoca sin argumentos abre la ventana GUI normal; con argumentos entra aquí,
//! adjunta la consola del proceso padre en Windows si hace falta y ejecuta consultas o acciones
//! sobre el caché del grafo de archivos (`crate::file_graph`).

use crate::file_graph::{
    CachedProject, FileGraph, LoadSource, LoadedGraph, QueryDirection, clear_all, clear_all_in,
    clear_project, clear_project_in, list_cached, list_cached_in, load_cached, load_cached_in,
    load_fresh, load_fresh_in, load_stored_only, load_stored_only_in, prune_missing,
    prune_missing_in, query_file, query_path, query_summary,
};
use serde::Serialize;
use std::path::{Path, PathBuf};

const DEFAULT_QUERY_DEPTH: usize = 1;
const DEFAULT_SUMMARY_TOP: usize = 10;

/// Ejecuta el CLI leyendo los argumentos del proceso actual y devuelve el código de salida.
pub(crate) fn run_from_env() -> i32 {
    attach_parent_console();
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    match run_args(&args, None) {
        Ok(output) => {
            if !output.is_empty() {
                println!("{output}");
            }
            0
        }
        Err(err) => {
            eprintln!("error: {err}");
            1
        }
    }
}

/// En release, Orion se compila con `windows_subsystem = "windows"`, por lo que no hereda consola.
/// Si stdout no está redirigido (handle nulo), nos adjuntamos a la consola del proceso padre.
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> *mut std::ffi::c_void;
        fn AttachConsole(dw_process_id: u32) -> i32;
    }

    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;

    // SAFETY: llamadas estándar de Win32 sin memoria compartida con Rust.
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

// ---------------------------------------------------------------------------
// Tipos de comando y parseo puro
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HelpTopic {
    Root,
    Graph,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ClearTarget {
    Project(Option<PathBuf>),
    All,
    Prune,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum GraphCommand {
    Query {
        target: String,
        root: Option<PathBuf>,
        depth: usize,
        direction: QueryDirection,
        json: bool,
        no_refresh: bool,
    },
    Summary {
        root: Option<PathBuf>,
        top: usize,
        json: bool,
        no_refresh: bool,
    },
    Path {
        from: String,
        to: String,
        root: Option<PathBuf>,
        json: bool,
        no_refresh: bool,
    },
    Refresh {
        root: Option<PathBuf>,
        force: bool,
        json: bool,
    },
    List {
        json: bool,
    },
    Clear {
        target: ClearTarget,
        json: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
    Help(HelpTopic),
    Graph(GraphCommand),
}

fn parse_args(args: &[String]) -> Result<Command, String> {
    let Some((first, rest)) = args.split_first() else {
        return Ok(Command::Help(HelpTopic::Root));
    };

    match first.as_str() {
        "-h" | "--help" => Ok(Command::Help(HelpTopic::Root)),
        "help" => match rest.first().map(String::as_str) {
            None => Ok(Command::Help(HelpTopic::Root)),
            Some("graph") if rest.len() == 1 => Ok(Command::Help(HelpTopic::Graph)),
            Some(other) => Err(format!("tema de ayuda desconocido: {other}")),
        },
        "graph" => parse_graph_args(rest),
        other => Err(format!("comando desconocido: {other} (usa `orion --help`)")),
    }
}

fn parse_graph_args(args: &[String]) -> Result<Command, String> {
    let Some((sub, rest)) = args.split_first() else {
        return Err(
            "falta un subcomando para `orion graph` (usa `orion graph --help`)".to_string(),
        );
    };

    match sub.as_str() {
        "-h" | "--help" | "help" => Ok(Command::Help(HelpTopic::Graph)),
        "query" => parse_query(rest),
        "summary" => parse_summary(rest),
        "path" => parse_path(rest),
        "refresh" => parse_refresh(rest),
        "list" => parse_list(rest),
        "clear" => parse_clear(rest),
        other => Err(format!(
            "subcomando desconocido para `orion graph`: {other} (usa `orion graph --help`)"
        )),
    }
}

fn parse_query(args: &[String]) -> Result<Command, String> {
    let mut target: Option<String> = None;
    let mut root: Option<PathBuf> = None;
    let mut depth = DEFAULT_QUERY_DEPTH;
    let mut direction = QueryDirection::Both;
    let mut json = false;
    let mut no_refresh = false;
    let mut only_positional = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if !only_positional {
            match arg.as_str() {
                "-h" | "--help" => return Ok(Command::Help(HelpTopic::Graph)),
                "--" => {
                    only_positional = true;
                    i += 1;
                    continue;
                }
                "--json" => {
                    json = true;
                    i += 1;
                    continue;
                }
                "--no-refresh" => {
                    no_refresh = true;
                    i += 1;
                    continue;
                }
                "--root" => {
                    let val = take_value(args, &mut i, "--root")?;
                    root = Some(PathBuf::from(val));
                    continue;
                }
                "--depth" => {
                    let val = take_value(args, &mut i, "--depth")?;
                    depth = parse_usize("--depth", val)?;
                    continue;
                }
                "--direction" => {
                    let val = take_value(args, &mut i, "--direction")?;
                    direction = parse_direction(val)?;
                    continue;
                }
                _ => {
                    if let Some(val) = arg.strip_prefix("--root=") {
                        root = Some(PathBuf::from(non_empty_value("--root", val)?));
                        i += 1;
                        continue;
                    }
                    if let Some(val) = arg.strip_prefix("--depth=") {
                        depth = parse_usize("--depth", val)?;
                        i += 1;
                        continue;
                    }
                    if let Some(val) = arg.strip_prefix("--direction=") {
                        direction = parse_direction(val)?;
                        i += 1;
                        continue;
                    }
                    if arg.starts_with('-') {
                        return Err(format!("opción desconocida para `graph query`: {arg}"));
                    }
                }
            }
        }

        if target.is_none() {
            target = Some(arg.clone());
        } else {
            return Err(format!("argumento inesperado para `graph query`: {arg}"));
        }
        i += 1;
    }

    let target = target.ok_or_else(|| {
        "falta <archivo> para `orion graph query` (usa `orion graph --help`)".to_string()
    })?;

    Ok(Command::Graph(GraphCommand::Query {
        target,
        root,
        depth,
        direction,
        json,
        no_refresh,
    }))
}

fn parse_summary(args: &[String]) -> Result<Command, String> {
    let mut root: Option<PathBuf> = None;
    let mut top = DEFAULT_SUMMARY_TOP;
    let mut json = false;
    let mut no_refresh = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help(HelpTopic::Graph)),
            "--json" => {
                json = true;
                i += 1;
            }
            "--no-refresh" => {
                no_refresh = true;
                i += 1;
            }
            "--root" => {
                let val = take_value(args, &mut i, "--root")?;
                root = Some(PathBuf::from(val));
            }
            "--top" => {
                let val = take_value(args, &mut i, "--top")?;
                top = parse_usize("--top", val)?;
            }
            _ => {
                if let Some(val) = arg.strip_prefix("--root=") {
                    root = Some(PathBuf::from(non_empty_value("--root", val)?));
                    i += 1;
                } else if let Some(val) = arg.strip_prefix("--top=") {
                    top = parse_usize("--top", val)?;
                    i += 1;
                } else {
                    return Err(format!("argumento desconocido para `graph summary`: {arg}"));
                }
            }
        }
    }

    Ok(Command::Graph(GraphCommand::Summary {
        root,
        top,
        json,
        no_refresh,
    }))
}

fn parse_path(args: &[String]) -> Result<Command, String> {
    let mut positionals: Vec<String> = Vec::new();
    let mut root: Option<PathBuf> = None;
    let mut json = false;
    let mut no_refresh = false;
    let mut only_positional = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if !only_positional {
            match arg.as_str() {
                "-h" | "--help" => return Ok(Command::Help(HelpTopic::Graph)),
                "--" => {
                    only_positional = true;
                    i += 1;
                    continue;
                }
                "--json" => {
                    json = true;
                    i += 1;
                    continue;
                }
                "--no-refresh" => {
                    no_refresh = true;
                    i += 1;
                    continue;
                }
                "--root" => {
                    let val = take_value(args, &mut i, "--root")?;
                    root = Some(PathBuf::from(val));
                    continue;
                }
                _ => {
                    if let Some(val) = arg.strip_prefix("--root=") {
                        root = Some(PathBuf::from(non_empty_value("--root", val)?));
                        i += 1;
                        continue;
                    }
                    if arg.starts_with('-') {
                        return Err(format!("opción desconocida para `graph path`: {arg}"));
                    }
                }
            }
        }

        if positionals.len() >= 2 {
            return Err(format!("argumento inesperado para `graph path`: {arg}"));
        }
        positionals.push(arg.clone());
        i += 1;
    }

    if positionals.len() < 2 {
        return Err(
            "faltan <origen> y <destino> para `orion graph path` (usa `orion graph --help`)"
                .to_string(),
        );
    }

    let to = positionals.pop().unwrap();
    let from = positionals.pop().unwrap();
    Ok(Command::Graph(GraphCommand::Path {
        from,
        to,
        root,
        json,
        no_refresh,
    }))
}

fn parse_refresh(args: &[String]) -> Result<Command, String> {
    let mut root: Option<PathBuf> = None;
    let mut force = false;
    let mut json = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help(HelpTopic::Graph)),
            "--force" => {
                force = true;
                i += 1;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--root" => {
                let val = take_value(args, &mut i, "--root")?;
                root = Some(PathBuf::from(val));
            }
            _ => {
                if let Some(val) = arg.strip_prefix("--root=") {
                    root = Some(PathBuf::from(non_empty_value("--root", val)?));
                    i += 1;
                } else {
                    return Err(format!("argumento desconocido para `graph refresh`: {arg}"));
                }
            }
        }
    }

    Ok(Command::Graph(GraphCommand::Refresh { root, force, json }))
}

fn parse_list(args: &[String]) -> Result<Command, String> {
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help(HelpTopic::Graph)),
            "--json" => json = true,
            other => return Err(format!("argumento desconocido para `graph list`: {other}")),
        }
    }
    Ok(Command::Graph(GraphCommand::List { json }))
}

fn parse_clear(args: &[String]) -> Result<Command, String> {
    let mut root: Option<PathBuf> = None;
    let mut all = false;
    let mut prune = false;
    let mut json = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help(HelpTopic::Graph)),
            "--all" => {
                all = true;
                i += 1;
            }
            "--prune" => {
                prune = true;
                i += 1;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--root" => {
                let val = take_value(args, &mut i, "--root")?;
                root = Some(PathBuf::from(val));
            }
            _ => {
                if let Some(val) = arg.strip_prefix("--root=") {
                    root = Some(PathBuf::from(non_empty_value("--root", val)?));
                    i += 1;
                } else {
                    return Err(format!("argumento desconocido para `graph clear`: {arg}"));
                }
            }
        }
    }

    if all && prune {
        return Err("no se pueden combinar `--all` y `--prune`".to_string());
    }
    if all && root.is_some() {
        return Err("no se pueden combinar `--all` y `--root`".to_string());
    }
    if prune && root.is_some() {
        return Err("no se pueden combinar `--prune` y `--root`".to_string());
    }

    let target = if all {
        ClearTarget::All
    } else if prune {
        ClearTarget::Prune
    } else {
        ClearTarget::Project(root)
    };

    Ok(Command::Graph(GraphCommand::Clear { target, json }))
}

fn take_value<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, String> {
    let Some(val) = args.get(*i + 1) else {
        return Err(format!("falta el valor para `{flag}`"));
    };
    *i += 2;
    non_empty_value(flag, val)
}

fn non_empty_value<'a>(flag: &str, val: &'a str) -> Result<&'a str, String> {
    if val.is_empty() {
        return Err(format!("el valor de `{flag}` no puede estar vacío"));
    }
    Ok(val)
}

fn parse_usize(flag: &str, raw: &str) -> Result<usize, String> {
    raw.parse::<usize>()
        .map_err(|_| format!("valor inválido para `{flag}`: '{raw}' (se esperaba un entero >= 0)"))
}

fn parse_direction(raw: &str) -> Result<QueryDirection, String> {
    match raw.to_ascii_lowercase().as_str() {
        "in" => Ok(QueryDirection::In),
        "out" => Ok(QueryDirection::Out),
        "both" => Ok(QueryDirection::Both),
        _ => Err(format!(
            "dirección inválida para `--direction`: '{raw}' (usa in, out o both)"
        )),
    }
}

// ---------------------------------------------------------------------------
// Ejecución y formateo
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct RefreshOutput {
    root: String,
    nodes: usize,
    edges: usize,
    truncated: usize,
    source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reparsed: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reused: Option<usize>,
}

#[derive(Serialize)]
struct ClearOutput {
    mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    root: Option<String>,
    removed: usize,
}

fn run_args(args: &[String], cache_dir: Option<&Path>) -> Result<String, String> {
    let cmd = parse_args(args)?;
    execute(cmd, cache_dir)
}

fn execute(cmd: Command, cache_dir: Option<&Path>) -> Result<String, String> {
    match cmd {
        Command::Help(topic) => Ok(help_text(topic).to_string()),
        Command::Graph(graph_cmd) => execute_graph(graph_cmd, cache_dir),
    }
}

fn execute_graph(cmd: GraphCommand, cache_dir: Option<&Path>) -> Result<String, String> {
    match cmd {
        GraphCommand::Query {
            target,
            root,
            depth,
            direction,
            json,
            no_refresh,
        } => {
            let root = resolve_root(root.as_deref())?;
            let graph = load_for_query(&root, no_refresh, cache_dir)?;
            let result = query_file(&graph, &target, depth, direction)?;
            if json {
                to_pretty_json(&result)
            } else {
                Ok(result.format_text())
            }
        }
        GraphCommand::Summary {
            root,
            top,
            json,
            no_refresh,
        } => {
            let root = resolve_root(root.as_deref())?;
            let graph = load_for_query(&root, no_refresh, cache_dir)?;
            let summary = query_summary(&graph, top);
            if json {
                to_pretty_json(&summary)
            } else {
                Ok(summary.format_text())
            }
        }
        GraphCommand::Path {
            from,
            to,
            root,
            json,
            no_refresh,
        } => {
            let root = resolve_root(root.as_deref())?;
            let graph = load_for_query(&root, no_refresh, cache_dir)?;
            let result = query_path(&graph, &from, &to)?;
            if json {
                to_pretty_json(&result)
            } else {
                Ok(result.format_text())
            }
        }
        GraphCommand::Refresh { root, force, json } => {
            let root = resolve_root(root.as_deref())?;
            let loaded = load_for_refresh(&root, force, cache_dir)?;
            format_refresh(&loaded, json)
        }
        GraphCommand::List { json } => {
            let projects = match cache_dir {
                Some(dir) => list_cached_in(dir)?,
                None => list_cached()?,
            };
            if json {
                to_pretty_json(&projects)
            } else {
                Ok(format_project_list(&projects))
            }
        }
        GraphCommand::Clear { target, json } => execute_clear(target, json, cache_dir),
    }
}

fn execute_clear(
    target: ClearTarget,
    json: bool,
    cache_dir: Option<&Path>,
) -> Result<String, String> {
    let output = match target {
        ClearTarget::Project(explicit_root) => {
            let root = resolve_root(explicit_root.as_deref())?;
            let removed = match cache_dir {
                Some(dir) => clear_project_in(dir, &root)?,
                None => clear_project(&root)?,
            };
            ClearOutput {
                mode: "project",
                root: Some(root.display().to_string()),
                removed: usize::from(removed),
            }
        }
        ClearTarget::All => {
            let removed = match cache_dir {
                Some(dir) => clear_all_in(dir)?,
                None => clear_all()?,
            };
            ClearOutput {
                mode: "all",
                root: None,
                removed,
            }
        }
        ClearTarget::Prune => {
            let removed = match cache_dir {
                Some(dir) => prune_missing_in(dir)?,
                None => prune_missing()?,
            };
            ClearOutput {
                mode: "prune",
                root: None,
                removed,
            }
        }
    };

    if json {
        to_pretty_json(&output)
    } else {
        Ok(format_clear(&output))
    }
}

fn resolve_root(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(dir) = explicit {
        return Ok(dir.to_path_buf());
    }
    let cwd = std::env::current_dir()
        .map_err(|e| format!("no pude obtener el directorio actual: {e}"))?;
    Ok(crate::worktree::repo_root(&cwd).unwrap_or(cwd))
}

fn load_for_query(
    root: &Path,
    no_refresh: bool,
    cache_dir: Option<&Path>,
) -> Result<FileGraph, String> {
    if no_refresh {
        let stored = match cache_dir {
            Some(dir) => load_stored_only_in(dir, root)?,
            None => load_stored_only(root)?,
        };
        stored.ok_or_else(|| {
            format!(
                "no hay caché guardado para {} (ejecuta `orion graph refresh` primero)",
                root.display()
            )
        })
    } else {
        let loaded = match cache_dir {
            Some(dir) => load_cached_in(dir, root)?,
            None => load_cached(root)?,
        };
        Ok(loaded.graph)
    }
}

fn load_for_refresh(
    root: &Path,
    force: bool,
    cache_dir: Option<&Path>,
) -> Result<LoadedGraph, String> {
    match (force, cache_dir) {
        (true, Some(dir)) => load_fresh_in(dir, root),
        (true, None) => load_fresh(root),
        (false, Some(dir)) => load_cached_in(dir, root),
        (false, None) => load_cached(root),
    }
}

fn format_refresh(loaded: &LoadedGraph, json: bool) -> Result<String, String> {
    let (source, reparsed, reused) = match loaded.source {
        LoadSource::CacheHit => ("cache_hit", None, None),
        LoadSource::Incremental { reparsed, reused } => {
            ("incremental", Some(reparsed), Some(reused))
        }
        LoadSource::FullBuild => ("full_build", None, None),
    };
    let out = RefreshOutput {
        root: loaded.graph.root.display().to_string(),
        nodes: loaded.graph.nodes.len(),
        edges: loaded.graph.edges.len(),
        truncated: loaded.graph.truncated,
        source,
        reparsed,
        reused,
    };

    if json {
        return to_pretty_json(&out);
    }

    let source_desc = match loaded.source {
        LoadSource::CacheHit => "cache hit".to_string(),
        LoadSource::Incremental { reparsed, reused } => {
            format!("incremental: {reparsed} reparsed, {reused} reused")
        }
        LoadSource::FullBuild => "full build".to_string(),
    };
    if out.truncated > 0 {
        Ok(format!(
            "{}: {} files, {} links, {} truncated ({source_desc})",
            out.root, out.nodes, out.edges, out.truncated
        ))
    } else {
        Ok(format!(
            "{}: {} files, {} links ({source_desc})",
            out.root, out.nodes, out.edges
        ))
    }
}

fn format_project_list(projects: &[CachedProject]) -> String {
    if projects.is_empty() {
        return "no cached graphs".to_string();
    }

    let mut lines = Vec::with_capacity(projects.len());
    for p in projects {
        if p.truncated > 0 {
            lines.push(format!(
                "{}  ({} files, {} links, +{} truncated)  {}",
                p.name, p.nodes, p.edges, p.truncated, p.root
            ));
        } else {
            lines.push(format!(
                "{}  ({} files, {} links)  {}",
                p.name, p.nodes, p.edges, p.root
            ));
        }
    }
    lines.join("\n")
}

fn format_clear(output: &ClearOutput) -> String {
    match output.mode {
        "project" => {
            let root = output.root.as_deref().unwrap_or("");
            if output.removed > 0 {
                format!("cleared cache for {root}")
            } else {
                format!("no cached graph for {root}")
            }
        }
        "all" => format!("cleared {} cached graph(s)", output.removed),
        "prune" => format!("pruned {} missing project(s)", output.removed),
        _ => format!("removed {}", output.removed),
    }
}

fn to_pretty_json<T: Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string_pretty(value).map_err(|e| format!("no pude serializar a JSON: {e}"))
}

fn help_text(topic: HelpTopic) -> &'static str {
    match topic {
        HelpTopic::Root => {
            "\
Orion — terminal y herramientas de repositorio

Uso:
  orion                  Abre la ventana de Orion
  orion graph <cmd> ...  Consulta y administra el grafo de archivos
  orion --help           Muestra esta ayuda

Usa `orion graph --help` para ver los subcomandos del grafo."
        }
        HelpTopic::Graph => {
            "\
Uso: orion graph <subcomando> [opciones]

Subcomandos:
  query <archivo>        Vecinos entrantes/salientes de un archivo
      [--root <dir>] [--depth <N>] [--direction in|out|both] [--json] [--no-refresh]
      Defaults: --depth 1, --direction both

  summary                Resumen global del grafo, hubs y dependencias entre carpetas
      [--root <dir>] [--top <N>] [--json] [--no-refresh]
      Default: --top 10

  path <origen> <destino>
                         Camino dirigido más corto entre dos archivos
      [--root <dir>] [--json] [--no-refresh]

  refresh                Actualiza (o construye) el caché del grafo
      [--root <dir>] [--force] [--json]

  list                   Lista los proyectos con grafo en caché
      [--json]

  clear                  Borra el caché de un proyecto, todos o los inexistentes
      [--root <dir> | --all | --prune] [--json]"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|&item| item.to_string()).collect()
    }

    fn temp_dir(label: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("orion-cli-test-{label}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_file(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, content).unwrap();
    }

    fn sample_repo(label: &str) -> PathBuf {
        let root = temp_dir(label);
        write_file(&root, "src/main.rs", "mod app;\nmod core;\n");
        write_file(&root, "src/app.rs", "use crate::core;\n");
        write_file(&root, "src/core.rs", "use crate::util;\n");
        write_file(&root, "src/util.rs", "pub fn u() {}\n");
        write_file(&root, "docs/guide.md", "[main](../src/main.rs)\n");
        root
    }

    #[test]
    fn parse_help_variants() {
        for args in [s(&["--help"]), s(&["-h"]), s(&["help"])] {
            assert_eq!(parse_args(&args), Ok(Command::Help(HelpTopic::Root)));
        }

        for args in [
            s(&["help", "graph"]),
            s(&["graph", "--help"]),
            s(&["graph", "-h"]),
            s(&["graph", "help"]),
            s(&["graph", "query", "--help"]),
            s(&["graph", "summary", "-h"]),
            s(&["graph", "path", "--help"]),
            s(&["graph", "refresh", "--help"]),
            s(&["graph", "list", "--help"]),
            s(&["graph", "clear", "--help"]),
        ] {
            assert_eq!(parse_args(&args), Ok(Command::Help(HelpTopic::Graph)));
        }
    }

    #[test]
    fn parse_query_defaults_and_flags() {
        assert_eq!(
            parse_args(&s(&["graph", "query", "src/app.rs"])),
            Ok(Command::Graph(GraphCommand::Query {
                target: "src/app.rs".to_string(),
                root: None,
                depth: 1,
                direction: QueryDirection::Both,
                json: false,
                no_refresh: false,
            }))
        );

        assert_eq!(
            parse_args(&s(&[
                "graph",
                "query",
                "--root",
                "/repo",
                "--depth",
                "3",
                "--direction",
                "in",
                "--json",
                "--no-refresh",
                "core.rs",
            ])),
            Ok(Command::Graph(GraphCommand::Query {
                target: "core.rs".to_string(),
                root: Some(PathBuf::from("/repo")),
                depth: 3,
                direction: QueryDirection::In,
                json: true,
                no_refresh: true,
            }))
        );

        assert_eq!(
            parse_args(&s(&[
                "graph",
                "query",
                "a.rs",
                "--root=/repo",
                "--depth=2",
                "--direction=out",
            ])),
            Ok(Command::Graph(GraphCommand::Query {
                target: "a.rs".to_string(),
                root: Some(PathBuf::from("/repo")),
                depth: 2,
                direction: QueryDirection::Out,
                json: false,
                no_refresh: false,
            }))
        );
    }

    #[test]
    fn parse_summary_path_refresh_list_clear() {
        assert_eq!(
            parse_args(&s(&["graph", "summary"])),
            Ok(Command::Graph(GraphCommand::Summary {
                root: None,
                top: 10,
                json: false,
                no_refresh: false,
            }))
        );
        assert_eq!(
            parse_args(&s(&[
                "graph",
                "summary",
                "--root",
                "/proj",
                "--top",
                "5",
                "--json",
                "--no-refresh",
            ])),
            Ok(Command::Graph(GraphCommand::Summary {
                root: Some(PathBuf::from("/proj")),
                top: 5,
                json: true,
                no_refresh: true,
            }))
        );

        assert_eq!(
            parse_args(&s(&[
                "graph",
                "path",
                "a.rs",
                "b.rs",
                "--root=/proj",
                "--json",
                "--no-refresh",
            ])),
            Ok(Command::Graph(GraphCommand::Path {
                from: "a.rs".to_string(),
                to: "b.rs".to_string(),
                root: Some(PathBuf::from("/proj")),
                json: true,
                no_refresh: true,
            }))
        );

        assert_eq!(
            parse_args(&s(&[
                "graph", "refresh", "--root", "/proj", "--force", "--json"
            ])),
            Ok(Command::Graph(GraphCommand::Refresh {
                root: Some(PathBuf::from("/proj")),
                force: true,
                json: true,
            }))
        );

        assert_eq!(
            parse_args(&s(&["graph", "list", "--json"])),
            Ok(Command::Graph(GraphCommand::List { json: true }))
        );

        assert_eq!(
            parse_args(&s(&["graph", "clear"])),
            Ok(Command::Graph(GraphCommand::Clear {
                target: ClearTarget::Project(None),
                json: false,
            }))
        );
        assert_eq!(
            parse_args(&s(&["graph", "clear", "--root", "/proj", "--json"])),
            Ok(Command::Graph(GraphCommand::Clear {
                target: ClearTarget::Project(Some(PathBuf::from("/proj"))),
                json: true,
            }))
        );
        assert_eq!(
            parse_args(&s(&["graph", "clear", "--all"])),
            Ok(Command::Graph(GraphCommand::Clear {
                target: ClearTarget::All,
                json: false,
            }))
        );
        assert_eq!(
            parse_args(&s(&["graph", "clear", "--prune", "--json"])),
            Ok(Command::Graph(GraphCommand::Clear {
                target: ClearTarget::Prune,
                json: true,
            }))
        );
    }

    #[test]
    fn parse_errors_for_invalid_or_missing_args() {
        for bad in [
            s(&["unknown"]),
            s(&["help", "nope"]),
            s(&["graph"]),
            s(&["graph", "nope"]),
            s(&["graph", "query"]),
            s(&["graph", "query", "a.rs", "extra.rs"]),
            s(&["graph", "query", "a.rs", "--depth"]),
            s(&["graph", "query", "a.rs", "--depth", "abc"]),
            s(&["graph", "query", "a.rs", "--direction", "sideways"]),
            s(&["graph", "query", "a.rs", "--unknown"]),
            s(&["graph", "summary", "--top", "-1"]),
            s(&["graph", "summary", "extra"]),
            s(&["graph", "path", "only_one.rs"]),
            s(&["graph", "path", "a.rs", "b.rs", "c.rs"]),
            s(&["graph", "refresh", "--root"]),
            s(&["graph", "refresh", "--bad"]),
            s(&["graph", "list", "--bad"]),
            s(&["graph", "clear", "--all", "--prune"]),
            s(&["graph", "clear", "--all", "--root", "/proj"]),
            s(&["graph", "clear", "--prune", "--root", "/proj"]),
            s(&["graph", "clear", "--bad"]),
        ] {
            assert!(
                parse_args(&bad).is_err(),
                "se esperaba error al parsear {bad:?}"
            );
        }
    }

    #[test]
    fn execute_end_to_end_with_isolated_cache() {
        let cache = temp_dir("cache");
        let repo = sample_repo("repo");
        let root_str = repo.to_string_lossy().into_owned();

        // --no-refresh antes de generar caché falla con mensaje claro.
        let err = run_args(
            &s(&["graph", "summary", "--root", &root_str, "--no-refresh"]),
            Some(&cache),
        )
        .unwrap_err();
        assert!(
            err.contains("no hay caché guardado"),
            "error inesperado: {err}"
        );

        // list vacío.
        let empty_list = run_args(&s(&["graph", "list"]), Some(&cache)).unwrap();
        assert_eq!(empty_list, "no cached graphs");

        // refresh (primera vez -> full build).
        let ref_text =
            run_args(&s(&["graph", "refresh", "--root", &root_str]), Some(&cache)).unwrap();
        assert!(ref_text.contains("5 files"));
        assert!(ref_text.contains("full build"));

        // refresh sin --force (segunda vez -> cache hit, en JSON).
        let ref_json = run_args(
            &s(&["graph", "refresh", "--root", &root_str, "--json"]),
            Some(&cache),
        )
        .unwrap();
        let ref_val: serde_json::Value = serde_json::from_str(&ref_json).unwrap();
        assert_eq!(ref_val["source"], "cache_hit");
        assert_eq!(ref_val["nodes"], 5);

        // refresh con --force -> full_build.
        let force_json = run_args(
            &s(&["graph", "refresh", "--root", &root_str, "--force", "--json"]),
            Some(&cache),
        )
        .unwrap();
        let force_val: serde_json::Value = serde_json::from_str(&force_json).unwrap();
        assert_eq!(force_val["source"], "full_build");

        // query texto y JSON usando --no-refresh.
        let query_text = run_args(
            &s(&[
                "graph",
                "query",
                "core.rs",
                "--root",
                &root_str,
                "--depth",
                "2",
                "--direction",
                "both",
                "--no-refresh",
            ]),
            Some(&cache),
        )
        .unwrap();
        assert!(query_text.contains("src/core.rs"));
        assert!(query_text.contains("src/util.rs"));

        let query_json = run_args(
            &s(&[
                "graph",
                "query",
                "src/core.rs",
                "--root",
                &root_str,
                "--direction",
                "out",
                "--json",
                "--no-refresh",
            ]),
            Some(&cache),
        )
        .unwrap();
        let qv: serde_json::Value = serde_json::from_str(&query_json).unwrap();
        assert_eq!(qv["target"], "src/core.rs");
        assert_eq!(qv["outgoing"].as_array().unwrap().len(), 1);
        assert!(qv["incoming"].as_array().unwrap().is_empty());

        // summary texto y JSON.
        let sum_text = run_args(
            &s(&[
                "graph",
                "summary",
                "--root",
                &root_str,
                "--top",
                "3",
                "--no-refresh",
            ]),
            Some(&cache),
        )
        .unwrap();
        assert!(sum_text.contains("nodes: 5"));

        let sum_json = run_args(
            &s(&[
                "graph", "summary", "--root", &root_str, "--top", "2", "--json",
            ]),
            Some(&cache),
        )
        .unwrap();
        let sv: serde_json::Value = serde_json::from_str(&sum_json).unwrap();
        assert_eq!(sv["nodes"], 5);
        assert_eq!(sv["top_hubs"].as_array().unwrap().len(), 2);

        // path texto y JSON.
        let path_text = run_args(
            &s(&[
                "graph",
                "path",
                "docs/guide.md",
                "src/util.rs",
                "--root",
                &root_str,
                "--no-refresh",
            ]),
            Some(&cache),
        )
        .unwrap();
        assert_eq!(
            path_text,
            "docs/guide.md -> src/main.rs -> src/core.rs -> src/util.rs"
        );

        let path_json = run_args(
            &s(&[
                "graph",
                "path",
                "src/util.rs",
                "docs/guide.md",
                "--root",
                &root_str,
                "--json",
            ]),
            Some(&cache),
        )
        .unwrap();
        let pv: serde_json::Value = serde_json::from_str(&path_json).unwrap();
        assert!(pv["path"].is_null());

        // list muestra el proyecto.
        let list_json = run_args(&s(&["graph", "list", "--json"]), Some(&cache)).unwrap();
        let lv: serde_json::Value = serde_json::from_str(&list_json).unwrap();
        assert_eq!(lv.as_array().unwrap().len(), 1);

        // clear --root limpia el proyecto puntual.
        let clear_json = run_args(
            &s(&["graph", "clear", "--root", &root_str, "--json"]),
            Some(&cache),
        )
        .unwrap();
        let cv: serde_json::Value = serde_json::from_str(&clear_json).unwrap();
        assert_eq!(cv["mode"], "project");
        assert_eq!(cv["removed"], 1);

        // Ahora --no-refresh vuelve a fallar.
        assert!(
            run_args(
                &s(&["graph", "summary", "--root", &root_str, "--no-refresh"]),
                Some(&cache)
            )
            .is_err()
        );

        let _ = std::fs::remove_dir_all(&repo);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn execute_clear_all_and_prune() {
        let cache = temp_dir("cache-clear");
        let repo_a = sample_repo("repo-a");
        let repo_b = sample_repo("repo-b");
        let a_str = repo_a.to_string_lossy().into_owned();
        let b_str = repo_b.to_string_lossy().into_owned();

        run_args(&s(&["graph", "refresh", "--root", &a_str]), Some(&cache)).unwrap();
        run_args(&s(&["graph", "refresh", "--root", &b_str]), Some(&cache)).unwrap();

        // Borramos repo_b del disco y probamos --prune.
        std::fs::remove_dir_all(&repo_b).unwrap();
        let prune_json =
            run_args(&s(&["graph", "clear", "--prune", "--json"]), Some(&cache)).unwrap();
        let pv: serde_json::Value = serde_json::from_str(&prune_json).unwrap();
        assert_eq!(pv["mode"], "prune");
        assert_eq!(pv["removed"], 1);

        // Queda solo repo_a; lo limpiamos con --all.
        let all_text = run_args(&s(&["graph", "clear", "--all"]), Some(&cache)).unwrap();
        assert_eq!(all_text, "cleared 1 cached graph(s)");

        let list_after = run_args(&s(&["graph", "list"]), Some(&cache)).unwrap();
        assert_eq!(list_after, "no cached graphs");

        let _ = std::fs::remove_dir_all(&repo_a);
        let _ = std::fs::remove_dir_all(&cache);
    }
}
