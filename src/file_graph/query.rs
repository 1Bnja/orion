//! Consultas puras sobre un `FileGraph` ya cargado.
//!
//! No accede al disco ni depende de `egui`: recibe referencias a `FileGraph` y devuelve estructuras
//! serializables y formateables a texto compacto para el planificador, el CLI o futuras vistas.

#![allow(dead_code)]

use super::{FileGraph, normalize_raw_path};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};

/// Dirección de recorrido para `query_file`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum QueryDirection {
    In,
    Out,
    Both,
}

/// Un vecino encontrado por BFS junto con su distancia en saltos desde el archivo consultado.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct NeighborEntry {
    pub(crate) path: String,
    pub(crate) depth: usize,
}

/// Resultado de consultar las dependencias entrantes/salientes de un archivo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct FileQueryResult {
    pub(crate) target: String,
    pub(crate) incoming_direct: usize,
    pub(crate) outgoing_direct: usize,
    pub(crate) depth: usize,
    pub(crate) incoming: Vec<NeighborEntry>,
    pub(crate) outgoing: Vec<NeighborEntry>,
}

impl FileQueryResult {
    pub(crate) fn format_text(&self) -> String {
        let mut lines = vec![format!(
            "{} (in: {}, out: {}, depth: {})",
            self.target, self.incoming_direct, self.outgoing_direct, self.depth
        )];
        if !self.incoming.is_empty() {
            lines.push("incoming:".to_string());
            for n in &self.incoming {
                lines.push(format!("  [d={}] {}", n.depth, n.path));
            }
        }
        if !self.outgoing.is_empty() {
            lines.push("outgoing:".to_string());
            for n in &self.outgoing {
                lines.push(format!("  [d={}] {}", n.depth, n.path));
            }
        }
        lines.join("\n")
    }
}

/// Archivo central del grafo con sus grados de entrada, salida y total.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct HubEntry {
    pub(crate) path: String,
    pub(crate) incoming: usize,
    pub(crate) outgoing: usize,
    pub(crate) degree: usize,
}

/// Dependencia agregada entre dos carpetas distintas del proyecto.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct FolderEdge {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) count: usize,
}

/// Resumen global del grafo: totales, hubs principales y dependencias entre carpetas.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct GraphSummary {
    pub(crate) nodes: usize,
    pub(crate) edges: usize,
    pub(crate) orphans: usize,
    pub(crate) truncated: usize,
    pub(crate) top_hubs: Vec<HubEntry>,
    pub(crate) folder_deps: Vec<FolderEdge>,
}

impl GraphSummary {
    pub(crate) fn format_text(&self) -> String {
        let mut lines = Vec::new();
        if self.truncated > 0 {
            lines.push(format!(
                "nodes: {}, edges: {}, orphans: {}, truncated: {}",
                self.nodes, self.edges, self.orphans, self.truncated
            ));
        } else {
            lines.push(format!(
                "nodes: {}, edges: {}, orphans: {}",
                self.nodes, self.edges, self.orphans
            ));
        }
        if !self.top_hubs.is_empty() {
            lines.push("top hubs:".to_string());
            for hub in &self.top_hubs {
                lines.push(format!(
                    "  {} (in {}, out {}, deg {})",
                    hub.path, hub.incoming, hub.outgoing, hub.degree
                ));
            }
        }
        if !self.folder_deps.is_empty() {
            lines.push("folder deps:".to_string());
            for dep in &self.folder_deps {
                lines.push(format!("  {} -> {} ({})", dep.from, dep.to, dep.count));
            }
        }
        lines.join("\n")
    }
}

/// Resultado de buscar el camino dirigido más corto entre dos archivos.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PathQueryResult {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) path: Option<Vec<String>>,
}

impl PathQueryResult {
    pub(crate) fn format_text(&self) -> String {
        match &self.path {
            Some(steps) => steps.join(" -> "),
            None => format!("no path: {} -> {}", self.from, self.to),
        }
    }
}

