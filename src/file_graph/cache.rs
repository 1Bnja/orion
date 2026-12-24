//! Caché centralizado e incremental del grafo de archivos.
//!
//! Guarda un JSON por proyecto (`graphs/<id>.json`) y un índice maestro (`graphs/index.json`) en
//! la carpeta de datos de Orion, sin escribir nunca archivos dentro del repositorio analizado.
//! Al recargar, compara `(tamaño, mtime)` de cada archivo: si nada cambió reconstruye el grafo sin
//! releer código fuente; si cambió hasta un 25 %, re-parsea solo los archivos modificados y los
//! que puedan verse afectados por altas o bajas.

#![allow(dead_code)]

use super::{
    FileEdge, FileGraph, FileIndex, FileNode, MAX_FILE_BYTES, collect_files, extract_links,
    file_stem, load, make_node, read_text_file,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Versión del formato en disco de `graphs/index.json` y `graphs/<id>.json`.
pub(crate) const CACHE_VERSION: u32 = 2;

const INDEX_FILE: &str = "index.json";

/// Resumen de un proyecto guardado en `graphs/index.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CachedProject {
    pub(crate) id: String,
    pub(crate) root: String,
    pub(crate) name: String,
    pub(crate) nodes: usize,
    pub(crate) edges: usize,
    pub(crate) truncated: usize,
    pub(crate) updated_at: u64,
}

/// Índice maestro de proyectos con grafo en caché (`graphs/index.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CachedIndex {
    pub(crate) version: u32,
    pub(crate) projects: Vec<CachedProject>,
}

/// Nodo persistido en `graphs/<id>.json` con su firma de disco y destinos salientes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CachedNode {
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) mtime_secs: u64,
    pub(crate) mtime_nanos: u32,
    pub(crate) outgoing: Vec<String>,
}

/// Grafo serializado de un proyecto en `graphs/<id>.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CachedGraph {
    pub(crate) version: u32,
    pub(crate) root: String,
    pub(crate) updated_at: u64,
    pub(crate) truncated: usize,
    pub(crate) nodes: Vec<CachedNode>,
}

/// Cómo se obtuvo el grafo en una carga con caché.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoadSource {
    CacheHit,
    Incremental { reparsed: usize, reused: usize },
    FullBuild,
}

/// Resultado de cargar un grafo: los datos del grafo y de dónde salieron.
#[derive(Clone, Debug)]
pub(crate) struct LoadedGraph {
    pub(crate) graph: FileGraph,
    pub(crate) source: LoadSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    size: u64,
    mtime_secs: u64,
    mtime_nanos: u32,
}

/// Carpeta centralizada donde Orion guarda los grafos en caché (`graphs/`).
/// En tests devuelve `None` porque `config::data_file` no toca los archivos del usuario.
pub(crate) fn cache_dir() -> Option<PathBuf> {
    crate::config::data_file("graphs")
}

