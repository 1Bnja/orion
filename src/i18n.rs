//! Idiomas de la interfaz.
//!
//! Cómo se usa:
//! - La **clave es el texto en español**, tal cual: `t("Guardar")`. En español (o sin traducción)
//!   devuelve la misma clave, así que nada se rompe si falta una entrada.
//! - Con datos adentro, huecos `{nombre}`: `tf("Hay {n} fuentes", &[("n", &n.to_string())])`.
//!   No sirve `format!` en la clave: `t` pide un literal (`&'static str`).
//! - Las traducciones van en `src/i18n/`, **una tabla por zona** (`settings`, `ui`, `git`,
//!   `agents`): `(español, [inglés, portugués, francés, alemán])`. Cada agente toca solo la suya.
//! - Una clave no puede estar en dos tablas (hay un test). Antes de agregar una, buscala en las
//!   demás: las palabras comunes («Cerrar», «Guardar», «Cancelar»…) ya están en `settings.rs` y
//!   se usan con `t` sin repetirlas.
//! - Se traduce en cada frame: no guardes el resultado en una `const` ni en el estado, o no
//!   cambiará al elegir otro idioma. Lo que se escribe en `config.toml` no se traduce.
//! - Mucho código llama `t` al tema (`let t = theme();`): ahí la función queda tapada y hay que
//!   renombrar la variable.
//! - Los tests ven español: no llames a `set_lang` en ellos, el idioma es global.

mod agents;
mod git;
mod settings;
mod ui;

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Los idiomas soportados. El orden es el de las columnas de las tablas (el español es la clave).
// ponytail: sin chino, japonés ni coreano: las fuentes de egui no traen esos glifos; habría que
// cargar una fuente del sistema como respaldo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Lang {
    Es,
    En,
    Pt,
    Fr,
    De,
}

impl Lang {
    pub(crate) const ALL: [Self; 5] = [Self::Es, Self::En, Self::Pt, Self::Fr, Self::De];

    /// El que se escribe en config.toml.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
            Self::Pt => "pt",
            Self::Fr => "fr",
            Self::De => "de",
        }
    }

    /// El nombre en su propio idioma, para el selector.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Es => "Español",
            Self::En => "English",
            Self::Pt => "Português",
            Self::Fr => "Français",
            Self::De => "Deutsch",
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|lang| lang.code().eq_ignore_ascii_case(code.trim()))
    }
}

/// El idioma de un locale: "es-CL", "pt_BR.UTF-8", "en_US" o la lista que imprime `defaults` en
/// macOS (vale el primero). None si no está soportado.
fn parse_locale(locale: &str) -> Option<Lang> {
    let code = locale
        .trim_start_matches(|c: char| !c.is_ascii_alphabetic())
        .split(|c: char| !c.is_ascii_alphabetic())
        .next()?;
    Lang::from_code(code)
}

#[cfg(windows)]
fn system_locale() -> Option<String> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Control Panel\International")
        .and_then(|key| key.get_value("LocaleName"))
        .ok()
}

// Una app abierta desde Finder no trae LANG (ver `pty`): se le pregunta al sistema.
#[cfg(target_os = "macos")]
fn system_locale() -> Option<String> {
    let output = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLanguages"])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
}

/// El idioma del sistema operativo; inglés si no está soportado. Se mira una sola vez.
// ponytail: cambiar el idioma del sistema se nota al reiniciar Orion.
pub(crate) fn system_lang() -> Lang {
    static SYSTEM: OnceLock<Lang> = OnceLock::new();
    *SYSTEM.get_or_init(|| {
        system_locale()
            .and_then(|locale| parse_locale(&locale))
            .unwrap_or(Lang::En)
    })
}

/// El índice en `Lang::ALL`. Arranca en español: así los tests ven las claves.
static ACTIVE: AtomicU8 = AtomicU8::new(Lang::Es as u8);

pub(crate) fn set_lang(lang: Lang) {
    ACTIVE.store(lang as u8, Ordering::Relaxed);
}

pub(crate) fn lang() -> Lang {
    Lang::ALL[usize::from(ACTIVE.load(Ordering::Relaxed))]
}

/// Aplica lo que dice la configuración: un código, o None para seguir al sistema.
pub(crate) fn apply_language(code: Option<&str>) {
    set_lang(code.and_then(Lang::from_code).unwrap_or_else(system_lang));
}

