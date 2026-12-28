//! Motor de análisis de archivos y vínculos: recorre un repositorio (o carpeta), lee los archivos
//! de código y documentación y construye un grafo dirigido de dependencias y enlaces entre ellos.
//!
//! No depende de `egui`: devuelve datos puros (`FileGraph`) listos para dibujar o inspeccionar en
//! tests sin interfaz gráfica.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod cache;
mod layout;
mod query;

#[allow(unused_imports)]
pub(crate) use cache::*;
#[allow(unused_imports)]
pub(crate) use layout::*;
#[allow(unused_imports)]
pub(crate) use query::*;

/// Tope de archivos a incluir en el grafo; si el proyecto tiene más, el sobrante queda en
/// `FileGraph::truncated`.
pub(crate) const MAX_FILES: usize = 1200;

/// Límite de tamaño por archivo al leer contenido (512 KiB). Los archivos más grandes siguen
/// apareciendo como nodos, pero sin aristas salientes.
pub(crate) const MAX_FILE_BYTES: u64 = 512 * 1024;

/// Radio mínimo y máximo de un nodo en la visualización según su grado.
pub(crate) const MIN_RADIUS: f32 = 5.0;
pub(crate) const MAX_RADIUS: f32 = 28.0;

/// Carpetas de artefactos o dependencias que se omiten cuando no hay repositorio Git.
const IGNORED_DIRS: &[&str] = &[
    ".git",
    ".orion",
    "target",
    "node_modules",
    ".venv",
    "venv",
    "__pycache__",
    "dist",
    "build",
    ".next",
    ".cache",
    "vendor",
    ".idea",
    ".vscode",
    ".godot",
    ".gradle",
    ".dart_tool",
    ".svelte-kit",
    ".nuxt",
    ".astro",
    "Pods",
    "DerivedData",
    "out",
    "obj",
];

/// Extensiones (en minúsculas) excluidas del grafo: binarios, multimedia, metadatos de motor y
/// lockfiles/sourcemaps. El resto de archivos de texto/código entran por defecto.
const IGNORED_EXTENSIONS: &[&str] = &[
    // Imágenes y vectores
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "icns", "svg", "tif", "tiff", "psd", "tga",
    "dds", "exr", "hdr", "ctex", // Audio/video
    "mp3", "wav", "ogg", "flac", "aac", "m4a", "mp4", "webm", "mov", "avi", "mkv",
    // Fuentes
    "ttf", "otf", "woff", "woff2", "eot", // Assets 3D / binarios / metadatos de motor
    "glb", "gltf", "fbx", "blend", "dae", "3ds", "stl", "mesh", "scn", "bin", "dat", "pak", "wasm",
    "import", "uid", "md5", "cache", // Comprimidos y compilados
    "zip", "tar", "gz", "bz2", "xz", "7z", "rar", "exe", "dll", "so", "dylib", "a", "lib", "o",
    "obj", "pdb", "class", "jar", "pyc", "pyo", "rlib", "rmeta",
    // Documentos binarios, DBs y sourcemaps
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "sqlite", "sqlite3", "db", "lock", "map",
];

/// Nombres de archivo (en minúsculas) excluidos del grafo: control de git/SO y lockfiles.
const IGNORED_FILES: &[&str] = &[
    // Archivos de control de git/SO
    ".gitignore",
    ".gitattributes",
    ".gitmodules",
    ".gitkeep",
    ".keep",
    ".gdignore",
    ".ds_store",
    "thumbs.db",
    // Lockfiles
    "cargo.lock",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "poetry.lock",
    "uv.lock",
    "gemfile.lock",
    "composer.lock",
    "pipfile.lock",
    "flake.lock",
];

/// Extensiones probadas al resolver imports relativos de JS/TS/Vue/Svelte sin extensión explícita.
const JS_RESOLVE_EXTS: &[&str] = &[
    "ts", "tsx", "js", "jsx", "mjs", "cjs", "vue", "svelte", "css", "scss",
];

/// Radio visual de un nodo según su grado (`incoming + outgoing`).
pub(crate) fn node_radius(degree: usize) -> f32 {
    (MIN_RADIUS + 3.2 * (degree as f32).sqrt()).clamp(MIN_RADIUS, MAX_RADIUS)
}

/// Un archivo dentro del grafo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileNode {
    /// Ruta relativa normalizada con `/` (ej. `"src/app/graph.rs"`).
    pub(crate) path: String,
    /// Nombre corto del archivo (ej. `"graph.rs"`).
    pub(crate) name: String,
    /// Carpeta contenedora con `/`, o `""` si está en la raíz.
    pub(crate) folder: String,
    /// Extensión en minúsculas (ej. `"rs"`, `"md"`).
    pub(crate) ext: String,
    /// Cuántos archivos lo llaman o enlazan.
    pub(crate) incoming: usize,
    /// A cuántos archivos llama o enlaza.
    pub(crate) outgoing: usize,
}

impl FileNode {
    /// Grado total del nodo (`incoming + outgoing`).
    pub(crate) fn degree(&self) -> usize {
        self.incoming + self.outgoing
    }
}

/// Un vínculo dirigido desde `from` hacia `to` (índices en `FileGraph::nodes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FileEdge {
    pub(crate) from: usize,
    pub(crate) to: usize,
}

/// El grafo completo de archivos de un proyecto.
#[derive(Clone, Debug)]
pub(crate) struct FileGraph {
    pub(crate) root: PathBuf,
    pub(crate) nodes: Vec<FileNode>,
    pub(crate) edges: Vec<FileEdge>,
    /// Cuántos archivos válidos quedaron fuera por superar `MAX_FILES`.
    pub(crate) truncated: usize,
}

/// Escanea `root`, lee los archivos válidos y devuelve el `FileGraph`.
pub(crate) fn load(root: &Path) -> Result<FileGraph, String> {
    if !root.is_dir() {
        return Err(format!("la ruta no es una carpeta: {}", root.display()));
    }
    let (paths, truncated) = collect_files(root)?;
    let mut items = Vec::with_capacity(paths.len());
    for rel in paths {
        let full = root.join(&rel);
        let content = match std::fs::metadata(&full) {
            Ok(meta) if meta.len() <= MAX_FILE_BYTES => read_text_file(&full),
            _ => None,
        };
        items.push((rel, content));
    }
    Ok(build_graph(root.to_path_buf(), items, truncated))
}

/// Lee un archivo como UTF-8 si no contiene bytes NUL (`\0`), descartando binarios con
/// extensiones inusuales.
pub(super) fn read_text_file(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    if text.as_bytes().contains(&0) {
        return None;
    }
    Some(text)
}

/// Construye un `FileGraph` en memoria a partir de pares `(ruta_relativa, contenido)`.
/// Útil para pruebas unitarias sin tocar el disco.
#[cfg(test)]
pub(crate) fn build_from_sources(root: PathBuf, sources: &[(&str, &str)]) -> FileGraph {
    let mut items: Vec<(String, Option<String>)> = sources
        .iter()
        .map(|(path, content)| (normalize_raw_path(path), Some((*content).to_string())))
        .filter(|(path, _)| !path.is_empty())
        .collect();
    items.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    items.dedup_by(|a, b| a.0 == b.0);
    let truncated = items.len().saturating_sub(MAX_FILES);
    items.truncate(MAX_FILES);
    build_graph(root, items, truncated)
}

/// Descubre archivos válidos dentro de `root`: usa `git ls-files` si estamos en un repo Git, o
/// recorre el árbol con `std::fs::read_dir` omitiendo carpetas de artefactos/dependencias.
pub(super) fn collect_files(root: &Path) -> Result<(Vec<String>, usize), String> {
    let mut files = match git_ls_files(root) {
        Some(list) => list,
        None => walk_dir(root)?,
    };
    files.sort_unstable();
    files.dedup();
    let truncated = files.len().saturating_sub(MAX_FILES);
    files.truncate(MAX_FILES);
    Ok((files, truncated))
}

