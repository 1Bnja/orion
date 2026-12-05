//! Correr git: un solo lugar para decidir que nunca se queda esperando una clave o un editor.
//! Lo usan los worktrees (`worktree`), el Grafo (`git_graph`, `git_ops`) y el mapa de archivos.

use crate::i18n::tf;
use crate::process::quiet;
use std::path::Path;
use std::process::{Command, Stdio};

/// Un `git` en `dir` que ni pide claves ni abre un editor. Para quien necesita los bytes o la
/// salida sin recortar; el resto usa `git`.
pub(crate) fn command(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = quiet("git");
    cmd.arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .stdin(Stdio::null());
    cmd
}

/// Corre git en `dir` y devuelve lo que imprimió, o su mensaje de error.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = command(dir, args)
        .output()
        .map_err(|e| tf("no encuentro git ({e})", &[("e", &e.to_string())]))?;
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
