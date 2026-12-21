//! Persistencia por proyecto de las posiciones manuales (nodos fijados) del mapa de archivos.
//!
//! Guarda un JSON compacto por carpeta (`graph_layouts/<id>.json`) en la carpeta de datos de
//! Orion, separado del caché de dependencias (`graphs/<id>.json`) para que limpiar o regenerar
//! el caché no borre el orden manual armado por la persona, y sin escribir nunca dentro del
//! repositorio.

use super::cache::project_id;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Versión del formato en disco de `graph_layouts/<id>.json`.
pub(crate) const LAYOUT_VERSION: u32 = 1;

/// Mapa ordenado `ruta relativa -> [x, y]` en coordenadas del mundo de la simulación.
pub(crate) type PinnedPositions = BTreeMap<String, [f32; 2]>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct SavedLayout {
    version: u32,
    root: String,
    pinned: PinnedPositions,
}

/// Carpeta donde Orion guarda las posiciones manuales del grafo (`graph_layouts/`).
/// En tests devuelve `None` porque `config::data_file` no toca los archivos del usuario.
pub(crate) fn layout_dir() -> Option<PathBuf> {
    crate::config::data_file("graph_layouts")
}

/// Lee las posiciones manuales guardadas para `root`. Si no existen o están dañadas, devuelve un
/// mapa vacío para no bloquear nunca la apertura del grafo.
pub(crate) fn load_layout(root: &Path) -> PinnedPositions {
    match layout_dir() {
        Some(dir) => load_layout_in(&dir, root),
        None => PinnedPositions::new(),
    }
}

/// Igual que `load_layout`, usando `dir` explícita (útil para tests aislados).
pub(crate) fn load_layout_in(dir: &Path, root: &Path) -> PinnedPositions {
    let path = layout_path(dir, root);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return PinnedPositions::new();
    };
    let Ok(saved) = serde_json::from_str::<SavedLayout>(&text) else {
        return PinnedPositions::new();
    };
    if saved.version != LAYOUT_VERSION {
        return PinnedPositions::new();
    }
    saved
        .pinned
        .into_iter()
        .filter(|(_, [x, y])| x.is_finite() && y.is_finite())
        .collect()
}

/// Guarda las posiciones manuales de `root`. Si `pinned` está vacío, borra el archivo para no
/// dejar basura en disco.
pub(crate) fn save_layout(root: &Path, pinned: &PinnedPositions) -> Result<(), String> {
    match layout_dir() {
        Some(dir) => save_layout_in(&dir, root, pinned),
        None => Ok(()),
    }
}

/// Igual que `save_layout`, usando `dir` explícita (útil para tests aislados).
pub(crate) fn save_layout_in(
    dir: &Path,
    root: &Path,
    pinned: &PinnedPositions,
) -> Result<(), String> {
    let path = layout_path(dir, root);
    let clean: PinnedPositions = pinned
        .iter()
        .filter(|(_, [x, y])| x.is_finite() && y.is_finite())
        .map(|(k, &v)| (k.clone(), v))
        .collect();

    if clean.is_empty() {
        return match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("no pude borrar {}: {e}", path.display())),
        };
    }

    let canonical = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let payload = SavedLayout {
        version: LAYOUT_VERSION,
        root: canonical.to_string_lossy().into_owned(),
        pinned: clean,
    };
    let json = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("no pude serializar las posiciones del grafo: {e}"))?;
    crate::config::write_atomic(&path, json)
        .map_err(|e| format!("no pude guardar {}: {e}", path.display()))
}

fn layout_path(dir: &Path, root: &Path) -> PathBuf {
    dir.join(format!("{}.json", project_id(root)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "orion-graph-layout-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn save_and_load_roundtrip_and_remove_when_empty() {
        let dir = temp_dir("roundtrip");
        let repo = temp_dir("repo");

        assert!(load_layout_in(&dir, &repo).is_empty());

        let mut pinned = PinnedPositions::new();
        pinned.insert("src/main.rs".into(), [120.5, -45.25]);
        pinned.insert("src/app.rs".into(), [0.0, 300.0]);
        save_layout_in(&dir, &repo, &pinned).unwrap();

        let loaded = load_layout_in(&dir, &repo);
        assert_eq!(loaded, pinned);

        let file = layout_path(&dir, &repo);
        assert!(file.exists());

        // Guardar vacío elimina el archivo del disco.
        save_layout_in(&dir, &repo, &PinnedPositions::new()).unwrap();
        assert!(!file.exists());
        assert!(load_layout_in(&dir, &repo).is_empty());

        // Volver a guardar vacío cuando ya no existe no falla.
        save_layout_in(&dir, &repo, &PinnedPositions::new()).unwrap();

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn ignores_corrupt_version_mismatch_and_non_finite_coords() {
        let dir = temp_dir("invalid");
        let repo = temp_dir("repo-invalid");
        let file = layout_path(&dir, &repo);

        // JSON corrupto → mapa vacío.
        std::fs::write(&file, "{ no es json").unwrap();
        assert!(load_layout_in(&dir, &repo).is_empty());

        // Versión incompatible → mapa vacío.
        std::fs::write(
            &file,
            r#"{"version":999,"root":"/repo","pinned":{"src/a.rs":[1.0,2.0]}}"#,
        )
        .unwrap();
        assert!(load_layout_in(&dir, &repo).is_empty());

        // Coordenadas no finitas se descartan al guardar.
        let mut pinned = PinnedPositions::new();
        pinned.insert("src/ok.rs".into(), [10.0, -20.0]);
        pinned.insert("src/nan.rs".into(), [f32::NAN, 5.0]);
        pinned.insert("src/inf.rs".into(), [1.0, f32::INFINITY]);
        save_layout_in(&dir, &repo, &pinned).unwrap();

        let loaded = load_layout_in(&dir, &repo);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded.get("src/ok.rs"), Some(&[10.0, -20.0]));

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn isolates_layouts_between_projects() {
        let dir = temp_dir("isolated");
        let repo_a = temp_dir("repo-a");
        let repo_b = temp_dir("repo-b");

        let mut pinned_a = PinnedPositions::new();
        pinned_a.insert("src/lib.rs".into(), [10.0, 20.0]);
        let mut pinned_b = PinnedPositions::new();
        pinned_b.insert("src/lib.rs".into(), [-50.0, 80.0]);

        save_layout_in(&dir, &repo_a, &pinned_a).unwrap();
        save_layout_in(&dir, &repo_b, &pinned_b).unwrap();

        assert_eq!(load_layout_in(&dir, &repo_a), pinned_a);
        assert_eq!(load_layout_in(&dir, &repo_b), pinned_b);

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&repo_a);
        let _ = std::fs::remove_dir_all(&repo_b);
    }
}