/// Identificador estable para un proyecto: `<slug-carpeta>-<fnv1a64-hex16>`.
pub(crate) fn project_id(root: &Path) -> String {
    let canonical = canonical_root(root);
    let key = crate::paths::key(&canonical);
    let folder_name = canonical
        .file_name()
        .or_else(|| root.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("project");
    let slug = slugify(folder_name);
    let hash = fnv1a_64(key.as_bytes());
    format!("{slug}-{hash:016x}")
}

/// Carga el grafo de `root` usando el caché centralizado. Si no hay carpeta de caché (ej. en
/// tests), hace fallback a `load(root)` con `LoadSource::FullBuild`.
pub(crate) fn load_cached(root: &Path) -> Result<LoadedGraph, String> {
    match cache_dir() {
        Some(dir) => load_cached_in(&dir, root),
        None => Ok(LoadedGraph {
            graph: load(root)?,
            source: LoadSource::FullBuild,
        }),
    }
}

/// Igual que `load_cached`, pero usando `cache_dir` explícita (útil para tests aislados).
pub(crate) fn load_cached_in(cache_dir: &Path, root: &Path) -> Result<LoadedGraph, String> {
    if !root.is_dir() {
        return Err(format!("la ruta no es una carpeta: {}", root.display()));
    }

    let (paths, truncated) = collect_files(root)?;
    let stamps: Vec<FileStamp> = paths
        .iter()
        .map(|rel| read_stamp(&root.join(rel)))
        .collect();

    let id = project_id(root);
    let graph_file = graph_path(cache_dir, &id);

    if let Some(cached) = read_valid_cached_graph(&graph_file) {
        if is_exact_cache_hit(&cached, &paths, &stamps, truncated) {
            let graph = graph_from_cached(root.to_path_buf(), &cached);
            return Ok(LoadedGraph {
                graph,
                source: LoadSource::CacheHit,
            });
        }

        if let Some(loaded) =
            try_incremental_update(cache_dir, &id, root, &cached, &paths, &stamps, truncated)?
        {
            return Ok(loaded);
        }
    }

    full_build_and_save(cache_dir, &id, root, &paths, &stamps, truncated)
}

/// Fuerza un escaneo completo de `root` y actualiza el caché centralizado.
pub(crate) fn load_fresh(root: &Path) -> Result<LoadedGraph, String> {
    match cache_dir() {
        Some(dir) => load_fresh_in(&dir, root),
        None => Ok(LoadedGraph {
            graph: load(root)?,
            source: LoadSource::FullBuild,
        }),
    }
}

/// Igual que `load_fresh`, usando `cache_dir` explícita.
pub(crate) fn load_fresh_in(cache_dir: &Path, root: &Path) -> Result<LoadedGraph, String> {
    if !root.is_dir() {
        return Err(format!("la ruta no es una carpeta: {}", root.display()));
    }

    let (paths, truncated) = collect_files(root)?;
    let stamps: Vec<FileStamp> = paths
        .iter()
        .map(|rel| read_stamp(&root.join(rel)))
        .collect();
    let id = project_id(root);

    full_build_and_save(cache_dir, &id, root, &paths, &stamps, truncated)
}

/// Lee el grafo guardado de `root` sin tocar el repositorio. Devuelve `Ok(None)` si no existe.
pub(crate) fn load_stored_only(root: &Path) -> Result<Option<FileGraph>, String> {
    match cache_dir() {
        Some(dir) => load_stored_only_in(&dir, root),
        None => Ok(None),
    }
}

/// Igual que `load_stored_only`, usando `cache_dir` explícita.
pub(crate) fn load_stored_only_in(
    cache_dir: &Path,
    root: &Path,
) -> Result<Option<FileGraph>, String> {
    let id = project_id(root);
    let path = graph_path(cache_dir, &id);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("no pude leer caché {}: {e}", path.display())),
    };
    let cached: CachedGraph = serde_json::from_str(&text)
        .map_err(|e| format!("caché corrupto en {}: {e}", path.display()))?;
    if cached.version != CACHE_VERSION {
        return Err(format!(
            "versión de caché incompatible en {}: {} (esperada {CACHE_VERSION})",
            path.display(),
            cached.version
        ));
    }
    let graph_root = if cached.root.is_empty() {
        root.to_path_buf()
    } else {
        PathBuf::from(&cached.root)
    };
    Ok(Some(graph_from_cached(graph_root, &cached)))
}

/// Lista todos los proyectos presentes en `graphs/index.json`, ordenados del más reciente al más
/// antiguo.
pub(crate) fn list_cached() -> Result<Vec<CachedProject>, String> {
    match cache_dir() {
        Some(dir) => list_cached_in(&dir),
        None => Ok(Vec::new()),
    }
}

/// Igual que `list_cached`, usando `cache_dir` explícita.
pub(crate) fn list_cached_in(cache_dir: &Path) -> Result<Vec<CachedProject>, String> {
    let Some(mut index) = read_index(cache_dir)? else {
        return Ok(Vec::new());
    };
    index
        .projects
        .sort_unstable_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.name.cmp(&b.name)));
    Ok(index.projects)
}

/// Borra el caché de un proyecto puntual (su `<id>.json` y su entrada en `index.json`).
/// Devuelve `true` si había algo que borrar.
pub(crate) fn clear_project(root: &Path) -> Result<bool, String> {
    match cache_dir() {
        Some(dir) => clear_project_in(&dir, root),
        None => Ok(false),
    }
}

/// Igual que `clear_project`, usando `cache_dir` explícita.
pub(crate) fn clear_project_in(cache_dir: &Path, root: &Path) -> Result<bool, String> {
    let id = project_id(root);
    let removed_file = remove_if_exists(&graph_path(cache_dir, &id))?;

    let mut removed_index = false;
    if let Some(mut index) = read_index(cache_dir)? {
        let before = index.projects.len();
        index.projects.retain(|p| p.id != id);
        if index.projects.len() != before {
            removed_index = true;
            write_index(cache_dir, &index)?;
        }
    }

    Ok(removed_file || removed_index)
}