/// Consulta los vecinos entrantes y/o salientes de `target` mediante BFS dirigido hasta
/// `depth.clamp(1, 4)`.
pub(crate) fn query_file(
    graph: &FileGraph,
    target: &str,
    depth: usize,
    direction: QueryDirection,
) -> Result<FileQueryResult, String> {
    let start = resolve_target(graph, target)?;
    let max_depth = depth.clamp(1, 4);
    let node = &graph.nodes[start];

    let need_in = matches!(direction, QueryDirection::In | QueryDirection::Both);
    let need_out = matches!(direction, QueryDirection::Out | QueryDirection::Both);

    let incoming = if need_in {
        let in_adj = build_in_adj(graph);
        bfs_neighbors(start, &in_adj, max_depth, graph)
    } else {
        Vec::new()
    };

    let outgoing = if need_out {
        let out_adj = build_out_adj(graph);
        bfs_neighbors(start, &out_adj, max_depth, graph)
    } else {
        Vec::new()
    };

    Ok(FileQueryResult {
        target: node.path.clone(),
        incoming_direct: node.incoming,
        outgoing_direct: node.outgoing,
        depth: max_depth,
        incoming,
        outgoing,
    })
}

/// Calcula el resumen global del grafo: totales, top `top_n` hubs por grado y dependencias entre
/// carpetas distintas ordenadas por cantidad descendente.
pub(crate) fn query_summary(graph: &FileGraph, top_n: usize) -> GraphSummary {
    let orphans = graph.nodes.iter().filter(|n| n.degree() == 0).count();

    let mut top_hubs: Vec<HubEntry> = graph
        .nodes
        .iter()
        .filter(|n| n.degree() > 0)
        .map(|n| HubEntry {
            path: n.path.clone(),
            incoming: n.incoming,
            outgoing: n.outgoing,
            degree: n.degree(),
        })
        .collect();
    top_hubs.sort_unstable_by(|a, b| {
        b.degree
            .cmp(&a.degree)
            .then(b.incoming.cmp(&a.incoming))
            .then(a.path.cmp(&b.path))
    });
    top_hubs.truncate(top_n);

    let mut counts: HashMap<(&str, &str), usize> = HashMap::new();
    for edge in &graph.edges {
        let from_folder = folder_label(&graph.nodes[edge.from].folder);
        let to_folder = folder_label(&graph.nodes[edge.to].folder);
        if from_folder != to_folder {
            *counts.entry((from_folder, to_folder)).or_insert(0) += 1;
        }
    }

    let mut folder_deps: Vec<FolderEdge> = counts
        .into_iter()
        .map(|((from, to), count)| FolderEdge {
            from: from.to_string(),
            to: to.to_string(),
            count,
        })
        .collect();
    folder_deps.sort_unstable_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then(a.from.cmp(&b.from))
            .then(a.to.cmp(&b.to))
    });

    GraphSummary {
        nodes: graph.nodes.len(),
        edges: graph.edges.len(),
        orphans,
        truncated: graph.truncated,
        top_hubs,
        folder_deps,
    }
}

/// Calcula el camino dirigido más corto entre `from` y `to` mediante BFS.
pub(crate) fn query_path(
    graph: &FileGraph,
    from: &str,
    to: &str,
) -> Result<PathQueryResult, String> {
    let start = resolve_target(graph, from)?;
    let goal = resolve_target(graph, to)?;
    let from_path = graph.nodes[start].path.clone();
    let to_path = graph.nodes[goal].path.clone();

    if start == goal {
        return Ok(PathQueryResult {
            from: from_path.clone(),
            to: to_path,
            path: Some(vec![from_path]),
        });
    }

    let out_adj = build_out_adj(graph);
    let mut visited = vec![false; graph.nodes.len()];
    let mut parent: Vec<Option<usize>> = vec![None; graph.nodes.len()];
    let mut queue = VecDeque::new();

    visited[start] = true;
    queue.push_back(start);

    let mut found = false;
    while let Some(u) = queue.pop_front() {
        for &v in &out_adj[u] {
            if visited[v] {
                continue;
            }
            visited[v] = true;
            parent[v] = Some(u);
            if v == goal {
                found = true;
                break;
            }
            queue.push_back(v);
        }
        if found {
            break;
        }
    }

    let path = if found {
        let mut chain = Vec::new();
        let mut cur = Some(goal);
        while let Some(idx) = cur {
            chain.push(graph.nodes[idx].path.clone());
            cur = parent[idx];
        }
        chain.reverse();
        Some(chain)
    } else {
        None
    };

    Ok(PathQueryResult {
        from: from_path,
        to: to_path,
        path,
    })
}