/// Lista archivos del repositorio respetando `.gitignore` (incluidos los nuevos sin commitear).
/// Devuelve `None` si `root` no pertenece a un repo Git o si `git` falla.
fn git_ls_files(root: &Path) -> Option<Vec<String>> {
    let args = [
        "-c",
        "core.quotepath=false",
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    let out = crate::git::command(root, &args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let mut files = Vec::new();
    for entry in out.stdout.split(|&b| b == 0) {
        if entry.is_empty() {
            continue;
        }
        let Ok(raw) = std::str::from_utf8(entry) else {
            continue;
        };
        let norm = normalize_raw_path(raw);
        if norm.is_empty() || !is_graphable_file(&norm) {
            continue;
        }
        // `ls-files --cached` puede incluir archivos borrados del disco sin commitear.
        if root.join(&norm).is_file() {
            files.push(norm);
        }
    }
    Some(files)
}

/// Recorrido recursivo de respaldo cuando la carpeta no es un repositorio Git.
fn walk_dir(root: &Path) -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(it) => it,
            Err(e) if dir == root => {
                return Err(format!("no pude leer {}: {e}", root.display()));
            }
            // Una subcarpeta sin permisos no debería abortar el análisis entero.
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if ft.is_dir() {
                if IGNORED_DIRS.contains(&name_str) {
                    continue;
                }
                let next_prefix = if prefix.is_empty() {
                    name_str.to_string()
                } else {
                    format!("{prefix}/{name_str}")
                };
                stack.push((entry.path(), next_prefix));
            } else if ft.is_file() {
                let rel = if prefix.is_empty() {
                    name_str.to_string()
                } else {
                    format!("{prefix}/{name_str}")
                };
                if is_graphable_file(&rel) {
                    files.push(rel);
                }
            }
        }
    }
    Ok(files)
}

/// Construye nodos, índices y aristas deduplicadas a partir de `(ruta, contenido_opcional)`.
fn build_graph(root: PathBuf, items: Vec<(String, Option<String>)>, truncated: usize) -> FileGraph {
    let mut nodes: Vec<FileNode> = items.iter().map(|(path, _)| make_node(path)).collect();
    let index = FileIndex::new(&nodes);

    let mut edge_set: HashSet<(usize, usize)> = HashSet::new();
    for (from, (_, content)) in items.iter().enumerate() {
        let Some(text) = content.as_deref() else {
            continue;
        };
        let mut targets = Vec::new();
        extract_links(from, &nodes[from], text, &index, &mut targets);
        for to in targets {
            if to != from {
                edge_set.insert((from, to));
            }
        }
    }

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

pub(super) fn make_node(path: &str) -> FileNode {
    let (folder, name) = match path.rsplit_once('/') {
        Some((f, n)) => (f.to_string(), n.to_string()),
        None => (String::new(), path.to_string()),
    };
    let ext = ext_lower(&name).unwrap_or_default();
    FileNode {
        path: path.to_string(),
        name,
        folder,
        ext,
        incoming: 0,
        outgoing: 0,
    }
}

/// Índice rápido para resolver rutas y nombres/stems únicos (estilo Obsidian).
pub(super) struct FileIndex {
    by_path: HashMap<String, usize>,
    /// Nombre de archivo en minúsculas -> `Some(idx)` si es único, `None` si hay colisión.
    by_name: HashMap<String, Option<usize>>,
    /// Stem en minúsculas (solo `.md`/`.mdx`) -> `Some(idx)` si es único.
    md_by_stem: HashMap<String, Option<usize>>,
    /// Stem en minúsculas (todos los archivos) -> `Some(idx)` si es único.
    by_stem: HashMap<String, Option<usize>>,
}

impl FileIndex {
    fn new(nodes: &[FileNode]) -> Self {
        let mut by_path = HashMap::with_capacity(nodes.len());
        let mut by_name: HashMap<String, Option<usize>> = HashMap::with_capacity(nodes.len());
        let mut md_by_stem: HashMap<String, Option<usize>> = HashMap::new();
        let mut by_stem: HashMap<String, Option<usize>> = HashMap::with_capacity(nodes.len());

        for (idx, node) in nodes.iter().enumerate() {
            by_path.insert(node.path.clone(), idx);
            insert_unique(&mut by_name, node.name.to_lowercase(), idx);
            let stem = file_stem(&node.name).to_lowercase();
            insert_unique(&mut by_stem, stem.clone(), idx);
            if matches!(node.ext.as_str(), "md" | "mdx") {
                insert_unique(&mut md_by_stem, stem, idx);
            }
        }

        Self {
            by_path,
            by_name,
            md_by_stem,
            by_stem,
        }
    }

    fn get(&self, path: &str) -> Option<usize> {
        self.by_path.get(path).copied()
    }

    fn unique_name(&self, name: &str) -> Option<usize> {
        self.by_name.get(&name.to_lowercase()).copied().flatten()
    }

    fn unique_md_stem(&self, stem: &str) -> Option<usize> {
        let key = stem.to_lowercase();
        self.md_by_stem
            .get(&key)
            .copied()
            .flatten()
            .or_else(|| self.by_stem.get(&key).copied().flatten())
    }
}

fn insert_unique(map: &mut HashMap<String, Option<usize>>, key: String, idx: usize) {
    map.entry(key)
        .and_modify(|slot| *slot = None)
        .or_insert(Some(idx));
}

pub(super) fn normalize_raw_path(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    let mut parts = Vec::new();
    for seg in replaced.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        parts.push(seg);
    }
    parts.join("/")
}

/// Resuelve `rel` respecto a `base_folder`, colapsando `.` y `..`. Devuelve `None` si escapa por
/// encima de la raíz.
fn resolve_rel_path(base_folder: &str, rel: &str) -> Option<String> {
    let cleaned = rel.replace('\\', "/");
    let mut stack: Vec<&str> = Vec::new();
    if !cleaned.starts_with('/') && !base_folder.is_empty() {
        for seg in base_folder.split('/') {
            if !seg.is_empty() {
                stack.push(seg);
            }
        }
    }
    for seg in cleaned.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop()?;
            }
            other => stack.push(other),
        }
    }
    if stack.is_empty() {
        None
    } else {
        Some(stack.join("/"))
    }
}

fn ext_lower(name: &str) -> Option<String> {
    let (_, ext) = name.rsplit_once('.')?;
    if ext.is_empty() {
        return None;
    }
    Some(ext.to_lowercase())
}

fn is_graphable_file(path: &str) -> bool {
    let name = path.rsplit_once('/').map_or(path, |(_, n)| n);
    if name.is_empty() {
        return false;
    }
    let lower_name = name.to_ascii_lowercase();
    if IGNORED_FILES.contains(&lower_name.as_str()) {
        return false;
    }
    if let Some(ext) = ext_lower(name)
        && IGNORED_EXTENSIONS.contains(&ext.as_str())
    {
        return false;
    }
    true
}

pub(super) fn file_stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

/// Despacha la extracción de vínculos según la extensión del archivo.
pub(super) fn extract_links(
    _from: usize,
    node: &FileNode,
    content: &str,
    index: &FileIndex,
    out: &mut Vec<usize>,
) {
    match node.ext.as_str() {
        "rs" => extract_rust(node, content, index, out),
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "vue" | "svelte" => {
            extract_js_ts(node, content, index, out);
        }
        "py" => extract_python(node, content, index, out),
        "c" | "h" | "cpp" | "cc" | "hpp" => extract_c_cpp(node, content, index, out),
        "css" | "scss" => extract_css_scss(node, content, index, out),
        "md" | "mdx" => extract_markdown(node, content, index, out),
        "sh" | "zsh" | "ps1" => extract_shell(node, content, index, out),
        "rb" => extract_ruby(node, content, index, out),
        "lua" => extract_lua(node, content, index, out),
        "php" => extract_php(node, content, index, out),
        _ => extract_generic(node, content, index, out),
    }
}

/// Quita comentarios de línea `//` fuera de comillas dobles o simples.
fn strip_slash_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                in_quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            in_quote = Some(b);
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

// ---------------------------------------------------------------------------
// Rust (.rs)
// ---------------------------------------------------------------------------

fn extract_rust(node: &FileNode, content: &str, index: &FileIndex, out: &mut Vec<usize>) {
    let mut pending_use = String::new();
    let mut in_use = false;

    for raw_line in content.lines() {
        let line = strip_slash_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        // Macros include! / include_str! / include_bytes! (con o sin `!`).
        extract_rust_includes(node, line, index, out);

        if in_use {
            pending_use.push(' ');
            pending_use.push_str(line);
            if let Some(semi) = pending_use.find(';') {
                let stmt = pending_use[..semi].trim().to_string();
                resolve_rust_use(node, &stmt, index, out);
                pending_use.clear();
                in_use = false;
            }
            continue;
        }

        let rest = strip_rust_visibility(line);

        // `mod nombre;` (descartando `mod tests { ... }` en línea).
        if let Some(after_mod) = rest.strip_prefix("mod ") {
            let trimmed = after_mod.trim_start();
            if let Some(semi) = trimmed.find(';') {
                let before_semi = trimmed[..semi].trim();
                if !before_semi.is_empty() && before_semi.bytes().all(is_ident_byte) {
                    resolve_rust_mod(node, before_semi, index, out);
                }
            }
            continue;
        }

        // `use crate::...` / `use super::...` / `use self::...` (incluso multilínea).
        if let Some(after_use) = rest.strip_prefix("use ") {
            if let Some(semi) = after_use.find(';') {
                resolve_rust_use(node, after_use[..semi].trim(), index, out);
            } else {
                pending_use.clear();
                pending_use.push_str(after_use.trim());
                in_use = true;
            }
        }
    }
}