/// Borra todos los grafos guardados y limpia `index.json`. Devuelve cuántos proyectos se borraron.
pub(crate) fn clear_all() -> Result<usize, String> {
    match cache_dir() {
        Some(dir) => clear_all_in(&dir),
        None => Ok(0),
    }
}

/// Igual que `clear_all`, usando `cache_dir` explícita.
pub(crate) fn clear_all_in(cache_dir: &Path) -> Result<usize, String> {
    if !cache_dir.exists() {
        return Ok(0);
    }

    let mut removed_ids: HashSet<String> = HashSet::new();
    if let Ok(Some(index)) = read_index(cache_dir) {
        for project in index.projects {
            removed_ids.insert(project.id);
        }
    }

    let entries = std::fs::read_dir(cache_dir)
        .map_err(|e| format!("no pude leer {}: {e}", cache_dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".json") {
            continue;
        }
        if name == INDEX_FILE {
            remove_if_exists(&path)?;
            continue;
        }
        if let Some(stem) = name.strip_suffix(".json") {
            removed_ids.insert(stem.to_string());
        }
        remove_if_exists(&path)?;
    }

    Ok(removed_ids.len())
}

/// Elimina del índice y del disco los proyectos cuya carpeta `root` ya no existe.
/// Devuelve cuántos proyectos se limpiaron.
pub(crate) fn prune_missing() -> Result<usize, String> {
    match cache_dir() {
        Some(dir) => prune_missing_in(&dir),
        None => Ok(0),
    }
}

/// Igual que `prune_missing`, usando `cache_dir` explícita.
pub(crate) fn prune_missing_in(cache_dir: &Path) -> Result<usize, String> {
    let Some(mut index) = read_index(cache_dir)? else {
        return Ok(0);
    };

    let mut pruned = 0usize;
    let mut kept = Vec::with_capacity(index.projects.len());
    for project in index.projects {
        if Path::new(&project.root).is_dir() {
            kept.push(project);
        } else {
            remove_if_exists(&graph_path(cache_dir, &project.id))?;
            pruned += 1;
        }
    }

    if pruned > 0 {
        index.projects = kept;
        write_index(cache_dir, &index)?;
    }

    Ok(pruned)
}

// ---------------------------------------------------------------------------
// Construcción completa e incremental
// ---------------------------------------------------------------------------

fn is_exact_cache_hit(
    cached: &CachedGraph,
    paths: &[String],
    stamps: &[FileStamp],
    truncated: usize,
) -> bool {
    if cached.truncated != truncated || cached.nodes.len() != paths.len() {
        return false;
    }
    cached
        .nodes
        .iter()
        .zip(paths.iter().zip(stamps.iter()))
        .all(|(cn, (path, stamp))| {
            cn.path == *path
                && cn.size == stamp.size
                && cn.mtime_secs == stamp.mtime_secs
                && cn.mtime_nanos == stamp.mtime_nanos
        })
}