/// Resumen compacto (~8-12 líneas) para inyectar al planificador: totales, hubs principales con
/// entrantes/salientes y principales dependencias entre carpetas.
pub(crate) fn planner_digest(graph: &FileGraph, max_hubs: usize) -> String {
    let summary = query_summary(graph, max_hubs);
    let mut lines = Vec::new();

    if summary.truncated > 0 {
        lines.push(format!(
            "Graph: {} files, {} links, {} orphans (+{} truncated)",
            summary.nodes, summary.edges, summary.orphans, summary.truncated
        ));
    } else {
        lines.push(format!(
            "Graph: {} files, {} links, {} orphans",
            summary.nodes, summary.edges, summary.orphans
        ));
    }

    if !summary.top_hubs.is_empty() {
        lines.push("Top hubs:".to_string());
        for hub in &summary.top_hubs {
            lines.push(format!(
                "- {} (in {}, out {})",
                hub.path, hub.incoming, hub.outgoing
            ));
        }
    }

    if !summary.folder_deps.is_empty() {
        let top_folders: Vec<String> = summary
            .folder_deps
            .iter()
            .take(5)
            .map(|d| format!("{} -> {} ({})", d.from, d.to, d.count))
            .collect();
        lines.push(format!("Folder deps: {}", top_folders.join(", ")));
    }

    lines.join("\n")
}

/// Tope de vecinos listados por dirección en `node_context_snippet` para mantener el bloque
/// compacto incluso en archivos hub de repositorios grandes.
const MAX_SNIPPET_NEIGHBORS: usize = 12;

/// Formatea un recorte compacto de un nodo y su vecindad para pegarlo en un modelo o enviarlo
/// al orquestador, junto con la pista para ampliar profundidad con `orion graph query`.
pub(crate) fn node_context_snippet(
    graph: &FileGraph,
    target: &str,
    depth: usize,
) -> Option<String> {
    let depth = depth.max(1);
    let q = query_file(graph, target, depth, QueryDirection::Both).ok()?;
    let mut lines = vec![
        format!("Foco en el mapa de archivos: {}", q.target),
        format!(
            "Dependencias directas (entrantes: {}, salientes: {}):",
            q.incoming_direct, q.outgoing_direct
        ),
    ];

    let format_list = |entries: &[NeighborEntry]| -> String {
        if entries.is_empty() {
            return "ninguna".to_string();
        }
        let shown: Vec<String> = entries
            .iter()
            .take(MAX_SNIPPET_NEIGHBORS)
            .map(|e| {
                if depth > 1 {
                    format!("{} (d={})", e.path, e.depth)
                } else {
                    e.path.clone()
                }
            })
            .collect();
        let rest = entries.len().saturating_sub(MAX_SNIPPET_NEIGHBORS);
        if rest > 0 {
            format!("{} (+{rest} más)", shown.join(", "))
        } else {
            shown.join(", ")
        }
    };

    lines.push(format!(
        "- Entrantes (lo usan): {}",
        format_list(&q.incoming)
    ));
    lines.push(format!("- Salientes (usa): {}", format_list(&q.outgoing)));

    let next_depth = depth + 1;
    lines.push(format!(
        "Para ampliar el impacto sin escanear el repo: `orion graph query {} --depth {next_depth}`",
        q.target
    ));
    Some(lines.join("\n"))
}

// ---------------------------------------------------------------------------
// Helpers internos
// ---------------------------------------------------------------------------