fn strip_rust_visibility(line: &str) -> &str {
    let s = line.trim_start();
    let Some(after_pub) = s.strip_prefix("pub") else {
        return s;
    };
    if after_pub.starts_with(char::is_whitespace) {
        return after_pub.trim_start();
    }
    if let Some(inside) = after_pub.strip_prefix('(')
        && let Some(close) = inside.find(')')
    {
        return inside[close + 1..].trim_start();
    }
    s
}

fn resolve_rust_mod(node: &FileNode, name: &str, index: &FileIndex, out: &mut Vec<usize>) {
    let stem = file_stem(&node.name);
    let is_dir_root = matches!(stem, "main" | "lib" | "mod");
    let (direct, sub) = if node.folder.is_empty() {
        (
            [format!("{name}.rs"), format!("{name}/mod.rs")],
            [format!("{stem}/{name}.rs"), format!("{stem}/{name}/mod.rs")],
        )
    } else {
        let f = &node.folder;
        (
            [format!("{f}/{name}.rs"), format!("{f}/{name}/mod.rs")],
            [
                format!("{f}/{stem}/{name}.rs"),
                format!("{f}/{stem}/{name}/mod.rs"),
            ],
        )
    };
    // En Rust 2018, `mod foo;` dentro de `app.rs` apunta a `app/foo.rs`, no a un hermano `foo.rs`.
    let order = if is_dir_root {
        [&direct, &sub]
    } else {
        [&sub, &direct]
    };
    for group in order {
        for cand in group {
            if let Some(idx) = index.get(cand) {
                out.push(idx);
                return;
            }
        }
    }
}

fn resolve_rust_use(node: &FileNode, stmt: &str, index: &FileIndex, out: &mut Vec<usize>) {
    let mut expanded = Vec::new();
    expand_use_tree("", stmt, &mut expanded);
    for raw_path in expanded {
        let path = raw_path.trim().trim_start_matches("::");
        if path.starts_with("crate::")
            || path.starts_with("super::")
            || path.starts_with("self::")
            || path == "super"
        {
            resolve_rust_use_path(node, path, index, out);
        }
    }
}

/// Expande un árbol `use` de Rust (incluyendo grupos `{a, b}` y anidados) en rutas planas.
fn expand_use_tree(prefix: &str, tree: &str, out: &mut Vec<String>) {
    let tree = tree.trim().trim_end_matches(';').trim();
    if tree.is_empty() {
        return;
    }
    if let Some(open) = tree.find('{')
        && let Some(close) = find_matching_brace(tree, open)
    {
        let head = tree[..open].trim().trim_end_matches("::");
        let combined = join_rust_path(prefix, head);
        let inner = &tree[open + 1..close];
        for item in split_top_level(inner, ',') {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            if item == "self" || item.starts_with("self ") {
                if !combined.is_empty() {
                    out.push(combined.clone());
                }
            } else {
                expand_use_tree(&combined, item, out);
            }
        }
        return;
    }
    // Quita ` as alias` y `::*` al final.
    let no_alias = tree.split(" as ").next().unwrap_or(tree).trim();
    let clean = no_alias.trim_end_matches("::*").trim_end_matches("::");
    if clean == "self" {
        if !prefix.is_empty() {
            out.push(prefix.to_string());
        }
    } else if !clean.is_empty() && clean != "*" {
        out.push(join_rust_path(prefix, clean));
    }
}

fn join_rust_path(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_string(),
        (_, true) => a.to_string(),
        (false, false) => format!("{a}::{b}"),
    }
}