fn try_incremental_update(
    cache_dir: &Path,
    id: &str,
    root: &Path,
    cached: &CachedGraph,
    paths: &[String],
    stamps: &[FileStamp],
    truncated: usize,
) -> Result<Option<LoadedGraph>, String> {
    // Si cambió el truncado de MAX_FILES, reconstruimos entero para no arrastrar recortes viejos.
    if cached.truncated != truncated {
        return Ok(None);
    }

    let old_map: HashMap<&str, &CachedNode> =
        cached.nodes.iter().map(|n| (n.path.as_str(), n)).collect();
    let new_set: HashSet<&str> = paths.iter().map(String::as_str).collect();

    let mut added: Vec<&str> = Vec::new();
    let mut modified: Vec<usize> = Vec::new();
    for (idx, (path, stamp)) in paths.iter().zip(stamps.iter()).enumerate() {
        match old_map.get(path.as_str()) {
            None => added.push(path.as_str()),
            Some(old) => {
                if old.size != stamp.size
                    || old.mtime_secs != stamp.mtime_secs
                    || old.mtime_nanos != stamp.mtime_nanos
                {
                    modified.push(idx);
                }
            }
        }
    }
    let removed: Vec<&str> = cached
        .nodes
        .iter()
        .map(|n| n.path.as_str())
        .filter(|p| !new_set.contains(p))
        .collect();

    let changed = added.len() + removed.len() + modified.len();
    let total = paths.len().max(cached.nodes.len()).max(1);
    // Si cambió más del 25 % de los archivos, conviene reconstruir todo desde cero.
    if changed * 4 > total {
        return Ok(None);
    }

    let nodes: Vec<FileNode> = paths.iter().map(|p| make_node(p)).collect();
    let index = FileIndex::new(&nodes);

    let mut to_reparse = vec![false; paths.len()];
    for &idx in &modified {
        to_reparse[idx] = true;
    }
    for (idx, path) in paths.iter().enumerate() {
        if !old_map.contains_key(path.as_str()) {
            to_reparse[idx] = true;
        }
    }

    // Si hubo altas o bajas, re-parseamos también archivos que puedan cambiar de resolución por
    // colisiones de carpeta, nombre o stem en `FileIndex`.
    if !added.is_empty() || !removed.is_empty() {
        let mut affected_folders: HashSet<String> = HashSet::new();
        let mut affected_names: HashSet<String> = HashSet::new();
        let mut affected_stems: HashSet<String> = HashSet::new();

        for path in added.iter().chain(removed.iter()) {
            let n = make_node(path);
            affected_folders.insert(n.folder.clone());
            if let Some((parent, _)) = n.folder.rsplit_once('/') {
                affected_folders.insert(parent.to_string());
            } else if !n.folder.is_empty() {
                affected_folders.insert(String::new());
            }
            affected_names.insert(n.name.to_lowercase());
            affected_stems.insert(file_stem(&n.name).to_lowercase());
        }

        for (idx, node) in nodes.iter().enumerate() {
            if to_reparse[idx] {
                continue;
            }
            let stem_lower = file_stem(&node.name).to_lowercase();
            let module_folder = if node.folder.is_empty() {
                stem_lower.clone()
            } else {
                format!("{}/{stem_lower}", node.folder)
            };
            let hit_self = affected_folders.contains(&node.folder)
                || affected_folders.contains(&module_folder)
                || affected_names.contains(&node.name.to_lowercase())
                || affected_stems.contains(&stem_lower);

            let hit_outgoing = old_map.get(node.path.as_str()).is_some_and(|old| {
                old.outgoing.iter().any(|target| {
                    if !new_set.contains(target.as_str()) {
                        return true;
                    }
                    let tn = make_node(target);
                    affected_names.contains(&tn.name.to_lowercase())
                        || affected_stems.contains(&file_stem(&tn.name).to_lowercase())
                })
            });

            if hit_self || hit_outgoing {
                to_reparse[idx] = true;
            }
        }
    }

    let mut reparsed = 0usize;
    let mut reused = 0usize;
    let mut cached_nodes = Vec::with_capacity(nodes.len());
    let mut edge_set: HashSet<(usize, usize)> = HashSet::new();

    for (from, (node, stamp)) in nodes.iter().zip(stamps.iter()).enumerate() {
        let mut outgoing_paths: Vec<String> = Vec::new();
        if to_reparse[from] {
            reparsed += 1;
            if stamp.size <= MAX_FILE_BYTES
                && let Some(text) = read_text_file(&root.join(&node.path))
            {
                let mut targets = Vec::new();
                extract_links(from, node, &text, &index, &mut targets);
                for to in targets {
                    if to != from && edge_set.insert((from, to)) {
                        outgoing_paths.push(nodes[to].path.clone());
                    }
                }
            }
        } else {
            reused += 1;
            if let Some(old) = old_map.get(node.path.as_str()) {
                for target in &old.outgoing {
                    if let Some(to) = index.get(target)
                        && to != from
                        && edge_set.insert((from, to))
                    {
                        outgoing_paths.push(nodes[to].path.clone());
                    }
                }
            }
        }
        outgoing_paths.sort_unstable();
        cached_nodes.push(CachedNode {
            path: node.path.clone(),
            size: stamp.size,
            mtime_secs: stamp.mtime_secs,
            mtime_nanos: stamp.mtime_nanos,
            outgoing: outgoing_paths,
        });
    }

    let graph = finish_graph(root.to_path_buf(), nodes, edge_set, truncated);
    persist_cache(cache_dir, id, root, &graph, cached_nodes)?;

    Ok(Some(LoadedGraph {
        graph,
        source: LoadSource::Incremental { reparsed, reused },
    }))
}

