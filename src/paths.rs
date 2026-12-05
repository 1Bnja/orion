//! Comparar rutas escritas de distinta forma (barras, mayúsculas, barra al final).
//!
//! ponytail: en Linux dos carpetas que solo difieren en mayúsculas son distintas y acá se igualan
//! solo en Windows y macOS (cuyo disco por defecto no distingue). `app.rs` tiene todavía su propia
//! copia (`same_path_key`), que pasa a minúsculas siempre.

use std::path::Path;

pub(crate) fn key(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.trim_end_matches('/');
    if cfg!(any(windows, target_os = "macos")) {
        text.to_lowercase()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_separators_and_trailing_slash() {
        assert_eq!(key(Path::new("/a/b/")), key(Path::new("/a\\b")));
        assert_ne!(key(Path::new("/a/b")), key(Path::new("/a/c")));
    }
}