fn resolve_target(graph: &FileGraph, target: &str) -> Result<usize, String> {
    let norm = normalize_raw_path(target.trim());
    if norm.is_empty() {
        return Err("ruta de archivo vacía".to_string());
    }

    // 1. Ruta exacta normalizada.
    if let Some(idx) = graph.nodes.iter().position(|n| n.path == norm) {
        return Ok(idx);
    }

    let lower = norm.to_lowercase();

    // 2. Ruta exacta insensible a mayúsculas (si el usuario pasó una ruta con `/`).
    if norm.contains('/') {
        let matches: Vec<usize> = graph
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.path.to_lowercase() == lower)
            .map(|(i, _)| i)
            .collect();
        return pick_unique(graph, target, matches);
    }

    // 3. Nombre de archivo único insensible a mayúsculas.
    let matches: Vec<usize> = graph
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.name.to_lowercase() == lower)
        .map(|(i, _)| i)
        .collect();
    pick_unique(graph, target, matches)
}

fn pick_unique(graph: &FileGraph, raw: &str, matches: Vec<usize>) -> Result<usize, String> {
    match matches.len() {
        0 => Err(format!("archivo no encontrado en el grafo: {raw}")),
        1 => Ok(matches[0]),
        _ => {
            let mut candidates: Vec<&str> = matches
                .iter()
                .map(|&i| graph.nodes[i].path.as_str())
                .collect();
            candidates.sort_unstable();
            Err(format!(
                "archivo ambiguo '{raw}', candidatos: {}",
                candidates.join(", ")
            ))
        }
    }
}

fn build_out_adj(graph: &FileGraph) -> Vec<Vec<usize>> {
    let mut adj = vec![Vec::new(); graph.nodes.len()];
    for edge in &graph.edges {
        adj[edge.from].push(edge.to);
    }
    adj
}

fn build_in_adj(graph: &FileGraph) -> Vec<Vec<usize>> {
    let mut adj = vec![Vec::new(); graph.nodes.len()];
    for edge in &graph.edges {
        adj[edge.to].push(edge.from);
    }
    adj
}

fn bfs_neighbors(
    start: usize,
    adj: &[Vec<usize>],
    max_depth: usize,
    graph: &FileGraph,
) -> Vec<NeighborEntry> {
    let mut visited = vec![false; graph.nodes.len()];
    let mut queue = VecDeque::new();
    let mut out = Vec::new();

    visited[start] = true;
    queue.push_back((start, 0usize));

    while let Some((u, d)) = queue.pop_front() {
        if d >= max_depth {
            continue;
        }
        for &v in &adj[u] {
            if visited[v] {
                continue;
            }
            visited[v] = true;
            let next_d = d + 1;
            out.push(NeighborEntry {
                path: graph.nodes[v].path.clone(),
                depth: next_d,
            });
            queue.push_back((v, next_d));
        }
    }

    out.sort_unstable_by(|a, b| a.depth.cmp(&b.depth).then(a.path.cmp(&b.path)));
    out
}

