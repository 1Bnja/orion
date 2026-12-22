//! Orion: una terminal simple para Windows 11, macOS y Linux, escrita en Rust.
//!
//! Recorrido de los datos:
//!   teclado/mouse → `input` → shell (en un `pty`) → bytes → parser VT → `Term` (la grilla)
//!   → `app::render` la dibuja con egui, usando `colors`, `fonts` y la geometría de `grid`.
//!   Antes del parser, `blocks` saca las marcas OSC 133 y arma un bloque por comando.
//!   Cada pestaña (`app::session`) tiene su propia shell, grilla y bloques.

// En release, Orion es una app de ventana: sin esto, Windows abre una consola negra detrás.
// En debug la dejamos: ahí se ven los mensajes de `eprintln!`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agents;
mod app;
mod assistant;
mod backdrop;
mod blocks;
mod cli;
mod cli_models;
mod colors;
mod config;
mod file_graph;
mod fonts;
mod git;
mod git_graph;
mod git_ops;
mod grid;
mod i18n;
mod icon;
mod input;
mod links;
mod local_models;
mod logo;
mod orchestrator;
mod paths;
mod process;
mod project_map;
mod pty;
mod renderer;
mod update;
mod usage;
mod worktree;

fn main() -> Result<(), pty::Error> {
    if std::env::args_os().nth(1).is_some() {
        std::process::exit(cli::run_from_env());
    }

    // Tamaño inicial; se corrige en el primer frame, cuando ya sabemos cuánto mide la ventana.
    let grid = (80, 24);

    // Una app de ventana no tiene consola: si Orion se cae, el motivo queda en %APPDATA%\orion\crash.log.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(dir) = config::config_path().and_then(|p| Some(p.parent()?.to_path_buf())) {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("crash.log"), format!("{info}\n"));
        }
        default_hook(info);
    }));

    update::clean_up(); // borra el .exe viejo si venimos de una actualización
    let (settings, config_error) = config::load_settings();
    // Antes de abrir la ventana: el menú de Mac y los avisos ya salen en este idioma.
    i18n::apply_language(settings.language.as_deref());
    // Para saber qué se aplicó: útil al probar fuentes nuevas.
    if let Some(path) = config::config_path() {
        eprintln!("orion: config {}", path.display());
    }

    let window = config::load_window();
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Orion")
        .with_inner_size(window.size)
        .with_maximized(window.maximized)
        .with_min_inner_size(config::MIN_WINDOW)
        // El de la barra de tareas y la esquina de la ventana (el del .exe lo pone build.rs).
        .with_icon(eframe::egui::IconData {
            rgba: icon::render(64),
            width: 64,
            height: 64,
        })
        // Transparente: deja ver Mica o el acrílico (ver `backdrop`).
        .with_transparent(true);
    // Sin la barra del sistema: Orion dibuja la suya (ver `app::titlebar`).
    let viewport = if cfg!(target_os = "macos") {
        // En Mac la ventana conserva sus bordes (esquinas redondeadas, los círculos nativos,
        // el verde a pantalla completa) y el contenido de Orion ocupa también la barra de título.
        viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
    } else {
        viewport.with_decorations(false)
    };
    let started = std::rc::Rc::new(std::cell::Cell::new(false));
    let run = |gpu| {
        let (renderer, wgpu_options) = renderer::options(gpu);
        let options = eframe::NativeOptions {
            viewport: viewport.clone(),
            renderer,
            wgpu_options,
            ..Default::default()
        };
        let (settings, started) = (settings.clone(), started.clone());
        let config_error = config_error.clone();
        eframe::run_native(
            "Orion",
            options,
            Box::new(move |cc| {
                started.set(true);
                Ok(Box::new(app::Orion::new(cc, settings, config_error, grid)?))
            }),
        )
        // Con OpenGL, el error de eframe no se puede pasar entre hilos (no es `Send`): lo pasamos a texto.
        .map_err(|e| e.to_string())
    };

    // El motor de Configuración; ORION_RENDERER lo cambia sin tocar config.toml (por si uno se ve mal).
    let forced = std::env::var("ORION_RENDERER").ok();
    let choice = (forced.as_deref().and_then(renderer::find_gpu))
        .or_else(|| renderer::find_gpu(&settings.renderer))
        .unwrap_or(renderer::Gpu::Auto);
    let attempts = renderer::attempts(choice);
    for (i, &gpu) in attempts.iter().enumerate() {
        renderer::set_active(gpu);
        match run(gpu) {
            // No llegó ni a abrir la ventana (sin ese motor en este equipo): se prueba el siguiente.
            // eframe reusa el mismo bucle de eventos, así que se puede volver a llamar.
            Err(e) if !started.get() && i + 1 < attempts.len() => {
                eprintln!("orion: {} no pudo arrancar ({e})", gpu.name());
            }
            result => return Ok(result?),
        }
    }
    Ok(())
}
