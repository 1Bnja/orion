//! El mapa del proyecto que comparten los agentes: un `AGENTS.md` en la raíz del repo con la
//! estructura al día y las convenciones de la casa.
//!
//! Acá se busca, se arma y se escribe. Quién lo lee es otra historia: el orquestador se lo nombra
//! a cada subtarea en su prompt (`orchestrator`), y a los CLIs que buscan un archivo propio
//! (`CLAUDE.md`, `GEMINI.md`…) se les deja un puntero de una línea.
//!
//! Lo que genera Orion vive entre marcadores: fuera de ellos no se toca nada, porque las
//! convenciones las escribe una persona y son lo que de verdad vale.

use crate::agents::{self, git};
use std::path::Path;

/// Los nombres que puede tener el mapa, en orden de preferencia. El primero es el que Orion
/// escribe cuando no hay ninguno.
pub(crate) const NAMES: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];

/// Entre estas dos marcas escribe Orion, y solo ahí.
// ponytail: los marcadores quedan en español a propósito: los repos existentes ya los tienen y
// `merge` los busca tal cual. Pasarlos a inglés exige migrar esos archivos.
const START: &str = "<!-- orion:mapa -->";
const END: &str = "<!-- /orion:mapa -->";

/// Los CLIs que no buscan `AGENTS.md` sino un archivo con su nombre: a esos se les deja un
/// puntero. Los demás lo leen por su cuenta, y en el orquestador además les llega en el prompt.
const POINTERS: &[(&str, &str)] = &[
    ("Claude Code", "CLAUDE.md"),
    ("Gemini CLI", "GEMINI.md"),
    ("Qwen Code", "QWEN.md"),
];

/// Archivos que vale la pena mapear: código y documentación. Lo demás (imágenes, fuentes, íconos)
/// no le dice nada a un agente.
const CODE: &[&str] = &[
    "rs", "toml", "md", "ps1", "sh", "zsh", "bash", "py", "js", "ts", "tsx", "jsx", "go", "java",
    "kt", "swift", "rb", "php", "c", "h", "cpp", "hpp", "cs", "yml", "yaml", "json", "sql", "lua",
    "ex", "exs", "dart", "vue", "svelte", "css", "scss", "html",
];

/// Más que esto ya no es un mapa, es el repo entero: se corta y se dice cuántos quedaron fuera.
const MAX_FILES: usize = 300;

/// Lo más largo que se copia de la cabecera de un archivo.
const MAX_DESC: usize = 140;

/// El nombre del mapa que tiene `dir`, si tiene alguno.
pub(crate) fn find(dir: &Path) -> Option<&'static str> {
    NAMES.into_iter().find(|name| dir.join(name).is_file())
}

/// Lo que se escribió, para contárselo a quien apretó el botón.
pub(crate) struct Summary {
    /// El archivo del mapa (`AGENTS.md`), recién creado o actualizado.
    pub(crate) map: &'static str,
    pub(crate) created: bool,
    /// Cambió algo dentro de los marcadores.
    pub(crate) changed: bool,
    pub(crate) files: usize,
    /// Los punteros que se crearon (`CLAUDE.md`…).
    pub(crate) pointers: Vec<&'static str>,
}

impl Summary {
    /// El aviso de una línea.
    pub(crate) fn text(&self) -> String {
        let map = self.map;
        let what = match (self.created, self.changed) {
            (true, _) => format!("{map} creado"),
            (_, true) => format!("{map} actualizado"),
            _ => format!("{map} ya estaba al día"),
        };
        let mut text = format!("{what} ({} archivos)", self.files);
        if !self.pointers.is_empty() {
            text.push_str(&format!(" · punteros: {}", self.pointers.join(", ")));
        }
        text
    }
}