fn folder_label(folder: &str) -> &str {
    if folder.is_empty() { "." } else { folder }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_graph::build_from_sources;
    use std::path::PathBuf;

    fn sample_graph() -> FileGraph {
        build_from_sources(
            PathBuf::from("demo"),
            &[
                ("src/main.rs", "mod app;\nmod core;\n"),
                ("src/app.rs", "mod ui;\nuse crate::core;\n"),
                ("src/app/ui.rs", "use crate::util;\n"),
                ("src/core.rs", "use crate::util;\n"),
                ("src/util.rs", "pub fn u() {}\n"),
                ("docs/util.md", "[main](../src/main.rs)\n"),
                ("tests/orphan.rs", "fn lonely() {}\n"),
                ("extra/app.rs", "fn dup() {}\n"),
            ],
        )
    }

    #[test]
    fn query_file_resolves_exact_unique_name_ambiguous_and_missing() {
        let g = sample_graph();

        // Ruta exacta (incluso con `\` y `./`).
        let exact = query_file(&g, ".\\src\\core.rs", 1, QueryDirection::Both).unwrap();
        assert_eq!(exact.target, "src/core.rs");
        assert_eq!(exact.incoming_direct, 2);
        assert_eq!(exact.outgoing_direct, 1);

        // Nombre único insensible a mayúsculas.
        let by_name = query_file(&g, "CORE.RS", 1, QueryDirection::Out).unwrap();
        assert_eq!(by_name.target, "src/core.rs");
        assert!(by_name.incoming.is_empty());
        assert_eq!(
            by_name.outgoing,
            vec![NeighborEntry {
                path: "src/util.rs".to_string(),
                depth: 1
            }]
        );

        // Nombre ambiguo lista candidatos.
        let amb = query_file(&g, "app.rs", 1, QueryDirection::Both).unwrap_err();
        assert!(amb.contains("extra/app.rs"));
        assert!(amb.contains("src/app.rs"));

        // Inexistente devuelve error.
        assert!(query_file(&g, "no_existe.rs", 1, QueryDirection::Both).is_err());
    }

    #[test]
    fn query_file_respects_depth_clamping_and_directions() {
        // Cadena a -> b -> c -> d -> e -> f
        let g = build_from_sources(
            PathBuf::from("chain"),
            &[
                ("a.md", "[[b]]\n"),
                ("b.md", "[[c]]\n"),
                ("c.md", "[[d]]\n"),
                ("d.md", "[[e]]\n"),
                ("e.md", "[[f]]\n"),
                ("f.md", "# F\n"),
            ],
        );

        // depth 0 se ajusta a 1.
        let d0 = query_file(&g, "a.md", 0, QueryDirection::Out).unwrap();
        assert_eq!(d0.depth, 1);
        assert_eq!(d0.outgoing.len(), 1);
        assert_eq!(d0.outgoing[0].path, "b.md");

        // depth 10 se ajusta a 4 (llega hasta e.md, no f.md).
        let d10 = query_file(&g, "a.md", 10, QueryDirection::Out).unwrap();
        assert_eq!(d10.depth, 4);
        let paths: Vec<&str> = d10.outgoing.iter().map(|n| n.path.as_str()).collect();
        assert_eq!(paths, vec!["b.md", "c.md", "d.md", "e.md"]);

        // Dirección In desde d.md con depth 2 -> c.md (d=1), b.md (d=2).
        let inward = query_file(&g, "d.md", 2, QueryDirection::In).unwrap();
        assert!(inward.outgoing.is_empty());
        assert_eq!(
            inward.incoming,
            vec![
                NeighborEntry {
                    path: "c.md".to_string(),
                    depth: 1
                },
                NeighborEntry {
                    path: "b.md".to_string(),
                    depth: 2
                },
            ]
        );

        // Dirección Both desde c.md con depth 1.
        let both = query_file(&g, "c.md", 1, QueryDirection::Both).unwrap();
        assert_eq!(both.incoming.len(), 1);
        assert_eq!(both.incoming[0].path, "b.md");
        assert_eq!(both.outgoing.len(), 1);
        assert_eq!(both.outgoing[0].path, "d.md");

        let text = both.format_text();
        assert!(text.contains("c.md"));
        assert!(text.contains("incoming:"));
        assert!(text.contains("outgoing:"));
        assert!(text.contains("[d=1] b.md"));
        assert!(text.contains("[d=1] d.md"));
    }

    #[test]
    fn query_summary_counts_orphans_hubs_and_folder_deps() {
        let g = sample_graph();
        let summary = query_summary(&g, 3);

        assert_eq!(summary.nodes, 8);
        assert_eq!(summary.edges, 7);
        // tests/orphan.rs y extra/app.rs no tienen aristas.
        assert_eq!(summary.orphans, 2);
        assert_eq!(summary.truncated, 0);
        assert_eq!(summary.top_hubs.len(), 3);
        // Grado descendente.
        assert!(summary.top_hubs[0].degree >= summary.top_hubs[1].degree);
        assert!(summary.top_hubs[1].degree >= summary.top_hubs[2].degree);

        // Dependencias entre carpetas distintas: docs->src, src->src/app, src/app->src.
        assert!(summary.folder_deps.iter().all(|d| d.from != d.to));
        assert!(
            summary
                .folder_deps
                .iter()
                .any(|d| d.from == "docs" && d.to == "src" && d.count == 1)
        );
        assert!(
            summary
                .folder_deps
                .iter()
                .any(|d| d.from == "src" && d.to == "src/app" && d.count == 1)
        );

        let text = summary.format_text();
        assert!(text.contains("nodes: 8, edges: 7, orphans: 2"));
        assert!(text.contains("top hubs:"));
        assert!(text.contains("folder deps:"));
    }

    #[test]
    fn query_path_finds_shortest_none_and_same_node() {
        let g = sample_graph();

        // Camino más corto: docs/util.md -> src/main.rs -> src/core.rs -> src/util.rs (3 saltos),
        // más corto que pasar por src/app.rs -> src/app/ui.rs -> src/util.rs (4 saltos).
        let shortest = query_path(&g, "util.md", "util.rs").unwrap();
        assert_eq!(
            shortest.path,
            Some(vec![
                "docs/util.md".to_string(),
                "src/main.rs".to_string(),
                "src/core.rs".to_string(),
                "src/util.rs".to_string(),
            ])
        );
        assert_eq!(
            shortest.format_text(),
            "docs/util.md -> src/main.rs -> src/core.rs -> src/util.rs"
        );

        // Sin camino dirigido (es al revés).
        let none = query_path(&g, "src/util.rs", "docs/util.md").unwrap();
        assert_eq!(none.path, None);
        assert_eq!(none.format_text(), "no path: src/util.rs -> docs/util.md");

        // Mismo nodo.
        let same = query_path(&g, "core.rs", "src/core.rs").unwrap();
        assert_eq!(same.path, Some(vec!["src/core.rs".to_string()]));
        assert_eq!(same.format_text(), "src/core.rs");
    }

    #[test]
    fn planner_digest_is_compact_and_informative() {
        let g = sample_graph();
        let digest = planner_digest(&g, 5);
        let line_count = digest.lines().count();

        assert!(
            (4..=12).contains(&line_count),
            "digest fuera de rango ({line_count} líneas):\n{digest}"
        );
        assert!(digest.contains("Graph: 8 files, 7 links, 2 orphans"));
        assert!(digest.contains("Top hubs:"));
        assert!(digest.contains("Folder deps:"));
    }

    #[test]
    fn node_context_snippet_formats_neighbors_orphans_and_truncation() {
        let g = sample_graph();

        let core = node_context_snippet(&g, "src/core.rs", 1).unwrap();
        assert!(core.contains("Foco en el mapa de archivos: src/core.rs"));
        assert!(core.contains("entrantes: 2, salientes: 1"));
        assert!(core.contains("src/app.rs"));
        assert!(core.contains("src/main.rs"));
        assert!(core.contains("src/util.rs"));
        assert!(core.contains("orion graph query src/core.rs --depth 2"));

        let orphan = node_context_snippet(&g, "tests/orphan.rs", 1).unwrap();
        assert!(orphan.contains("- Entrantes (lo usan): ninguna"));
        assert!(orphan.contains("- Salientes (usa): ninguna"));

        assert!(node_context_snippet(&g, "no-existe.rs", 1).is_none());

        // Nodo hub con más de MAX_SNIPPET_NEIGHBORS entrantes: trunca con `(+N más)`.
        use crate::file_graph::{FileEdge, make_node};
        let mut nodes = vec![make_node("src/hub.rs")];
        let mut edges = Vec::new();
        for i in 0..15 {
            let p = format!("src/c{i:02}.rs");
            nodes.push(make_node(&p));
            edges.push(FileEdge { from: i + 1, to: 0 });
        }
        nodes[0].incoming = 15;
        for node in nodes.iter_mut().skip(1) {
            node.outgoing = 1;
        }
        let hub_graph = FileGraph {
            root: PathBuf::from("/repo"),
            nodes,
            edges,
            truncated: 0,
        };
        let hub = node_context_snippet(&hub_graph, "src/hub.rs", 1).unwrap();
        assert!(hub.contains("(+3 más)"), "{hub}");
    }
}