type Table = &'static [(&'static str, [&'static str; 4])];

const TABLES: [Table; 4] = [settings::TABLE, ui::TABLE, git::TABLE, agents::TABLE];

fn translate(es: &'static str, lang: Lang) -> &'static str {
    static MAP: OnceLock<HashMap<&str, [&str; 4]>> = OnceLock::new();
    if lang == Lang::Es {
        return es;
    }
    let map = MAP.get_or_init(|| TABLES.into_iter().flatten().copied().collect());
    map.get(es).map_or(es, |all| all[lang as usize - 1])
}

/// El texto en el idioma activo.
pub(crate) fn t(es: &'static str) -> &'static str {
    translate(es, lang())
}

/// Como `t`, y después reemplaza cada `{nombre}` por su valor.
pub(crate) fn tf(es: &'static str, args: &[(&str, &str)]) -> String {
    fill(t(es), args)
}

fn fill(text: &str, args: &[(&str, &str)]) -> String {
    args.iter().fold(text.to_string(), |text, (name, value)| {
        text.replace(&format!("{{{name}}}"), value)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn parses_system_locales() {
        for (locale, expected) in [
            ("es-CL", Some(Lang::Es)),
            ("pt_BR.UTF-8", Some(Lang::Pt)),
            ("en_US", Some(Lang::En)),
            ("fr", Some(Lang::Fr)),
            ("de_DE@euro", Some(Lang::De)),
            ("(\n    \"es-419\",\n    \"en-US\"\n)", Some(Lang::Es)),
            ("ja-JP", None),
            ("C.UTF-8", None),
            ("POSIX", None),
            ("", None),
        ] {
            assert_eq!(parse_locale(locale), expected, "{locale}");
        }
    }

    #[test]
    fn no_key_is_repeated_across_tables() {
        let mut seen = HashSet::new();
        for (key, _) in TABLES.into_iter().flatten() {
            assert!(seen.insert(*key), "clave repetida: {key}");
        }
    }

    /// El literal que abre `code`, ya sin escapes. None si no empieza con comillas.
    fn literal(code: &str) -> Option<String> {
        let mut chars = code.trim_start().strip_prefix('"')?.chars().peekable();
        let mut text = String::new();
        loop {
            match chars.next()? {
                '"' => return Some(text),
                '\\' => match chars.next()? {
                    'n' => text.push('\n'),
                    // `\` al final de la línea: el salto y la sangría no son parte del texto.
                    '\n' | '\r' => while chars.next_if(|c| c.is_whitespace()).is_some() {},
                    other => text.push(other),
                },
                c => text.push(c),
            }
        }
    }

    /// Las claves que `code` le pasa a `t` o `tf` como literal (sin contar sus tests).
    fn keys(code: &str) -> Vec<String> {
        let code = code.split("#[cfg(test)]\nmod ").next().unwrap_or_default();
        ["t(", "tf("]
            .iter()
            .flat_map(|call| {
                code.match_indices(call).filter_map(|(at, _)| {
                    let before = code[..at].chars().next_back();
                    let inside_a_name = before.is_some_and(|c| c.is_alphanumeric() || c == '_');
                    (!inside_a_name).then(|| literal(&code[at + call.len()..]))?
                })
            })
            .collect()
    }

    #[test]
    fn every_literal_key_has_a_translation() {
        let known: HashSet<&str> = TABLES.into_iter().flatten().map(|(key, _)| *key).collect();
        let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut missing = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("i18n.rs")
                {
                    let code = std::fs::read_to_string(&path)
                        .unwrap()
                        .replace("\r\n", "\n");
                    let unknown = keys(&code)
                        .into_iter()
                        .filter(|k| !known.contains(k.as_str()));
                    missing.extend(unknown.map(|k| format!("{}: {k:?}", path.display())));
                }
            }
        }
        assert!(missing.is_empty(), "sin traducir:\n{}", missing.join("\n"));
    }

    /// Los `{huecos}` de un texto, ordenados.
    fn holes(text: &str) -> Vec<&str> {
        let mut found: Vec<&str> = (text.split('{').skip(1))
            .filter_map(|rest| Some(rest.split_once('}')?.0))
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn translations_keep_the_holes_of_their_key() {
        for (key, translations) in TABLES.into_iter().flatten() {
            for text in translations {
                assert_eq!(holes(text), holes(key), "{key} → {text}");
            }
        }
    }

    #[test]
    fn translates_and_falls_back_to_the_key() {
        assert_eq!(translate("Guardar", Lang::En), "Save");
        assert_eq!(translate("Guardar", Lang::De), "Speichern");
        assert_eq!(translate("Guardar", Lang::Es), "Guardar");
        let unknown = "clave que no existe";
        assert_eq!(translate(unknown, Lang::Fr), unknown);
        assert_eq!(t(unknown), unknown);
        assert_eq!(fill("{a} y {b}", &[("a", "1"), ("b", "2")]), "1 y 2");
    }
}