/// Deja el mapa de `repo` al día: la estructura entre los marcadores y un puntero para cada CLI
/// instalado que busque otro nombre. No toca lo que haya fuera de los marcadores, y un puntero que
/// ya existe se respeta tal cual está.
/// ponytail: lee los archivos en el hilo de la ventana; en repos enormes convendría un hilo aparte
/// (por eso también el tope de `MAX_FILES`).
pub(crate) fn update(repo: &Path) -> Result<Summary, String> {
    let (listing, files) = structure(repo)?;
    let map = find(repo).unwrap_or(NAMES[0]);
    let path = repo.join(map);
    let before = std::fs::read_to_string(&path).ok();
    let after = merge(before.as_deref(), &listing);
    let changed = before.as_deref() != Some(after.as_str());
    if changed {
        std::fs::write(&path, &after).map_err(|e| format!("no pude escribir {map}: {e}"))?;
    }
    Ok(Summary {
        map,
        created: before.is_none(),
        changed,
        files,
        pointers: write_pointers(repo, map),
    })
}

/// Los punteros que faltan, para los agentes instalados que buscan su propio archivo.
fn write_pointers(repo: &Path, map: &str) -> Vec<&'static str> {
    let installed: Vec<&str> = (agents::installed().into_iter())
        .map(|i| agents::PROVIDERS[i].name)
        .collect();
    let mut written = Vec::new();
    for name in wanted_pointers(map, &installed) {
        // Uno que ya existe se respeta: puede tener algo escrito a mano.
        let path = repo.join(name);
        if path.exists() {
            continue;
        }
        let text =
            format!("# {name}\n\nSee [{map}]({map}): the same project map for every agent.\n");
        if std::fs::write(&path, text).is_ok() {
            written.push(name);
        }
    }
    written
}

/// Qué archivos quieren los agentes instalados, sin contar el mapa mismo.
fn wanted_pointers(map: &str, installed: &[&str]) -> Vec<&'static str> {
    (POINTERS.iter())
        .filter(|(agent, name)| *name != map && installed.contains(agent))
        .map(|(_, name)| *name)
        .collect()
}

/// Mete la estructura nueva en el texto que ya había: entre los marcadores si están, al final si
/// el archivo existe sin ellos (así no se pisa nada), o en un esqueleto si no hay archivo.
fn merge(before: Option<&str>, listing: &str) -> String {
    let block = format!("{START}\n{listing}{END}\n");
    let Some(before) = before else {
        return skeleton(&block);
    };
    match (before.find(START), before.find(END)) {
        (Some(a), Some(b)) if b > a => {
            // El bloque ya trae su salto, así que se come el que seguía al marcador. Con CRLF (un
            // checkout de Windows) son dos caracteres: si solo se comiera el `\r`, cada pasada
            // dejaría una línea en blanco de más.
            let mut rest = b + END.len();
            if before[rest..].starts_with("\r\n") {
                rest += 2;
            } else if before[rest..].starts_with('\n') {
                rest += 1;
            }
            format!("{}{block}{}", &before[..a], &before[rest..])
        }
        _ => format!("{}\n{block}", before.trim_end()),
    }
}

/// El archivo que se crea cuando el repo no tenía ninguno: la estructura ya puesta, y las
/// convenciones como preguntas para que las conteste quien conoce el proyecto.
fn skeleton(block: &str) -> String {
    format!(
        "# AGENTS.md\n\n\
         The project map for the agents working here. They all read it before starting,\n\
         so what it says applies to everyone.\n\n\
         ## Before you hand in\n\n\
         <!-- The commands that must pass: format, lint, tests. -->\n\n\
         ## Structure\n\n{block}\n\
         ## Conventions\n\n\
         <!-- Language, comment style, where tests go, how to commit. -->\n"
    )
}