fn full_build_and_save(
    cache_dir: &Path,
    id: &str,
    root: &Path,
    paths: &[String],
    stamps: &[FileStamp],
    truncated: usize,
) -> Result<LoadedGraph, String> {
    let nodes: Vec<FileNode> = paths.iter().map(|p| make_node(p)).collect();
    let index = FileIndex::new(&nodes);

    let mut cached_nodes = Vec::with_capacity(nodes.len());
    let mut edge_set: HashSet<(usize, usize)> = HashSet::new();

    for (from, (node, stamp)) in nodes.iter().zip(stamps.iter()).enumerate() {
        let mut outgoing_paths = Vec::new();
        if stamp.size <= MAX_FILE_BYTES
            && let Some(text) = read_text_file(&root.join(&node.path))
        {
            let mut targets = Vec::new();
            extract_links(from, node, &text, &index, &mut targets);
            for to in targets {
                if to != from && edge_set.insert((from, to)) {
                    outgoing_paths.push(nodes[to].path.clone());
                }
            }
        }
        outgoing_paths.sort_unstable();
        cached_nodes.push(CachedNode {
            path: node.path.clone(),
            size: stamp.size,
            mtime_secs: stamp.mtime_secs,
            mtime_nanos: stamp.mtime_nanos,
            outgoing: outgoing_paths,
        });
    }

    let graph = finish_graph(root.to_path_buf(), nodes, edge_set, truncated);
    persist_cache(cache_dir, id, root, &graph, cached_nodes)?;

    Ok(LoadedGraph {
        graph,
        source: LoadSource::FullBuild,
    })
}

fn finish_graph(
    root: PathBuf,
    mut nodes: Vec<FileNode>,
    edge_set: HashSet<(usize, usize)>,
    truncated: usize,
) -> FileGraph {
    let mut edges: Vec<FileEdge> = edge_set
        .into_iter()
        .map(|(from, to)| FileEdge { from, to })
        .collect();
    edges.sort_unstable_by_key(|e| (e.from, e.to));

    for edge in &edges {
        nodes[edge.from].outgoing += 1;
        nodes[edge.to].incoming += 1;
    }

    FileGraph {
        root,
        nodes,
        edges,
        truncated,
    }
}

fn graph_from_cached(root: PathBuf, cached: &CachedGraph) -> FileGraph {
    let nodes: Vec<FileNode> = cached.nodes.iter().map(|n| make_node(&n.path)).collect();
    let by_path: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.path.as_str(), i))
        .collect();

    let mut edge_set: HashSet<(usize, usize)> = HashSet::new();
    for (from, cn) in cached.nodes.iter().enumerate() {
        for target in &cn.outgoing {
            if let Some(&to) = by_path.get(target.as_str())
                && to != from
            {
                edge_set.insert((from, to));
            }
        }
    }

    finish_graph(root, nodes, edge_set, cached.truncated)
}

// ---------------------------------------------------------------------------
// Persistencia y utilidades
// ---------------------------------------------------------------------------

fn persist_cache(
    cache_dir: &Path,
    id: &str,
    root: &Path,
    graph: &FileGraph,
    cached_nodes: Vec<CachedNode>,
) -> Result<(), String> {
    let updated_at = now_secs();
    let canonical = canonical_root(root);
    let root_str = canonical.to_string_lossy().into_owned();
    let name = canonical
        .file_name()
        .or_else(|| root.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or(&root_str)
        .to_string();

    let cached_graph = CachedGraph {
        version: CACHE_VERSION,
        root: root_str.clone(),
        updated_at,
        truncated: graph.truncated,
        nodes: cached_nodes,
    };

    let graph_json = serde_json::to_string_pretty(&cached_graph)
        .map_err(|e| format!("no pude serializar el grafo en caché: {e}"))?;
    let path = graph_path(cache_dir, id);
    crate::config::write_atomic(&path, graph_json)
        .map_err(|e| format!("no pude guardar {}: {e}", path.display()))?;

    // Si index.json estaba corrupto, empezamos uno limpio en vez de fallar el guardado.
    let mut index = read_index(cache_dir).ok().flatten().unwrap_or(CachedIndex {
        version: CACHE_VERSION,
        projects: Vec::new(),
    });
    index.version = CACHE_VERSION;
    let entry = CachedProject {
        id: id.to_string(),
        root: root_str,
        name,
        nodes: graph.nodes.len(),
        edges: graph.edges.len(),
        truncated: graph.truncated,
        updated_at,
    };
    if let Some(existing) = index.projects.iter_mut().find(|p| p.id == id) {
        *existing = entry;
    } else {
        index.projects.push(entry);
    }
    write_index(cache_dir, &index)
}

fn read_valid_cached_graph(path: &Path) -> Option<CachedGraph> {
    let text = std::fs::read_to_string(path).ok()?;
    let cached: CachedGraph = serde_json::from_str(&text).ok()?;
    if cached.version != CACHE_VERSION {
        return None;
    }
    Some(cached)
}

fn read_index(cache_dir: &Path) -> Result<Option<CachedIndex>, String> {
    let path = cache_dir.join(INDEX_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("no pude leer {}: {e}", path.display())),
    };
    let index: CachedIndex = serde_json::from_str(&text)
        .map_err(|e| format!("índice de grafos corrupto en {}: {e}", path.display()))?;
    if index.version != CACHE_VERSION {
        return Ok(None);
    }
    Ok(Some(index))
}