fn find_matching_brace(s: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, ch) in s[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level(s: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            c if c == sep && depth == 0 => {
                parts.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

/// Resuelve una ruta expandida (`crate::...`, `super::...`, `self::...`) recorriendo prefijos del
/// más largo al más corto hasta encontrar el `.rs` o `/mod.rs` correspondiente.
fn resolve_rust_use_path(node: &FileNode, path: &str, index: &FileIndex, out: &mut Vec<usize>) {
    let segs: Vec<&str> = path.split("::").filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return;
    }

    let crate_root = rust_crate_root(node, index);
    let mut base: Vec<String> = Vec::new();
    let rest: &[&str];

    match segs[0] {
        "crate" => {
            if !crate_root.is_empty() {
                base.extend(crate_root.split('/').map(String::from));
            }
            rest = &segs[1..];
        }
        "self" => {
            base = rust_module_segments(node);
            rest = &segs[1..];
        }
        "super" => {
            base = rust_module_segments(node);
            let mut idx = 0;
            while idx < segs.len() && segs[idx] == "super" {
                base.pop();
                idx += 1;
            }
            rest = &segs[idx..];
        }
        _ => return,
    }

    let mut full = base;
    for seg in rest {
        full.push((*seg).to_string());
    }

    // Recorre prefijos de más específico a menos específico para encontrar el archivo de módulo.
    for len in (1..=full.len()).rev() {
        let prefix = full[..len].join("/");
        let as_file = format!("{prefix}.rs");
        if let Some(idx) = index.get(&as_file) {
            out.push(idx);
            return;
        }
        let as_mod = format!("{prefix}/mod.rs");
        if let Some(idx) = index.get(&as_mod) {
            out.push(idx);
            return;
        }
    }

    // Si apuntaba a un ítem de la raíz del crate (ej. `crate::Error`), probar `lib.rs` / `main.rs`.
    let root_candidates = if crate_root.is_empty() {
        vec!["lib.rs".to_string(), "main.rs".to_string()]
    } else {
        vec![
            format!("{crate_root}/lib.rs"),
            format!("{crate_root}/main.rs"),
        ]
    };
    for cand in root_candidates {
        if let Some(idx) = index.get(&cand) {
            out.push(idx);
            return;
        }
    }
}

/// Raíz lógica del crate para `node` (ej. `"src"` o `"crates/foo/src"`).
fn rust_crate_root(node: &FileNode, index: &FileIndex) -> String {
    let mut cur = node.folder.as_str();
    loop {
        let lib = if cur.is_empty() {
            "lib.rs".to_string()
        } else {
            format!("{cur}/lib.rs")
        };
        let main = if cur.is_empty() {
            "main.rs".to_string()
        } else {
            format!("{cur}/main.rs")
        };
        if index.get(&lib).is_some() || index.get(&main).is_some() {
            return cur.to_string();
        }
        match cur.rsplit_once('/') {
            Some((parent, _)) => cur = parent,
            None => break,
        }
    }
    if node.path.starts_with("src/") {
        "src".to_string()
    } else {
        String::new()
    }
}

/// Segmentos de ruta del módulo al que pertenece `node`:
/// - `src/main.rs` / `src/lib.rs` -> `["src"]`
/// - `src/app/orchestrate/mod.rs` -> `["src", "app", "orchestrate"]`
/// - `src/app/graph.rs` -> `["src", "app", "graph"]`
fn rust_module_segments(node: &FileNode) -> Vec<String> {
    let mut segs: Vec<String> = if node.folder.is_empty() {
        Vec::new()
    } else {
        node.folder.split('/').map(String::from).collect()
    };
    let stem = file_stem(&node.name);
    if !matches!(stem, "main" | "lib" | "mod") {
        segs.push(stem.to_string());
    }
    segs
}

fn extract_rust_includes(node: &FileNode, line: &str, index: &FileIndex, out: &mut Vec<usize>) {
    const MACROS: &[&str] = &[
        "include_str!",
        "include_bytes!",
        "include!",
        "include_str",
        "include_bytes",
        "include",
    ];
    for mac in MACROS {
        let mut search = line;
        while let Some(pos) = search.find(mac) {
            // Verifica límite de palabra a la izquierda para no enganchar `my_include!`.
            let left_ok = pos == 0 || !is_ident_byte(search.as_bytes()[pos - 1]);
            let after = &search[pos + mac.len()..];
            if left_ok
                && let Some(inside) = after.trim_start().strip_prefix('(')
                && let Some(lit) = extract_quoted_start(inside.trim_start())
                && let Some(rel) = resolve_rel_path(&node.folder, lit)
                && let Some(idx) = index.get(&rel)
            {
                out.push(idx);
            }
            search = after;
        }
    }
}

// ---------------------------------------------------------------------------
// JS / TS / Vue / Svelte
// ---------------------------------------------------------------------------

fn extract_js_ts(node: &FileNode, content: &str, index: &FileIndex, out: &mut Vec<usize>) {
    for raw_line in content.lines() {
        let line = strip_slash_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        // `import '...'` / `import "..."`
        if let Some(after) = line.strip_prefix("import")
            && after.starts_with(char::is_whitespace)
            && let Some(spec) = extract_quoted_start(after.trim_start())
        {
            resolve_js_specifier(node, spec, index, out);
        }

        // `... from '...'` / `} from "..."` (cubre import y export, incluso multilínea).
        let mut search = line;
        while let Some(pos) = search.find("from") {
            let left_ok = pos == 0
                || matches!(
                    search.as_bytes()[pos - 1],
                    b' ' | b'\t' | b'}' | b'*' | b'\'' | b'"'
                );
            let after = &search[pos + 4..];
            if left_ok
                && (after.starts_with(char::is_whitespace) || after.starts_with(['\'', '"']))
                && let Some(spec) = extract_quoted_start(after.trim_start())
            {
                resolve_js_specifier(node, spec, index, out);
            }
            search = after;
        }

        // `require('...')` e `import('...')`
        for call in ["require(", "import("] {
            let mut s = line;
            while let Some(pos) = s.find(call) {
                let left_ok = pos == 0 || !is_ident_byte(s.as_bytes()[pos - 1]);
                let after = &s[pos + call.len()..];
                if left_ok && let Some(spec) = extract_quoted_start(after.trim_start()) {
                    resolve_js_specifier(node, spec, index, out);
                }
                s = after;
            }
        }
    }
}

fn resolve_js_specifier(node: &FileNode, spec: &str, index: &FileIndex, out: &mut Vec<usize>) {
    if !spec.starts_with("./") && !spec.starts_with("../") && spec != "." && spec != ".." {
        return;
    }
    let clean = spec.split(['?', '#']).next().unwrap_or(spec);
    let Some(base) = resolve_rel_path(&node.folder, clean) else {
        // Si `.` o `..` apunta justo a la raíz del proyecto, probar `index.<ext>`.
        if clean == "." || clean == "./" || clean == ".." || clean == "../" {
            for ext in JS_RESOLVE_EXTS {
                if let Some(idx) = index.get(&format!("index.{ext}")) {
                    out.push(idx);
                    return;
                }
            }
        }
        return;
    };

    if let Some(idx) = index.get(&base) {
        out.push(idx);
        return;
    }

    // En TS ESM es común importar `./foo.js` cuando en disco existe `foo.ts` o `foo.tsx`.
    if let Some(stem_path) = base
        .strip_suffix(".js")
        .or_else(|| base.strip_suffix(".mjs"))
        .or_else(|| base.strip_suffix(".cjs"))
    {
        for ts_ext in ["ts", "tsx"] {
            if let Some(idx) = index.get(&format!("{stem_path}.{ts_ext}")) {
                out.push(idx);
                return;
            }
        }
    }

    for ext in JS_RESOLVE_EXTS {
        if let Some(idx) = index.get(&format!("{base}.{ext}")) {
            out.push(idx);
            return;
        }
    }
    for ext in JS_RESOLVE_EXTS {
        if let Some(idx) = index.get(&format!("{base}/index.{ext}")) {
            out.push(idx);
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// Python (.py)
// ---------------------------------------------------------------------------

fn extract_python(node: &FileNode, content: &str, index: &FileIndex, out: &mut Vec<usize>) {
    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }

        if let Some(after_from) = line.strip_prefix("from ") {
            let Some((module_part, imports_part)) = after_from.split_once(" import ") else {
                continue;
            };
            let module_part = module_part.trim();
            let imported_names: Vec<&str> = imports_part
                .trim()
                .trim_matches(['(', ')'])
                .split(',')
                .filter_map(|part| part.split_whitespace().next())
                .filter(|n| !n.is_empty() && *n != "*")
                .collect();

            let dots = module_part.bytes().take_while(|&b| b == b'.').count();
            let mod_rest = &module_part[dots..];

            if dots > 0 {
                // `from .pkg import x` o `from ..pkg import y` o `from . import mod`
                let Some(base) = parent_levels(&node.folder, dots - 1) else {
                    continue;
                };
                if !mod_rest.is_empty() {
                    let mod_path = join_folder(&base, &mod_rest.replace('.', "/"));
                    resolve_python_module(&mod_path, index, out);
                    for name in &imported_names {
                        let sub = join_folder(&mod_path, name);
                        resolve_python_module(&sub, index, out);
                    }
                } else {
                    for name in &imported_names {
                        let sub = join_folder(&base, name);
                        resolve_python_module(&sub, index, out);
                    }
                }
            } else if !mod_rest.is_empty() {
                let rel = mod_rest.replace('.', "/");
                let mut found = resolve_python_module(&rel, index, out);
                for name in &imported_names {
                    let sub = format!("{rel}/{name}");
                    found |= resolve_python_module(&sub, index, out);
                }
                if !found && !node.folder.is_empty() {
                    let local = join_folder(&node.folder, &rel);
                    resolve_python_module(&local, index, out);
                }
            }
        } else if let Some(after_import) = line.strip_prefix("import ") {
            for item in after_import.split(',') {
                let Some(mod_name) = item.split_whitespace().next() else {
                    continue;
                };
                if mod_name.is_empty() {
                    continue;
                }
                let rel = mod_name.replace('.', "/");
                if !resolve_python_module(&rel, index, out) && !node.folder.is_empty() {
                    let local = join_folder(&node.folder, &rel);
                    resolve_python_module(&local, index, out);
                }
            }
        }
    }
}

fn resolve_python_module(mod_path: &str, index: &FileIndex, out: &mut Vec<usize>) -> bool {
    if let Some(idx) = index.get(&format!("{mod_path}.py")) {
        out.push(idx);
        return true;
    }
    if let Some(idx) = index.get(&format!("{mod_path}/__init__.py")) {
        out.push(idx);
        return true;
    }
    false
}

fn parent_levels(folder: &str, up: usize) -> Option<String> {
    let mut segs: Vec<&str> = if folder.is_empty() {
        Vec::new()
    } else {
        folder.split('/').collect()
    };
    for _ in 0..up {
        segs.pop()?;
    }
    Some(segs.join("/"))
}

fn join_folder(base: &str, child: &str) -> String {
    match (base.is_empty(), child.is_empty()) {
        (true, _) => child.to_string(),
        (_, true) => base.to_string(),
        (false, false) => format!("{base}/{child}"),
    }
}

// ---------------------------------------------------------------------------
// C / C++ (.c, .h, .cpp, .cc, .hpp)
// ---------------------------------------------------------------------------

fn extract_c_cpp(node: &FileNode, content: &str, index: &FileIndex, out: &mut Vec<usize>) {
    for raw_line in content.lines() {
        let line = strip_slash_comment(raw_line).trim();
        let Some(after_hash) = line.strip_prefix('#') else {
            continue;
        };
        let Some(after_inc) = after_hash.trim_start().strip_prefix("include") else {
            continue;
        };
        let rest = after_inc.trim_start();
        let target = if let Some(q) = extract_quoted_start(rest) {
            Some(q)
        } else if let Some(inner) = rest.strip_prefix('<') {
            inner.find('>').map(|end| &inner[..end])
        } else {
            None
        };
        let Some(target) = target else {
            continue;
        };
        if target.is_empty() {
            continue;
        }
        // Prueba relativo al archivo, a la raíz, bajo `include/` y bajo `src/`.
        for base in [node.folder.as_str(), "", "include", "src"] {
            if let Some(cand) = resolve_rel_path(base, target)
                && let Some(idx) = index.get(&cand)
            {
                out.push(idx);
                break;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// CSS / SCSS (.css, .scss)
// ---------------------------------------------------------------------------

fn extract_css_scss(node: &FileNode, content: &str, index: &FileIndex, out: &mut Vec<usize>) {
    for raw_line in content.lines() {
        let line = strip_slash_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        let after = line
            .strip_prefix("@import")
            .or_else(|| line.strip_prefix("@use"))
            .or_else(|| line.strip_prefix("@forward"));
        let Some(after) = after else {
            continue;
        };
        if !after.starts_with(char::is_whitespace) {
            continue;
        }
        let rest = after.trim_start();
        let spec = if let Some(u) = rest.strip_prefix("url(") {
            extract_quoted_start(u.trim_start())
        } else {
            extract_quoted_start(rest)
        };
        let Some(spec) = spec else {
            continue;
        };
        if spec.is_empty() || is_external_url(spec) {
            continue;
        }
        resolve_css_target(node, spec, index, out);
    }
}

fn resolve_css_target(node: &FileNode, spec: &str, index: &FileIndex, out: &mut Vec<usize>) {
    let Some(base) = resolve_rel_path(&node.folder, spec) else {
        return;
    };
    let (dir, name) = match base.rsplit_once('/') {
        Some((d, n)) => (d, n),
        None => ("", base.as_str()),
    };
    let partial = join_folder(dir, &format!("_{name}"));

    let candidates = [
        base.clone(),
        format!("{base}.scss"),
        format!("{base}.css"),
        partial.clone(),
        format!("{partial}.scss"),
        format!("{partial}.css"),
        format!("{base}/index.scss"),
        format!("{base}/_index.scss"),
        format!("{base}/index.css"),
    ];
    for cand in candidates {
        if let Some(idx) = index.get(&cand) {
            out.push(idx);
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// Markdown (.md, .mdx)
// ---------------------------------------------------------------------------

fn extract_markdown(node: &FileNode, content: &str, index: &FileIndex, out: &mut Vec<usize>) {
    let mut in_fence = false;
    for line in content.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }

        // Wikilinks estilo Obsidian: `[[nota]]`, `[[carpeta/nota|alias]]`, `[[nota#título]]`
        let mut s = line;
        while let Some(start) = s.find("[[") {
            let after = &s[start + 2..];
            let Some(end) = after.find("]]") else {
                break;
            };
            let raw = &after[..end];
            let target = raw
                .split('|')
                .next()
                .unwrap_or(raw)
                .split('#')
                .next()
                .unwrap_or("")
                .trim();
            if !target.is_empty() {
                resolve_wikilink(node, target, index, out);
            }
            s = &after[end + 2..];
        }

        // Enlaces Markdown estándar: `[texto](ruta)`
        let mut s = line;
        while let Some(mid) = s.find("](") {
            let after = &s[mid + 2..];
            let Some(end) = after.find(')') else {
                break;
            };
            let raw = after[..end].trim();
            let raw = raw
                .strip_prefix('<')
                .and_then(|x| x.strip_suffix('>'))
                .unwrap_or(raw);
            // Recorta un posible título tras espacio (`ruta.md "título"`) y el fragmento `#...`.
            let without_title = raw.split_whitespace().next().unwrap_or("");
            let target = without_title.split('#').next().unwrap_or("").trim();
            if !target.is_empty() && !is_external_url(target) {
                resolve_markdown_link(node, target, index, out);
            }
            s = &after[end + 1..];
        }
    }
}

fn resolve_wikilink(node: &FileNode, target: &str, index: &FileIndex, out: &mut Vec<usize>) {
    // 1. Ruta relativa a la carpeta actual o a la raíz (exacta o con `.md`/`.mdx`).
    for base in [node.folder.as_str(), ""] {
        if let Some(rel) = resolve_rel_path(base, target) {
            for cand in [rel.clone(), format!("{rel}.md"), format!("{rel}.mdx")] {
                if let Some(idx) = index.get(&cand) {
                    out.push(idx);
                    return;
                }
            }
        }
    }

    // 2. Coincidencia única por nombre completo o por stem en el proyecto.
    if !target.contains('/') && !target.contains('\\') {
        if let Some(idx) = index.unique_name(target) {
            out.push(idx);
            return;
        }
        if let Some(idx) = index.unique_md_stem(target) {
            out.push(idx);
        }
    }
}

fn resolve_markdown_link(node: &FileNode, target: &str, index: &FileIndex, out: &mut Vec<usize>) {
    let base = if target.starts_with('/') {
        ""
    } else {
        node.folder.as_str()
    };
    let Some(rel) = resolve_rel_path(base, target) else {
        return;
    };
    for cand in [rel.clone(), format!("{rel}.md"), format!("{rel}.mdx")] {
        if let Some(idx) = index.get(&cand) {
            out.push(idx);
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// Scripts y otros (.sh, .zsh, .ps1, .rb, .lua, .php)
// ---------------------------------------------------------------------------

fn extract_shell(node: &FileNode, content: &str, index: &FileIndex, out: &mut Vec<usize>) {
    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        let rest = line
            .strip_prefix("source ")
            .or_else(|| line.strip_prefix(". "));
        let Some(rest) = rest else {
            continue;
        };
        let rest = rest.trim_start();
        let target = extract_quoted_start(rest)
            .or_else(|| rest.split_whitespace().next())
            .unwrap_or("");
        let target = target
            .strip_prefix("$PSScriptRoot/")
            .or_else(|| target.strip_prefix("$PSScriptRoot\\"))
            .or_else(|| target.strip_prefix("${PSScriptRoot}/"))
            .or_else(|| target.strip_prefix("${PSScriptRoot}\\"))
            .unwrap_or(target);
        if target.is_empty() {
            continue;
        }
        for base in [node.folder.as_str(), ""] {
            if let Some(cand) = resolve_rel_path(base, target)
                && let Some(idx) = index.get(&cand)
            {
                out.push(idx);
                break;
            }
        }
    }
}

fn extract_ruby(node: &FileNode, content: &str, index: &FileIndex, out: &mut Vec<usize>) {
    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if let Some(after) = line.strip_prefix("require_relative")
            && let Some(spec) = extract_call_arg(after)
        {
            resolve_with_ext(node.folder.as_str(), spec, "rb", index, out);
        } else if let Some(after) = line.strip_prefix("require")
            && let Some(spec) = extract_call_arg(after)
        {
            for base in [node.folder.as_str(), "", "lib"] {
                if resolve_with_ext(base, spec, "rb", index, out) {
                    break;
                }
            }
        }
    }
}

fn extract_lua(node: &FileNode, content: &str, index: &FileIndex, out: &mut Vec<usize>) {
    for raw_line in content.lines() {
        let line = raw_line.split("--").next().unwrap_or("").trim();
        let mut s = line;
        while let Some(pos) = s.find("require") {
            let left_ok = pos == 0 || !is_ident_byte(s.as_bytes()[pos - 1]);
            let after = &s[pos + 7..];
            if left_ok && let Some(spec) = extract_call_arg(after) {
                let rel = spec.replace('.', "/");
                'bases: for base in [node.folder.as_str(), ""] {
                    if let Some(path) = resolve_rel_path(base, &rel) {
                        for cand in [
                            path.clone(),
                            format!("{path}.lua"),
                            format!("{path}/init.lua"),
                        ] {
                            if let Some(idx) = index.get(&cand) {
                                out.push(idx);
                                break 'bases;
                            }
                        }
                    }
                }
            }
            s = after;
        }
    }
}

fn extract_php(node: &FileNode, content: &str, index: &FileIndex, out: &mut Vec<usize>) {
    const KEYWORDS: &[&str] = &["require_once", "include_once", "require", "include"];
    for raw_line in content.lines() {
        let line = strip_slash_comment(raw_line)
            .split('#')
            .next()
            .unwrap_or("")
            .trim();
        for kw in KEYWORDS {
            if let Some(after) = line.strip_prefix(kw)
                && let Some(spec) = extract_call_arg(after)
            {
                for base in [node.folder.as_str(), ""] {
                    if let Some(cand) = resolve_rel_path(base, spec)
                        && let Some(idx) = index.get(&cand)
                    {
                        out.push(idx);
                        break;
                    }
                }
                break;
            }
        }
    }
}

fn resolve_with_ext(
    base: &str,
    spec: &str,
    ext: &str,
    index: &FileIndex,
    out: &mut Vec<usize>,
) -> bool {
    let Some(rel) = resolve_rel_path(base, spec) else {
        return false;
    };
    for cand in [rel.clone(), format!("{rel}.{ext}")] {
        if let Some(idx) = index.get(&cand) {
            out.push(idx);
            return true;
        }
    }
    false
}

/// Extrae una cadena entre comillas simples o dobles justo al inicio de `s`.
fn extract_quoted_start(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    let quote = *bytes.first()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let rest = &s[1..];
    let end = rest.find(quote as char)?;
    Some(&rest[..end])
}

/// Extrae el argumento entre comillas tras un keyword como `require '...'` o `require('...')`.
fn extract_call_arg(after_kw: &str) -> Option<&str> {
    let rest = after_kw.trim_start();
    if let Some(inside) = rest.strip_prefix('(') {
        extract_quoted_start(inside.trim_start())
    } else if after_kw.starts_with(char::is_whitespace) {
        extract_quoted_start(rest)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Extractor genérico (fallback para lenguajes y formatos sin extractor propio)
// ---------------------------------------------------------------------------

/// Palabras clave habituales para sentencias de importación o herencia sin comillas.
const GENERIC_IMPORT_KEYWORDS: &[&str] = &[
    "import", "from", "use", "using", "include", "extends", "require",
];

/// Prefijos virtuales comunes (Godot, Dart/Flutter, bundlers, URIs locales) que se quitan antes
/// de resolver la ruta contra el proyecto.
const GENERIC_VIRTUAL_PREFIXES: &[&str] =
    &["res://", "user://", "file://", "package:", "@/", "~/", "$/"];

fn extract_generic(node: &FileNode, content: &str, index: &FileIndex, out: &mut Vec<usize>) {
    for raw_line in content.lines() {
        let line = strip_line_comments(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        // Paso A: rutas entre comillas ("..." / '...').
        for lit in extract_quoted_literals(line) {
            if !looks_like_quoted_path(lit) {
                continue;
            }
            let rel = normalize_generic_path(lit);
            if rel.is_empty() {
                continue;
            }
            resolve_generic_candidate(node, rel, index, out);
        }

        // Paso B: sentencias de importación/herencia sin comillas (Java, C#, Kotlin, GDScript…).
        for kw in GENERIC_IMPORT_KEYWORDS {
            let Some(after) = line.strip_prefix(kw) else {
                continue;
            };
            if !after.starts_with(char::is_whitespace) {
                continue;
            }
            let mut rest = after.trim_start();
            if rest.starts_with(['"', '\'']) {
                break;
            }
            if let Some(after_static) = rest.strip_prefix("static")
                && after_static.starts_with(char::is_whitespace)
            {
                rest = after_static.trim_start();
            }
            let Some(raw_tok) = rest.split_whitespace().next() else {
                break;
            };
            let tok = raw_tok.trim_end_matches([';', ',', '{', '}', '(', ')', '*', '.', ':']);
            if tok.is_empty()
                || !tok.bytes().all(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
                })
            {
                break;
            }
            let rel = tok.replace("::", "/").replace('.', "/");
            if !resolve_generic_in_ancestors(node, &rel, index, out)
                && let Some((parent, _)) = rel.rsplit_once('/')
            {
                resolve_generic_in_ancestors(node, parent, index, out);
            }
            break;
        }
    }
}

/// Quita comentarios de línea (`//` y `#`) fuera de comillas dobles o simples.
fn strip_line_comments(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                in_quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            in_quote = Some(b);
        } else if b == b'#' || (b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/') {
            return &line[..i];
        }
        i += 1;
    }
    line
}

/// Extrae todos los literales entre comillas dobles o simples de una línea.
fn extract_quoted_literals(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let quote = b;
            let start = i + 1;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    out.push(&line[start..i]);
                    break;
                }
                i += 1;
            }
        }
        i += 1;
    }
    out
}

fn looks_like_quoted_path(s: &str) -> bool {
    if s.is_empty() || s.len() > 260 || is_external_url(s) {
        return false;
    }
    if s.contains(['\n', '\r', '\t']) || matches!(s, "." | "..") {
        return false;
    }
    s.contains(['/', '\\', '.'])
}

fn normalize_generic_path(s: &str) -> &str {
    let without_query = s.split(['?', '#']).next().unwrap_or("").trim();
    let mut rest = without_query;
    for prefix in GENERIC_VIRTUAL_PREFIXES {
        if rest.len() >= prefix.len()
            && rest.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
        {
            rest = &rest[prefix.len()..];
            break;
        }
    }
    rest.trim_start_matches('/')
}

/// Devuelve la carpeta actual y todos sus ancestros hasta la raíz `""`.
fn ancestor_folders(folder: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut cur = folder;
    loop {
        out.push(cur);
        if cur.is_empty() {
            break;
        }
        match cur.rsplit_once('/') {
            Some((parent, _)) => cur = parent,
            None => cur = "",
        }
    }
    out
}

fn resolve_generic_candidate(
    node: &FileNode,
    rel: &str,
    index: &FileIndex,
    out: &mut Vec<usize>,
) -> bool {
    if resolve_generic_in_ancestors(node, rel, index, out) {
        return true;
    }
    // Si aún no coincide y tiene al menos dos segmentos (ej. `package:mi_app/modelos/usuario.dart`),
    // prueba quitando el primer segmento bajo los ancestros y `src/`/`lib/`.
    if let Some((_, tail)) = rel.split_once('/')
        && !tail.is_empty()
    {
        return resolve_generic_in_ancestors(node, tail, index, out);
    }
    false
}

fn resolve_generic_in_ancestors(
    node: &FileNode,
    rel: &str,
    index: &FileIndex,
    out: &mut Vec<usize>,
) -> bool {
    let ancestors = ancestor_folders(&node.folder);
    for &base in &ancestors {
        if try_resolve_generic_path(base, rel, &node.ext, index, out) {
            return true;
        }
    }
    for &base in &ancestors {
        for sub in ["src", "lib"] {
            let dir = join_folder(base, sub);
            if try_resolve_generic_path(&dir, rel, &node.ext, index, out) {
                return true;
            }
        }
    }
    false
}

fn try_resolve_generic_path(
    base: &str,
    rel: &str,
    node_ext: &str,
    index: &FileIndex,
    out: &mut Vec<usize>,
) -> bool {
    let Some(cand) = resolve_rel_path(base, rel) else {
        return false;
    };
    if let Some(idx) = index.get(&cand) {
        out.push(idx);
        return true;
    }
    let name = cand.rsplit_once('/').map_or(cand.as_str(), |(_, n)| n);
    if ext_lower(name).is_none()
        && !node_ext.is_empty()
        && let Some(idx) = index.get(&format!("{cand}.{node_ext}"))
    {
        out.push(idx);
        return true;
    }
    false
}

fn is_external_url(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || lower.starts_with("data:")
        || lower.starts_with("ws://")
        || lower.starts_with("wss://")
        || lower.starts_with("ftp://")
        || lower.starts_with('#')
        || lower.starts_with("//")
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn node<'a>(graph: &'a FileGraph, path: &str) -> &'a FileNode {
        graph
            .nodes
            .iter()
            .find(|n| n.path == path)
            .unwrap_or_else(|| panic!("falta nodo {path}"))
    }

    #[test]
    fn rust_mods_uses_groups_and_includes() {
        let graph = build_from_sources(
            PathBuf::from("repo"),
            &[
                (
                    "src/main.rs",
                    "mod app;\nmod colors;\nuse crate::app::{graph, chrome::Icon};\n",
                ),
                (
                    "src/app.rs",
                    "pub mod graph;\npub(crate) mod chrome;\n// mod ignorado;\n",
                ),
                (
                    "src/app/graph.rs",
                    "use super::chrome;\nuse super::super::colors::Theme;\nconst PS1: &str = include_str!(\"../shell.ps1\");\n",
                ),
                ("src/app/chrome/mod.rs", "pub struct Icon;\n"),
                ("src/colors.rs", "pub struct Theme;\n"),
                ("src/shell.ps1", "Write-Output 'ok'\n"),
            ],
        );

        let pairs = edge_pairs(&graph);
        assert!(pairs.contains(&("src/main.rs", "src/app.rs")));
        assert!(pairs.contains(&("src/main.rs", "src/colors.rs")));
        assert!(pairs.contains(&("src/main.rs", "src/app/graph.rs")));
        assert!(pairs.contains(&("src/main.rs", "src/app/chrome/mod.rs")));
        assert!(pairs.contains(&("src/app.rs", "src/app/graph.rs")));
        assert!(pairs.contains(&("src/app.rs", "src/app/chrome/mod.rs")));
        assert!(pairs.contains(&("src/app/graph.rs", "src/app/chrome/mod.rs")));
        assert!(pairs.contains(&("src/app/graph.rs", "src/colors.rs")));
        assert!(pairs.contains(&("src/app/graph.rs", "src/shell.ps1")));
    }

    #[test]
    fn js_ts_imports_exports_require_and_index() {
        let graph = build_from_sources(
            PathBuf::from("web"),
            &[
                (
                    "src/index.ts",
                    "import { foo } from './utils';\nexport { bar } from './components';\nconst cfg = require('./config');\nimport 'react';\n",
                ),
                ("src/utils.ts", "export const foo = 1;\n"),
                (
                    "src/components/index.ts",
                    "import './style.css';\nexport const bar = 2;\n",
                ),
                ("src/components/style.css", "body { color: red; }\n"),
                ("src/config.js", "module.exports = {};\n"),
            ],
        );

        let pairs = edge_pairs(&graph);
        assert!(pairs.contains(&("src/index.ts", "src/utils.ts")));
        assert!(pairs.contains(&("src/index.ts", "src/components/index.ts")));
        assert!(pairs.contains(&("src/index.ts", "src/config.js")));
        assert!(pairs.contains(&("src/components/index.ts", "src/components/style.css")));
        assert_eq!(pairs.len(), 4);
    }

    #[test]
    fn python_imports_and_relative_packages() {
        let graph = build_from_sources(
            PathBuf::from("pyapp"),
            &[
                ("pkg/__init__.py", ""),
                ("pkg/core.py", "VALUE = 1\n"),
                ("pkg/sub/__init__.py", ""),
                (
                    "pkg/sub/worker.py",
                    "from . import helper\nfrom ..core import VALUE\nimport pkg.utils\n# import pkg.fake\n",
                ),
                ("pkg/sub/helper.py", "def run(): pass\n"),
                ("pkg/utils.py", "def fmt(): pass\n"),
            ],
        );

        let pairs = edge_pairs(&graph);
        assert!(pairs.contains(&("pkg/sub/worker.py", "pkg/sub/helper.py")));
        assert!(pairs.contains(&("pkg/sub/worker.py", "pkg/core.py")));
        assert!(pairs.contains(&("pkg/sub/worker.py", "pkg/utils.py")));
        assert_eq!(pairs.len(), 3);
    }

    #[test]
    fn c_cpp_and_css_scss_links() {
        let graph = build_from_sources(
            PathBuf::from("native"),
            &[
                (
                    "src/main.c",
                    "#include \"local.h\"\n#include \"public.h\"\n// #include \"ignored.h\"\n",
                ),
                ("src/local.h", "void a(void);\n"),
                ("include/public.h", "void b(void);\n"),
                (
                    "styles/main.scss",
                    "@use 'variables';\n@import './reset';\n@import 'https://cdn.example/a.css';\n",
                ),
                ("styles/_variables.scss", "$fg: #fff;\n"),
                ("styles/reset.css", "* { margin: 0; }\n"),
            ],
        );

        let pairs = edge_pairs(&graph);
        assert!(pairs.contains(&("src/main.c", "src/local.h")));
        assert!(pairs.contains(&("src/main.c", "include/public.h")));
        assert!(pairs.contains(&("styles/main.scss", "styles/_variables.scss")));
        assert!(pairs.contains(&("styles/main.scss", "styles/reset.css")));
        assert_eq!(pairs.len(), 4);
    }

    #[test]
    fn markdown_wikilinks_and_standard_links() {
        let graph = build_from_sources(
            PathBuf::from("vault"),
            &[
                (
                    "README.md",
                    "Ver [[guia]], [[arquitectura|Arq]], [[notas/ideas#futuro]] y [Cambios](docs/changelog.md#v1).\nIgnora [Web](https://example.com) y [Mail](mailto:a@b.c) y [Ancla](#top).\n",
                ),
                ("docs/guia.md", "# Guía\n"),
                ("docs/arquitectura.md", "# Arquitectura\n"),
                ("notas/ideas.md", "# Ideas\n"),
                ("docs/changelog.md", "# Cambios\n"),
            ],
        );

        let pairs = edge_pairs(&graph);
        assert!(pairs.contains(&("README.md", "docs/guia.md")));
        assert!(pairs.contains(&("README.md", "docs/arquitectura.md")));
        assert!(pairs.contains(&("README.md", "notas/ideas.md")));
        assert!(pairs.contains(&("README.md", "docs/changelog.md")));
        assert_eq!(pairs.len(), 4);
    }

    #[test]
    fn deduplicates_edges_drops_self_loops_and_counts_degrees() {
        let graph = build_from_sources(
            PathBuf::from("dup"),
            &[
                ("a.md", "[[a]] [[b]] [[b|otra]] [B](b.md)\n"),
                ("b.md", "[[c]]\n"),
                ("c.md", "[[b]]\n"),
            ],
        );

        assert_eq!(graph.edges.len(), 3); // a->b, b->c, c->b (sin a->a ni duplicados)
        let a = node(&graph, "a.md");
        let b = node(&graph, "b.md");
        let c = node(&graph, "c.md");
        assert_eq!((a.incoming, a.outgoing, a.degree()), (0, 1, 1));
        assert_eq!((b.incoming, b.outgoing, b.degree()), (2, 1, 3));
        assert_eq!((c.incoming, c.outgoing, c.degree()), (1, 1, 2));
    }

    #[test]
    fn node_radius_is_monotonic_and_bounded() {
        let mut prev = node_radius(0);
        assert!((prev - MIN_RADIUS).abs() < f32::EPSILON);
        for d in [1, 2, 5, 10, 25, 50, 100, 1000] {
            let r = node_radius(d);
            assert!(r >= prev, "radio bajó en grado {d}: {r} < {prev}");
            assert!((MIN_RADIUS..=MAX_RADIUS).contains(&r));
            prev = r;
        }
        assert!((node_radius(1000) - MAX_RADIUS).abs() < f32::EPSILON);
    }

    #[test]
    fn load_scans_temp_tree_and_ignores_artifact_dirs() {
        let dir =
            std::env::temp_dir().join(format!("orion-file-graph-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("node_modules/pkg")).unwrap();
        std::fs::create_dir_all(dir.join("target/debug")).unwrap();
        std::fs::create_dir_all(dir.join(".orion/worktrees/w1")).unwrap();

        std::fs::write(dir.join("src/main.rs"), "mod helper;\n").unwrap();
        std::fs::write(dir.join("src/helper.rs"), "pub fn hi() {}\n").unwrap();
        std::fs::write(dir.join("node_modules/pkg/index.js"), "export {};\n").unwrap();
        std::fs::write(dir.join("target/debug/gen.rs"), "fn x() {}\n").unwrap();
        std::fs::write(dir.join(".orion/worktrees/w1/a.rs"), "fn y() {}\n").unwrap();
        std::fs::write(dir.join("README.md"), "[main](src/main.rs)\n").unwrap();

        let graph = load(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        let paths: Vec<&str> = graph.nodes.iter().map(|n| n.path.as_str()).collect();
        assert_eq!(paths, vec!["README.md", "src/helper.rs", "src/main.rs"]);
        assert_eq!(graph.truncated, 0);

        let pairs = edge_pairs(&graph);
        assert!(pairs.contains(&("README.md", "src/main.rs")));
        assert!(pairs.contains(&("src/main.rs", "src/helper.rs")));
        assert_eq!(pairs.len(), 2);
    }

    #[test]
    fn rust_mod_prefers_submodule_folder_over_sibling() {
        let graph = build_from_sources(
            PathBuf::from("repo"),
            &[
                ("src\\main.rs", "mod app;\nmod graph;\n"),
                ("src\\app.rs", "mod graph;\n"),
                ("src\\graph.rs", ""),
                ("src\\app\\graph.rs", ""),
            ],
        );

        let pairs = edge_pairs(&graph);
        assert!(pairs.contains(&("src/main.rs", "src/app.rs")));
        assert!(pairs.contains(&("src/main.rs", "src/graph.rs")));
        assert!(pairs.contains(&("src/app.rs", "src/app/graph.rs")));
        assert!(!pairs.contains(&("src/app.rs", "src/graph.rs")));
    }

    #[test]
    fn js_ts_dot_directory_and_esm_ts_resolution() {
        let graph = build_from_sources(
            PathBuf::from("web"),
            &[
                ("index.ts", "export const root = 1;\n"),
                (
                    "src/a.ts",
                    "import { root } from '..';\nimport { b } from './b.js';\nconst c = import('./sub');\n",
                ),
                ("src/b.ts", "export const b = 2;\n"),
                ("src/sub/index.tsx", "export const sub = 3;\n"),
                ("src/sub/child.ts", "import { sub } from '.';\n"),
            ],
        );

        let pairs = edge_pairs(&graph);
        assert!(pairs.contains(&("src/a.ts", "index.ts")));
        assert!(pairs.contains(&("src/a.ts", "src/b.ts")));
        assert!(pairs.contains(&("src/a.ts", "src/sub/index.tsx")));
        assert!(pairs.contains(&("src/sub/child.ts", "src/sub/index.tsx")));
        assert_eq!(pairs.len(), 4);
    }

    #[test]
    fn markdown_ignores_fenced_code_blocks() {
        let graph = build_from_sources(
            PathBuf::from("docs"),
            &[
                (
                    "README.md",
                    "Real: [[real|Alias#sec]]\n```md\n[[falso]] [No](falso.md)\n```\n~~~\n[[tampoco]]\n~~~\n",
                ),
                ("real.md", ""),
                ("falso.md", ""),
                ("tampoco.md", ""),
            ],
        );

        let pairs = edge_pairs(&graph);
        assert_eq!(pairs, vec![("README.md", "real.md")]);
    }

    #[test]
    fn scripts_shell_ps1_ruby_lua_and_php_links() {
        let graph = build_from_sources(
            PathBuf::from("scripts"),
            &[
                ("bin/run.sh", "source ./env.sh\n. lib/common.zsh\n"),
                ("bin/env.sh", ""),
                ("lib/common.zsh", ""),
                ("win/deploy.ps1", ". \"$PSScriptRoot\\helper.ps1\"\n"),
                ("win/helper.ps1", ""),
                ("app/main.rb", "require_relative 'util'\nrequire 'core'\n"),
                ("app/util.rb", ""),
                ("lib/core.rb", ""),
                ("lua/app.lua", "local m = require('pkg.mod')\n"),
                ("lua/pkg/mod.lua", ""),
                ("pkg/mod.lua", ""),
                ("web/index.php", "require_once 'boot.php';\n"),
                ("web/boot.php", ""),
            ],
        );

        let pairs = edge_pairs(&graph);
        assert!(pairs.contains(&("bin/run.sh", "bin/env.sh")));
        assert!(pairs.contains(&("bin/run.sh", "lib/common.zsh")));
        assert!(pairs.contains(&("win/deploy.ps1", "win/helper.ps1")));
        assert!(pairs.contains(&("app/main.rb", "app/util.rb")));
        assert!(pairs.contains(&("app/main.rb", "lib/core.rb")));
        assert!(pairs.contains(&("lua/app.lua", "lua/pkg/mod.lua")));
        assert!(!pairs.contains(&("lua/app.lua", "pkg/mod.lua")));
        assert!(pairs.contains(&("web/index.php", "web/boot.php")));
    }

    #[test]
    fn limits_max_file_bytes_and_max_files_truncation() {
        // Verifica truncado por MAX_FILES.
        let owned: Vec<(String, String)> = (0..(MAX_FILES + 5))
            .map(|i| (format!("f_{i:04}.rs"), String::new()))
            .collect();
        let refs: Vec<(&str, &str)> = owned
            .iter()
            .map(|(p, c)| (p.as_str(), c.as_str()))
            .collect();
        let big = build_from_sources(PathBuf::from("big"), &refs);
        assert_eq!(big.nodes.len(), MAX_FILES);
        assert_eq!(big.truncated, 5);

        // Verifica que un archivo > MAX_FILE_BYTES entra como nodo sin aristas salientes.
        let dir =
            std::env::temp_dir().join(format!("orion-file-graph-size-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut huge = String::from("mod target;\n");
        huge.push_str(&" ".repeat(MAX_FILE_BYTES as usize + 64));
        std::fs::write(dir.join("huge.rs"), huge).unwrap();
        std::fs::write(dir.join("target.rs"), "pub fn ok() {}\n").unwrap();
        std::fs::write(dir.join("README.md"), "[huge](huge.rs)\n").unwrap();

        let graph = load(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        let huge_node = node(&graph, "huge.rs");
        assert_eq!(huge_node.outgoing, 0);
        assert_eq!(huge_node.incoming, 1);
    }

    #[test]
    fn generalized_file_filter_includes_code_and_excludes_binaries_and_lockfiles() {
        for included in [
            "beegame/juego/combate.gd",
            "beegame/escenas/combate.tscn",
            "src/Program.cs",
            "src/com/app/Main.java",
            "src/main.zig",
            "src/app/render/gpu/grid.wgsl",
            "site/src/pages/index.astro",
            "Makefile",
            "docker/Dockerfile",
            "Cargo.toml",
        ] {
            assert!(
                is_graphable_file(included),
                "debería incluirse en el grafo: {included}"
            );
        }

        for excluded in [
            "assets/logo.png",
            "assets/icon.svg",
            "assets/sprite.ctex",
            "assets/sprite.png.import",
            "Cargo.lock",
            "site/package-lock.json",
            "pnpm-lock.yaml",
            "yarn.lock",
            "poetry.lock",
            "algo.lock",
            ".gitignore",
            "beegame/.gdignore",
            ".DS_Store",
            "Thumbs.db",
            "dist/app.js.map",
            "bin/tool.exe",
            "db/data.sqlite3",
            "audio/music.ogg",
            "fonts/mono.woff2",
        ] {
            assert!(
                !is_graphable_file(excluded),
                "debería excluirse del grafo: {excluded}"
            );
        }
    }

    #[test]
    fn generic_extractor_resolves_godot_subproject_and_package_prefixes() {
        let graph = build_from_sources(
            PathBuf::from("beegame-repo"),
            &[
                (
                    "beegame/juego/combate.gd",
                    "extends Node\n\
                     const ABEJA = preload(\"res://entidades/abeja.gd\")\n\
                     var escena = load('res://juego/combate.tscn')\n\
                     var titulo = \"Puntuación.\"\n\
                     # const IGNORADO = preload(\"res://entidades/fantasma.gd\")\n",
                ),
                (
                    "beegame/juego/combate.tscn",
                    "[gd_scene load_steps=2 format=3]\n\
                     [ext_resource type=\"Script\" path=\"res://juego/combate.gd\" id=\"1\"]\n\
                     [ext_resource type=\"Script\" path=\"res://entidades/abeja.gd\" id=\"2\"]\n",
                ),
                ("beegame/entidades/abeja.gd", "class_name Abeja\n"),
                ("beegame/entidades/fantasma.gd", "class_name Fantasma\n"),
                (
                    "mobile/lib/main.dart",
                    "import 'package:mi_app/modelos/usuario.dart';\n",
                ),
                ("mobile/lib/modelos/usuario.dart", "class Usuario {}\n"),
            ],
        );

        let pairs = edge_pairs(&graph);
        assert!(pairs.contains(&("beegame/juego/combate.gd", "beegame/entidades/abeja.gd")));
        assert!(pairs.contains(&("beegame/juego/combate.gd", "beegame/juego/combate.tscn")));
        assert!(pairs.contains(&("beegame/juego/combate.tscn", "beegame/juego/combate.gd")));
        assert!(pairs.contains(&("beegame/juego/combate.tscn", "beegame/entidades/abeja.gd")));
        assert!(!pairs.contains(&("beegame/juego/combate.gd", "beegame/entidades/fantasma.gd",)));
        assert!(pairs.contains(&("mobile/lib/main.dart", "mobile/lib/modelos/usuario.dart")));
        assert_eq!(pairs.len(), 5);
    }

    #[test]
    fn generic_extractor_handles_html_dotted_imports_comments_and_external_urls() {
        let graph = build_from_sources(
            PathBuf::from("polyglot"),
            &[
                (
                    "web/index.html",
                    "<link rel=\"stylesheet\" href=\"styles/main.css?v=2\">\n\
                     <script src=\"./app.js#init\"></script>\n\
                     <a href=\"https://example.com/styles/main.css\">ext</a>\n\
                     <a href=\"mailto:dev@example.com\">mail</a>\n\
                     <a href=\"#top\">top</a>\n",
                ),
                ("web/styles/main.css", "body {}\n"),
                ("web/app.js", "console.log('ok');\n"),
                (
                    "java/src/com/app/Main.java",
                    "// import com.app.Ignored;\n\
                     import com.app.Util;\n",
                ),
                ("java/src/com/app/Util.java", "class Util {}\n"),
                ("java/src/com/app/Ignored.java", "class Ignored {}\n"),
                (
                    "csharp/src/Program.cs",
                    "using Core.Helper;\n\
                     // using Core.Fake;\n",
                ),
                ("csharp/src/Core/Helper.cs", "class Helper {}\n"),
                ("csharp/src/Core/Fake.cs", "class Fake {}\n"),
            ],
        );

        let pairs = edge_pairs(&graph);
        assert!(pairs.contains(&("web/index.html", "web/styles/main.css")));
        assert!(pairs.contains(&("web/index.html", "web/app.js")));
        assert!(pairs.contains(&("java/src/com/app/Main.java", "java/src/com/app/Util.java")));
        assert!(!pairs.contains(&(
            "java/src/com/app/Main.java",
            "java/src/com/app/Ignored.java",
        )));
        assert!(pairs.contains(&("csharp/src/Program.cs", "csharp/src/Core/Helper.cs")));
        assert!(!pairs.contains(&("csharp/src/Program.cs", "csharp/src/Core/Fake.cs")));
        assert_eq!(pairs.len(), 4);
    }

    #[test]
    fn load_skips_link_extraction_for_nul_containing_files() {
        let dir = std::env::temp_dir().join(format!("orion-file-graph-nul-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("target.gd"), "extends Node\n").unwrap();
        std::fs::write(dir.join("weird.custom"), b"preload(\"target.gd\")\0binary").unwrap();

        let graph = load(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        assert!(graph.nodes.iter().any(|n| n.path == "weird.custom"));
        assert!(graph.edges.is_empty());
    }
}