/// La estructura del repo: los archivos que git sigue, agrupados por carpeta y con la primera
/// línea de su cabecera. Devuelve el texto y cuántos archivos entraron.
fn structure(repo: &Path) -> Result<(String, usize), String> {
    let listed = git(repo, &["ls-files"])?;
    let mut files: Vec<(&str, &str, &str)> = listed
        .lines()
        .map(str::trim)
        .filter(|p| !p.is_empty() && mapped(p))
        .map(|p| {
            let (dir, name) = p.rsplit_once('/').unwrap_or(("", p));
            (dir, name, p)
        })
        .collect();
    // Por carpeta y, dentro, por nombre. La raíz (`""`) queda primero.
    files.sort_unstable();
    let extra = files.len().saturating_sub(MAX_FILES);
    files.truncate(MAX_FILES);

    let mut text = String::from(
        "<!-- Orion writes this (palette → \"Update the project map\"): don't edit it by hand. -->\n",
    );
    let mut folder = None;
    for (dir, name, path) in &files {
        if folder != Some(dir) {
            let title = if dir.is_empty() { "root" } else { dir };
            text.push_str(&format!("\n**{title}**\n\n"));
            folder = Some(dir);
        }
        match headline(&repo.join(path)) {
            Some(desc) => text.push_str(&format!("- `{name}` — {desc}\n")),
            None => text.push_str(&format!("- `{name}`\n")),
        }
    }
    if extra > 0 {
        text.push_str(&format!("\n…and {extra} more files.\n"));
    }
    text.push('\n');
    Ok((text, files.len()))
}

/// Si ese archivo entra en el mapa: por su extensión, y nunca lo de `.orion/` (los worktrees y lo
/// que Orion deja adentro).
fn mapped(path: &str) -> bool {
    if path.starts_with(".orion/") || path.contains("/.orion/") {
        return false;
    }
    // El mapa y sus punteros no son parte del proyecto que describen.
    if NAMES.contains(&path) || POINTERS.iter().any(|(_, name)| *name == path) {
        return false;
    }
    let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    ext.is_some_and(|e| CODE.contains(&e.as_str()))
}

/// La cabecera del archivo: el comentario con el que abre, sea del lenguaje que sea (`//!`, `///`,
/// `//`, `#`, `--`, `/* */`, `<!-- -->`) o el primer título si es markdown. Junta sus líneas hasta
/// la primera frase. Nada si el archivo empieza con código.
fn headline(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let markdown = path.extension().is_some_and(|e| e == "md");
    let (mut header, mut block) = (String::new(), false);
    for line in text.lines().take(20) {
        let line = line.trim();
        if line.starts_with("#!") {
            continue; // el shebang no cuenta
        }
        if line.is_empty() && !block {
            if header.is_empty() {
                continue;
            }
            break; // la cabecera terminó
        }
        let piece = if block {
            // Dentro de un /* … */ las líneas no necesitan marca; el `*` es adorno.
            line.strip_prefix('*').unwrap_or(line)
        } else if markdown {
            // En un .md el texto es el contenido: solo su título dice de qué va.
            let Some(titulo) = line.strip_prefix("# ") else {
                break;
            };
            titulo
        } else {
            let abre = ["/*", "<!--"].iter().find_map(|m| line.strip_prefix(m));
            let linea = ["//!", "///", "//", "#", "--"]
                .iter()
                .find_map(|m| line.strip_prefix(m));
            match (abre, linea) {
                (Some(texto), _) => {
                    block = !closes(line);
                    texto
                }
                (None, Some(texto)) => texto,
                (None, None) => break, // empieza el código
            }
        };
        let piece = piece.trim_end_matches("*/").trim_end_matches("-->").trim();
        if !piece.is_empty() {
            if !header.is_empty() {
                header.push(' ');
            }
            header.push_str(piece);
        }
        // Con una frase alcanza para saber qué hace el archivo.
        if header.ends_with('.') || (block && closes(line)) {
            break;
        }
        if closes(line) {
            block = false;
            if !header.is_empty() {
                break;
            }
        }
    }
    let header = header.trim();
    (!header.is_empty()).then(|| shorten(header))
}

/// Si esa línea cierra un comentario de bloque.
fn closes(line: &str) -> bool {
    line.ends_with("*/") || line.ends_with("-->")
}