fn write_index(cache_dir: &Path, index: &CachedIndex) -> Result<(), String> {
    let path = cache_dir.join(INDEX_FILE);
    let json = serde_json::to_string_pretty(index)
        .map_err(|e| format!("no pude serializar índice de grafos: {e}"))?;
    crate::config::write_atomic(&path, json)
        .map_err(|e| format!("no pude guardar {}: {e}", path.display()))
}

fn graph_path(cache_dir: &Path, id: &str) -> PathBuf {
    cache_dir.join(format!("{id}.json"))
}

fn remove_if_exists(path: &Path) -> Result<bool, String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("no pude borrar {}: {e}", path.display())),
    }
}

fn canonical_root(root: &Path) -> PathBuf {
    std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())
}

fn read_stamp(path: &Path) -> FileStamp {
    let Ok(meta) = std::fs::metadata(path) else {
        return FileStamp {
            size: 0,
            mtime_secs: 0,
            mtime_nanos: 0,
        };
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    FileStamp {
        size: meta.len(),
        mtime_secs: mtime.map_or(0, |d| d.as_secs()),
        mtime_nanos: mtime.map_or(0, |d| d.subsec_nanos()),
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 32 {
            break;
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "project".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Hash FNV-1a de 64 bits (estable entre versiones y plataformas, sin dependencias externas).
fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf29ce484222325;
    const PRIME: u64 = 0x100000001b3;
    let mut hash = OFFSET;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "orion-graph-cache-{label}-{}-{n}",
            std::process::id()
        ));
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

    fn edge_pairs(graph: &FileGraph) -> Vec<(&str, &str)> {
        graph
            .edges
            .iter()
            .map(|e| {
                (
                    graph.nodes[e.from].path.as_str(),
                    graph.nodes[e.to].path.as_str(),
                )
            })
            .collect()
    }

    #[test]
    fn project_id_is_stable_and_distinct() {
        let a = temp_dir("Alpha Project");
        let b = temp_dir("Beta Project");

        let id1 = project_id(&a);
        let id2 = project_id(&a.join("."));
        let id_b = project_id(&b);

        assert_eq!(id1, id2);
        assert_ne!(id1, id_b);
        assert!(id1.starts_with("orion-graph-cache-alpha-project-"));
        let hex = id1.rsplit_once('-').unwrap().1;
        assert_eq!(hex.len(), 16);
        assert!(hex.chars().all(|c| c.is_ascii_hexdigit()));

        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn cache_hit_does_not_reread_sources_or_write_in_repo() {
        let repo = temp_dir("hit-repo");
        let cache = temp_dir("hit-cache");
        write_file(&repo, "src/main.rs", "mod helper;\n");
        write_file(&repo, "src/helper.rs", "pub fn ok() {}\n");
        write_file(&repo, "README.md", "[main](src/main.rs)\n");

        let first = load_cached_in(&cache, &repo).unwrap();
        assert_eq!(first.source, LoadSource::FullBuild);
        assert_eq!(first.graph.nodes.len(), 3);
        assert_eq!(first.graph.edges.len(), 2);
        // Nunca se crean archivos dentro del repo.
        assert!(!repo.join(".orion").exists());

        // Inyectamos una arista sintética en el caché sin tocar el disco del repo para comprobar
        // que CacheHit reconstruye desde el caché sin releer los fuentes.
        let id = project_id(&repo);
        let path = graph_path(&cache, &id);
        let mut stored: CachedGraph =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        stored
            .nodes
            .iter_mut()
            .find(|n| n.path == "src/helper.rs")
            .unwrap()
            .outgoing
            .push("README.md".to_string());
        std::fs::write(&path, serde_json::to_string_pretty(&stored).unwrap()).unwrap();

        let second = load_cached_in(&cache, &repo).unwrap();
        assert_eq!(second.source, LoadSource::CacheHit);
        let pairs = edge_pairs(&second.graph);
        assert!(pairs.contains(&("src/helper.rs", "README.md")));

        let _ = std::fs::remove_dir_all(&repo);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn incremental_on_modify_add_and_delete() {
        let repo = temp_dir("inc-repo");
        let cache = temp_dir("inc-cache");
        // 8 archivos en carpetas separadas para que 1 cambio sea <= 25 % y haya nodos reutilizados.
        write_file(&repo, "src/main.rs", "mod a;\n");
        write_file(&repo, "src/a.rs", "pub fn a() {}\n");
        write_file(&repo, "lib/b.rs", "pub fn b() {}\n");
        write_file(&repo, "lib/c.rs", "pub fn c() {}\n");
        write_file(&repo, "docs/d1.md", "# D1\n");
        write_file(&repo, "docs/d2.md", "# D2\n");
        write_file(&repo, "pkg/p1.py", "X = 1\n");
        write_file(&repo, "pkg/p2.py", "Y = 2\n");

        let initial = load_cached_in(&cache, &repo).unwrap();
        assert_eq!(initial.source, LoadSource::FullBuild);

        // 1. Modificar un solo archivo (cambia tamaño): solo se re-parsea ese archivo.
        write_file(&repo, "docs/d1.md", "# D1\n[D2](d2.md)\n");
        let after_mod = load_cached_in(&cache, &repo).unwrap();
        assert_eq!(
            after_mod.source,
            LoadSource::Incremental {
                reparsed: 1,
                reused: 7
            }
        );
        assert!(edge_pairs(&after_mod.graph).contains(&("docs/d1.md", "docs/d2.md")));

        // 2. Agregar un archivo en `src/`: re-parsea la carpeta afectada y reutiliza el resto.
        write_file(&repo, "src/extra.rs", "use super::a;\n");
        let after_add = load_cached_in(&cache, &repo).unwrap();
        match after_add.source {
            LoadSource::Incremental { reparsed, reused } => {
                assert!(reparsed >= 1);
                assert!(
                    reused >= 5,
                    "esperaba reutilizar carpetas no afectadas, reused={reused}"
                );
                assert_eq!(reparsed + reused, 9);
            }
            other => panic!("esperaba Incremental tras alta, obtuve {other:?}"),
        }
        assert!(edge_pairs(&after_add.graph).contains(&("src/extra.rs", "src/a.rs")));

        // 3. Borrar un archivo: desaparece del grafo y sus aristas se limpian.
        std::fs::remove_file(repo.join("docs/d2.md")).unwrap();
        let after_del = load_cached_in(&cache, &repo).unwrap();
        match after_del.source {
            LoadSource::Incremental { reparsed, reused } => {
                assert!(
                    reused >= 5,
                    "esperaba reutilizar archivos no afectados, reused={reused}"
                );
                assert_eq!(reparsed + reused, 8);
            }
            other => panic!("esperaba Incremental tras baja, obtuve {other:?}"),
        }
        assert!(!after_del.graph.nodes.iter().any(|n| n.path == "docs/d2.md"));
        assert!(!edge_pairs(&after_del.graph).contains(&("docs/d1.md", "docs/d2.md")));

        let _ = std::fs::remove_dir_all(&repo);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn rebuilds_fully_when_more_than_25_percent_changed() {
        let repo = temp_dir("rebuild-repo");
        let cache = temp_dir("rebuild-cache");
        write_file(&repo, "a.rs", "pub fn a() {}\n");
        write_file(&repo, "b.rs", "pub fn b() {}\n");
        write_file(&repo, "c.rs", "pub fn c() {}\n");
        write_file(&repo, "d.rs", "pub fn d() {}\n");

        assert_eq!(
            load_cached_in(&cache, &repo).unwrap().source,
            LoadSource::FullBuild
        );

        // 2 de 4 archivos = 50 % > 25 % -> FullBuild.
        write_file(&repo, "a.rs", "pub fn a() { let _ = 123; }\n");
        write_file(&repo, "b.rs", "pub fn b() { let _ = 456; }\n");

        let reloaded = load_cached_in(&cache, &repo).unwrap();
        assert_eq!(reloaded.source, LoadSource::FullBuild);

        let _ = std::fs::remove_dir_all(&repo);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn corrupt_json_and_wrong_version_fall_back_to_full_build() {
        let repo = temp_dir("corrupt-repo");
        let cache = temp_dir("corrupt-cache");
        write_file(&repo, "src/main.rs", "fn main() {}\n");

        let id = project_id(&repo);
        let path = graph_path(&cache, &id);
        std::fs::write(&path, "{ esto no es json válido").unwrap();

        let loaded = load_cached_in(&cache, &repo).unwrap();
        assert_eq!(loaded.source, LoadSource::FullBuild);

        // Versión distinta también dispara FullBuild.
        let mut stored: CachedGraph =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        stored.version = 999;
        std::fs::write(&path, serde_json::to_string(&stored).unwrap()).unwrap();

        let loaded2 = load_cached_in(&cache, &repo).unwrap();
        assert_eq!(loaded2.source, LoadSource::FullBuild);

        let _ = std::fs::remove_dir_all(&repo);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn load_fresh_and_load_stored_only() {
        let repo = temp_dir("fresh-repo");
        let cache = temp_dir("fresh-cache");
        write_file(&repo, "a.md", "[[b]]\n");
        write_file(&repo, "b.md", "# B\n");

        assert!(load_stored_only_in(&cache, &repo).unwrap().is_none());

        let loaded = load_cached_in(&cache, &repo).unwrap();
        assert_eq!(loaded.source, LoadSource::FullBuild);
        assert_eq!(
            load_cached_in(&cache, &repo).unwrap().source,
            LoadSource::CacheHit
        );

        // load_fresh siempre hace FullBuild aunque no haya cambios.
        let fresh = load_fresh_in(&cache, &repo).unwrap();
        assert_eq!(fresh.source, LoadSource::FullBuild);

        // load_stored_only lee del caché sin tocar el repo.
        let stored = load_stored_only_in(&cache, &repo).unwrap().unwrap();
        assert_eq!(stored.nodes.len(), 2);
        assert_eq!(stored.edges.len(), 1);

        let _ = std::fs::remove_dir_all(&repo);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn multi_project_list_clear_and_prune() {
        let repo_a = temp_dir("proj-a");
        let repo_b = temp_dir("proj-b");
        let repo_c = temp_dir("proj-c");
        let cache = temp_dir("multi-cache");
        write_file(&repo_a, "a.rs", "fn a() {}\n");
        write_file(&repo_b, "b.rs", "fn b() {}\n");
        write_file(&repo_c, "c.rs", "fn c() {}\n");

        load_cached_in(&cache, &repo_a).unwrap();
        load_cached_in(&cache, &repo_b).unwrap();
        load_cached_in(&cache, &repo_c).unwrap();

        let listed = list_cached_in(&cache).unwrap();
        assert_eq!(listed.len(), 3);

        // Borrar un proyecto puntual.
        assert!(clear_project_in(&cache, &repo_a).unwrap());
        assert!(!clear_project_in(&cache, &repo_a).unwrap());
        assert_eq!(list_cached_in(&cache).unwrap().len(), 2);

        // Borrar la carpeta de repo_b y correr prune_missing.
        let id_b = project_id(&repo_b);
        std::fs::remove_dir_all(&repo_b).unwrap();
        assert_eq!(prune_missing_in(&cache,).unwrap(), 1);
        assert!(!graph_path(&cache, &id_b).exists());
        assert_eq!(list_cached_in(&cache).unwrap().len(), 1);

        // Limpiar todo.
        assert_eq!(clear_all_in(&cache).unwrap(), 1);
        assert!(list_cached_in(&cache).unwrap().is_empty());
        assert_eq!(clear_all_in(&cache).unwrap(), 0);

        let _ = std::fs::remove_dir_all(&repo_a);
        let _ = std::fs::remove_dir_all(&repo_c);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn fallback_without_cache_dir_in_tests() {
        assert!(cache_dir().is_none());
        let repo = temp_dir("fallback-repo");
        write_file(&repo, "main.rs", "fn main() {}\n");

        let a = load_cached(&repo).unwrap();
        assert_eq!(a.source, LoadSource::FullBuild);
        assert_eq!(a.graph.nodes.len(), 1);

        let b = load_fresh(&repo).unwrap();
        assert_eq!(b.source, LoadSource::FullBuild);
        assert!(load_stored_only(&repo).unwrap().is_none());

        let _ = std::fs::remove_dir_all(&repo);
    }
}