/// Una línea corta: sin cortar una palabra por la mitad y sin el punto final.
fn shorten(text: &str) -> String {
    let text = text.trim_end_matches(['.', ':']);
    if text.chars().count() <= MAX_DESC {
        return text.to_string();
    }
    let cut: String = text.chars().take(MAX_DESC).collect();
    let cut = cut
        .rsplit_once(' ')
        .map_or(cut.clone(), |(a, _)| a.to_string());
    format!("{cut}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un repo de verdad: `git ls-files` es lo que decide qué entra en el mapa.
    fn repo(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-mapa-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]).unwrap();
        dir
    }

    #[test]
    fn the_map_is_agents_md_or_claude_md() {
        let dir = repo("find");
        assert_eq!(find(&dir), None);
        std::fs::write(dir.join("CLAUDE.md"), "ver AGENTS.md").unwrap();
        assert_eq!(find(&dir), Some("CLAUDE.md"));
        // Con los dos gana AGENTS.md: el otro suele apuntar a este.
        std::fs::write(dir.join("AGENTS.md"), "# mapa").unwrap();
        assert_eq!(find(&dir), Some("AGENTS.md"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_headline_is_the_first_comment_whatever_the_language() {
        let dir = repo("headline");
        let write = |name: &str, text: &str| {
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            headline(&path)
        };
        assert_eq!(
            write("a.rs", "//! Qué hace el módulo.\nuse std;"),
            Some("Qué hace el módulo".into())
        );
        assert_eq!(
            write("b.sh", "#!/usr/bin/env bash\n# Arma el paquete.\nset -e"),
            Some("Arma el paquete".into())
        );
        assert_eq!(write("c.md", "# Título\n\ntexto"), Some("Título".into()));
        assert_eq!(
            write("d.css", "/* Los colores del tema. */\nbody { color: red; }"),
            Some("Los colores del tema".into())
        );
        assert_eq!(
            write("e.html", "<!-- La portada del sitio. -->\n<!DOCTYPE html>"),
            Some("La portada del sitio".into())
        );
        // Un comentario de varias líneas se junta en una frase.
        assert_eq!(
            write("f.css", "/*\n * Tipografía\n * y colores.\n */\nbody {}"),
            Some("Tipografía y colores".into())
        );
        // Empieza con código: no hay cabecera que contar.
        assert_eq!(write("g.rs", "use std::fs;\n// tarde"), None);
        // Se corta sin partir una palabra.
        let largo = format!("// {}", "palabra ".repeat(30));
        let corto = write("h.rs", &largo).unwrap();
        assert!(corto.chars().count() <= MAX_DESC + 1, "{corto}");
        assert!(corto.ends_with('…'), "{corto}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_code_and_docs_are_mapped() {
        assert!(mapped("src/app.rs") && mapped("README.md") && mapped("scripts/x.ps1"));
        assert!(!mapped("assets/orion.png") && !mapped("LICENSE"));
        // Los worktrees de Orion no son el proyecto, y el mapa no se lista a sí mismo.
        assert!(!mapped(".orion/worktrees/x/src/app.rs"));
        assert!(!mapped("AGENTS.md") && !mapped("CLAUDE.md"));
        // Uno anidado sí: es el mapa de otra cosa.
        assert!(mapped("docs/AGENTS.md"));
    }

    #[test]
    fn generating_never_touches_what_a_person_wrote() {
        let antes = format!(
            "# AGENTS.md\n\nLo mío.\n\n## Structure\n\n{START}\nviejo\n{END}\n\n## Conventions\n\nEn español.\n"
        );
        let despues = merge(Some(&antes), "nuevo\n");
        assert!(despues.contains("Lo mío."), "{despues}");
        assert!(despues.contains("En español."), "{despues}");
        assert!(
            despues.contains("nuevo") && !despues.contains("viejo"),
            "{despues}"
        );

        // Sin marcadores no se pisa nada: la estructura va al final.
        let suelto = merge(Some("# Mi mapa\n\nconvenciones\n"), "nuevo\n");
        assert!(suelto.starts_with("# Mi mapa"), "{suelto}");
        assert!(
            suelto.contains("convenciones") && suelto.contains("nuevo"),
            "{suelto}"
        );

        // El archivo puede terminar justo en el marcador, sin salto detrás.
        let justo = merge(Some(&format!("# M\n\n{START}\nviejo\n{END}")), "nuevo\n");
        assert!(
            justo.contains("nuevo") && !justo.contains("viejo"),
            "{justo}"
        );

        // Con CRLF, cada pasada tiene que dejar el archivo igual que la anterior.
        let crlf = format!("# M\r\n\r\n{START}\r\nviejo\r\n{END}\r\n\r\nLo mío\r\n");
        let una = merge(Some(&crlf), "nuevo\n");
        assert_eq!(merge(Some(&una), "nuevo\n"), una);

        // Sin archivo, el esqueleto deja las convenciones para completar a mano.
        let nuevo = merge(None, "nuevo\n");
        assert!(
            nuevo.contains("## Conventions") && nuevo.contains("nuevo"),
            "{nuevo}"
        );
    }

    /// Deja al día el `AGENTS.md` de Orion sin abrir la app:
    /// `cargo test write_map -- --ignored`
    #[test]
    #[ignore]
    fn write_map() {
        println!("{}", update(Path::new(".")).unwrap().text());
    }

    #[test]
    fn each_cli_that_wants_its_own_file_gets_a_pointer() {
        let unos = ["Claude Code", "Gemini CLI", "Codex"];
        // Codex lee AGENTS.md por su cuenta: no necesita puntero.
        assert_eq!(
            wanted_pointers("AGENTS.md", &unos),
            ["CLAUDE.md", "GEMINI.md"]
        );
        // Si el mapa ES CLAUDE.md, Claude Code no apunta a sí mismo.
        assert_eq!(wanted_pointers("CLAUDE.md", &unos), ["GEMINI.md"]);
        assert!(wanted_pointers("AGENTS.md", &["Codex"]).is_empty());
    }

    #[test]
    fn the_map_lists_the_files_git_follows_and_keeps_what_was_written() {
        let dir = repo("update");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/app.rs"), "//! La app.\n").unwrap();
        std::fs::write(dir.join("src/pty.rs"), "//! La shell.\n").unwrap();
        std::fs::write(dir.join("logo.png"), "no soy código").unwrap();
        git(&dir, &["add", "-A"]).unwrap();

        let hecho = update(&dir).unwrap();
        assert!(hecho.created && hecho.changed);
        assert_eq!(hecho.files, 2); // el .png no entra
        let texto = std::fs::read_to_string(dir.join("AGENTS.md")).unwrap();
        assert!(texto.contains("`app.rs` — La app"), "{texto}");
        assert!(texto.contains("**src**"), "{texto}");
        assert!(!texto.contains("logo.png"), "{texto}");

        // Otra vez, sin cambios: el archivo queda igual y se avisa que ya estaba al día.
        let otra = update(&dir).unwrap();
        assert!(!otra.created && !otra.changed);
        assert_eq!(
            std::fs::read_to_string(dir.join("AGENTS.md")).unwrap(),
            texto
        );

        // Y lo que agregue una persona sobrevive a la próxima pasada.
        let a_mano = texto.replace("## Conventions", "## Conventions\n\nTodo en español.");
        std::fs::write(dir.join("AGENTS.md"), a_mano).unwrap();
        std::fs::write(dir.join("src/grid.rs"), "//! La grilla.\n").unwrap();
        git(&dir, &["add", "-A"]).unwrap();
        let tercera = update(&dir).unwrap();
        assert!(tercera.changed && tercera.files == 3);
        let texto = std::fs::read_to_string(dir.join("AGENTS.md")).unwrap();
        assert!(texto.contains("Todo en español."), "{texto}");
        assert!(texto.contains("`grid.rs` — La grilla"), "{texto}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
