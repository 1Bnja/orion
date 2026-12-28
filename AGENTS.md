# AGENTS.md

The project map for the agents working here, and for anyone who has just arrived. Orion runs
several agents in parallel: this file is what all of them read first, so nobody has to be told the
same thing twice.

## What Orion is

A terminal written in Rust for Windows 11, macOS and Linux, with the same code on all three.
`eframe`/`egui` draws the window, `alacritty_terminal` interprets the shell's output and
`portable-pty` launches the shell (ConPTY on Windows). On top of the terminal it has an
orchestrator that splits a task into subtasks and runs each one in its own git worktree and branch,
a git graph, usage tracking and a terminal assistant. No server and no plugins: a single binary.

## Before you hand in

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

CI (`.github/workflows/ci.yml`) runs the same checks on Windows, macOS and Linux, and a clippy
warning breaks the build. `cargo run` opens Orion so you can try it by hand. The landing in `site/`
is outside the Rust CI.

## Structure

Every source file opens with a header comment that says what it does and why it is built that way.
Read it before you change the file: it is the real documentation.

- **Startup**: [`src/main.rs`](src/main.rs) (its header traces how the data flows),
  [`build.rs`](build.rs) (icon and version metadata inside the Windows `.exe`),
  [`.cargo/config.toml`](.cargo/config.toml) (static C runtime on Windows, so the portable zip runs
  without installing anything).
- **The terminal**: [`pty.rs`](src/pty.rs) (launches the shell and talks to it),
  [`grid.rs`](src/grid.rs) (grid geometry), [`blocks.rs`](src/blocks.rs) (command blocks, from the
  OSC 133 marks the shell sends), [`input.rs`](src/input.rs) (keyboard and mouse to bytes),
  [`links.rs`](src/links.rs) (Ctrl+click on URLs and `file:line` paths), and the shell integration
  scripts that emit those marks: [`shell_integration.ps1`](src/shell_integration.ps1),
  [`shell_integration.zsh`](src/shell_integration.zsh) and [`shell_integration.bash`](src/shell_integration.bash).
- **How it looks**: [`colors.rs`](src/colors.rs) (themes, the ANSI palette, truecolor, minimum
  contrast), [`fonts.rs`](src/fonts.rs), [`renderer.rs`](src/renderer.rs) (wgpu over DirectX 12 on
  Windows and Metal on macOS, OpenGL as fallback), [`backdrop.rs`](src/backdrop.rs) (Mica, acrylic,
  vibrancy), [`icon.rs`](src/icon.rs) (the app icon, drawn in code), [`logo.rs`](src/logo.rs) (the
  logo of each agent, from [`assets/agents`](assets/agents)).
- **State**: [`app.rs`](src/app.rs) (tabs, the frame, the `Orion` struct),
  [`config.rs`](src/config.rs) (`config.toml`, `projects.json` and `window.json` in the config
  folder; the user-facing reference is [`docs/configuration.md`](docs/configuration.md)).
- **The interface**, in [`src/app/`](src/app):
  - Window chrome: `titlebar` (Orion draws its own title bar), `sidebar` (tabs grouped by repository,
    with right-click rename and colour), `chrome` (icons and text shared by the title bar and the
    sidebar), `popmenu` (the rows of every action menu), `motion` (every animation: durations,
    easing, and "reduce motion"), `overlay` (the base of every floating window), `palette` (the
    command palette),
    `macmenu` (the macOS menu bar only), `home` (the empty start screen), `project` (New project),
    `restore` (reopens tabs on startup, also after a crash).
  - Settings: `settings` (sections on the left, the chosen one on the right), with `settings_agents`,
    `settings_assistant` and `settings_usage`, and `menu` (theme, font and size pickers).
  - Terminal panes: `session` (one tab: its shell, grid, blocks and keyboard), `panes` (splits, as a
    tree), `render` (draws a terminal: `render/grid_build` takes the snapshot of the grid,
    `render/grid_frame` is the contract both renderers read, and the grid is drawn by
    `paint_grid_egui` or on the GPU by `render/gpu`, with wgpu; `render/frame_cost`,
    `render/golden` (egui regression hashes) and `render/gpu/cost` measure them), `frame_stats`
    (`ORION_FRAME_STATS=1`), `agentbar` (the band above each agent pane), `assist` (the assistant's
    hint and card inside a tab).
  - Views: `review` ("View changes" of a worktree tab: merge it or discard it), `usage_panel`
    (today's usage).
  - Git graph: `graph` (rows and lanes), `graph_actions` (action bar, WIP commit panel, context
    menus, PR form), `graph_panels` (refs on the left, commit detail on the right).
  - File map: `file_graph` (the interactive view) and `file_graph/sim` (its physics, Barnes–Hut for
    big projects).
  - Orchestrator tab: `orchestrate` (state and actions; one orchestrator per project, each shown in
    its own tab, `Content::Orchestrate`), with `orchestrate/view` (only draws: the requests come
    back as an `Intent`, applied by `orchestrate_tab`), `orchestrate/review` ("Review changes" for
    one subtask),
    `orchestrate/graph` (the geometry of the dependency lines) and `orchestrate/cleanup` ("Clean up"
    a finished plan).
- **Agents**: [`agents.rs`](src/agents.rs) (agent profiles and the `PROVIDERS` catalog of CLIs),
  [`worktree.rs`](src/worktree.rs) (git worktrees: create, merge, integrate, delete; runs
  `.orion/setup` once after creating one), [`orchestrator.rs`](src/orchestrator.rs) (plan, rounds and
  subtasks; the planners run headless with the CLI you have and only read the repo),
  [`orchestrator/catalog.rs`](src/orchestrator/catalog.rs) (planners and executors, and what is
  installed), [`orchestrator/launch.rs`](src/orchestrator/launch.rs) (starts a subtask: its worktree
  with its dependencies' branches, its command, its check),
  [`cli_models.rs`](src/cli_models.rs) (the models each CLI offers),
  [`local_models.rs`](src/local_models.rs) (Ollama models and templates),
  [`file_graph.rs`](src/file_graph.rs) (reads the files and their links for the orchestrator and the
  map, with its incremental cache in `file_graph/cache.rs` and pure queries in `file_graph/query.rs`;
  no egui here), and [`project_map.rs`](src/project_map.rs) (this file: find it, generate it,
  write the pointers).
- **Usage**: [`usage.rs`](src/usage.rs) (tokens and cost, read from the session files that Claude
  Code and Codex leave on disk; daily limits).
- **Assistant**: [`assistant.rs`](src/assistant.rs) (suggests a fix when a command fails, through
  Ollama or any OpenAI-compatible API; the fix is typed, never run), with `app/assist` and
  `app/settings_assistant`.
- **Git**: [`git.rs`](src/git.rs) (the one place that runs git, so it never waits on a credential or
  an editor), [`git_graph.rs`](src/git_graph.rs) (reads the graph),
  [`git_ops.rs`](src/git_ops.rs) (operations), and the tab in `src/app/graph*.rs`.
- **The rest**: [`update.rs`](src/update.rs) (self-update from downloads.orioncat.app),
  [`i18n.rs`](src/i18n.rs) (languages), [`process.rs`](src/process.rs) (launches programs without a
  console window), [`paths.rs`](src/paths.rs) (compares paths written in different ways),
  [`scripts/`](scripts) (packaging for each platform, and the icon and logo generators),
  [`docs/`](docs) (the configuration reference and the CLI providers), [`assets/`](assets),
  [`site/`](site) (the landing, in Astro, published to GitHub Pages; Rust CI ignores it),
  [`.github/workflows/`](.github/workflows) (CI, release, Pages, and the Claude and reviewer
  workflows), [`CHANGELOG.md`](CHANGELOG.md), [`LICENSE`](LICENSE) (MIT).

### In the repositories Orion works with

Orion reads these files from the project it is running in:

- `.orion/instructions.md`: rules added to every subtask (such as "run the tests").
- `.orion/setup`: a command that runs once in every new worktree (installing dependencies, copying
  a `.env`).
- `.orion/check`: a check that runs before a subtask's changes go to review.
- `.orion/run`: the command that the "Test" button types into a subtask's terminal.
- `.worktreeinclude`: git-ignored files to copy into new worktrees, such as `.env`.

Worktrees live in `.orion/worktrees/<task>-N`, on branches named `orion/<task>-N`.

### Dependency graph cache and CLI

Orion caches each repository's dependency graph centrally under `config::data_file("graphs")`
(`graphs/<id>.json` and `graphs/index.json` in Orion's data folder, never inside the repository).
Reloads reuse unchanged files by `(size, mtime)` and incrementally re-parse modified ones.

From the terminal, agents and users can inspect the cached graph with the `orion graph` subcommand:

- `orion graph query <file>`: incoming and outgoing dependencies of a file without scanning the
  whole repo.
- `orion graph summary`: totals, top hubs and folder-to-folder dependencies.
- `orion graph path <from> <to>`: shortest directed dependency path between two files.
- `orion graph refresh`: rebuild or incrementally update the cached graph for the current repo.
- `orion graph list` / `orion graph clear`: list or clear cached graphs.

## Project map

Orion writes the block between the markers below and refreshes it from the command palette
("Update the project map") or with `cargo test write_map -- --ignored`. Only that block changes; the
rest of the file is written by people.

<!-- orion:mapa -->
<!-- Orion writes this (palette → "Update the project map"): don't edit it by hand. -->

**root**

- `CHANGELOG.md` — Changelog
- `Cargo.toml`
- `README.md`
- `build.rs` — Se corre antes de compilar Orion: mete el ícono y los datos (nombre, versión, descripción) dentro del .exe, como "recursos" de Windows. Es…

**.cargo**

- `config.toml` — El runtime de C de Microsoft (vcruntime140.dll) va *dentro* del .exe

**.github/workflows**

- `ci.yml` — CI: en cada PR a develop, revisa que Orion compile, esté formateado, sin advertencias y con los tests en verde
- `claude.yml`
- `main-source.yml` — Los PR hacia main solo pueden salir de develop (check obligatorio en el ruleset de main)
- `pages.yml` — Pages: compila la landing (site/, Astro) y la publica en https://orioncat.app (dominio en Settings → Pages; el DNS está en Cloudflare)
- `release.yml` — Release: al subir un tag v* (ej. v0.1.0), compila Orion para Windows, macOS y Linux, arma los archivos y los publica juntos en una sola…

**assets/agents**

- `README.md`

**assets/icons**

- `README.md`

**docs**

- `agent-providers.md` — Agents and executors
- `configuration.md` — Configuration reference
- `ctrl-c-y-sesion-informe.md` — Report: Ctrl+C closing Orion, and restoring tabs after a crash
- `estructura-informe.md` — Structure report
- `qa-informe.md` — QA report: bugs, gaps and improvements

**scripts**

- `icon-png.ps1` — Arma assets/orion.png (el ícono que muestra el README) a partir del render de src/icon.rs
- `logo-svg.py` — Convierte el SVG de un logo al formato que lee Orion (src/logo.rs): un solo <path> blanco en un viewBox de 24×24, hecho solo de rectas…
- `package-linux.sh` — Arma Orion para Linux: target/dist/orion-<versión>-linux-x64.tar.gz (+ su SHA256)
- `package-macos.sh` — Arma la app de Orion para macOS: target/dist/orion-<versión>-macos.zip (+ su SHA256)
- `package.ps1` — Arma el zip portable de Orion: target\dist\orion-<versión>-windows-x64.zip (+ su SHA256)

**site**

- `package-lock.json`
- `package.json`

**site/src**

- `i18n.ts` — Los textos de la landing en cada idioma. El inglés es el principal (va en /), el español en /es/

**site/src/scripts**

- `git.ts` — La escena del grafo de git, atada al scroll. Al llegar se fija en pantalla y cuenta tres cosas seguidas: 1. el título, sobre el grafo…
- `hero.ts` — La animación del inicio, con GSAP. Un solo momento orquestado: aparece el logo, el título entra por líneas, después el resto, y abajo se…

**src**

- `agents.rs` — Perfiles de agente: una pestaña que lanza un comando (el agente), opcionalmente en un git worktree propio para que varios agentes trabajen…
- `app.rs` — La app: las pestañas, la configuración y lo que pasa en cada frame
- `assistant.rs` — Asistente de la terminal: cuando un comando falla y se lo pides (Cmd+I, o Ctrl+Shift+I), le pregunta a un modelo de lenguaje por qué y qué…
- `backdrop.rs` — Material detrás de la ventana: Mica (un tinte suave y casi sólido) o acrílico (desenfoca lo que hay detrás). Lo pinta el sistema: en…
- `blocks.rs` — Bloques de comandos: detectar las marcas OSC 133 que manda la shell y armar, para cada comando, qué se escribió, dónde está su salida, su…
- `cli.rs` — Interfaz de línea de comandos de Orion (`orion graph ...`)
- `cli_models.rs` — Los modelos que ofrece cada CLI de agente, para elegirlos por nombre en el orquestador
- `colors.rs` — Colores: temas, paleta ANSI de 16/256 colores, truecolor y contraste mínimo
- `config.rs` — Configuración del usuario: leer y guardar `orion/config.toml`, en la carpeta de configuración del sistema (en Windows, %APPDATA%)
- `file_graph.rs` — Motor de análisis de archivos y vínculos: recorre un repositorio (o carpeta), lee los archivos de código y documentación y construye un…
- `fonts.rs` — Fuentes: buscarlas en Windows y macOS, detectar las monoespaciadas y cargarlas en egui
- `git.rs` — Correr git: un solo lugar para decidir que nunca se queda esperando una clave o un editor
- `git_graph.rs` — Datos para la pestaña "Grafo" (`app::graph`): las ramas y commits del repo, en filas con su carril y las líneas que bajan a la fila…
- `git_ops.rs` — Operaciones de git para la pestaña "Grafo". Devuelven `Ok` con lo que imprimió git o `Err` con su mensaje de error
- `grid.rs` — Geometría de la grilla: qué celdas se ven, cuántas caben y qué celda hay bajo el mouse
- `i18n.rs` — Idiomas de la interfaz
- `icon.rs` — El ícono de Orion, dibujado con código: la cara de un gato (Orion se llama por un gato) hecha con rectas, que guiña: un ojo cerrado (^) y…
- `input.rs` — Entrada → bytes para la shell: teclado, pegado, mouse y rueda (convenciones de xterm)
- `links.rs` — Links y rutas en la salida: Ctrl+clic (Cmd+clic en Mac) abre las URLs en el navegador y las rutas (`src/app.rs:42:5`, `app.ts(12,5)`) en el…
- `local_models.rs` — Modelos de Ollama y plantillas para ejecutarlos con agentes instalados
- `logo.rs` — El logo de cada agente: qué dibujo le toca y cómo se convierte en píxeles
- `main.rs` — Orion: una terminal simple para Windows 11, macOS y Linux, escrita en Rust
- `orchestrator.rs` — Orquestador: le das una tarea, Claude Code la divide en subtareas y elige un ejecutor para cada una; después Orion abre una pestaña de…
- `paths.rs` — Comparar rutas escritas de distinta forma (barras, mayúsculas, barra al final)
- `process.rs` — Lanzar programas desde una app de ventana: lo usa todo lo que corre git, curl o un CLI
- `project_map.rs` — El mapa del proyecto que comparten los agentes: un `AGENTS.md` en la raíz del repo con la estructura al día y las convenciones de la casa
- `pty.rs` — Pseudo-terminal (ConPTY en Windows): lanzar la shell, leer su salida y responderle
- `renderer.rs` — Con qué dibuja Orion. Como Warp: wgpu sobre la API gráfica nativa de cada sistema (DirectX 12 en Windows, Metal en macOS), y OpenGL de…
- `shell_integration.bash` — Integración de Orion con bash: las mismas marcas OSC 133 que shell_integration.zsh
- `shell_integration.ps1` — Integración de Orion con PowerShell
- `shell_integration.zsh` — Orion shell integration for zsh
- `update.rs` — Actualizador: busca una versión más nueva en downloads.orioncat.app y la instala sin salir de Orion
- `usage.rs` — Consumo: cuántos tokens gastó cada agente y cuánto cuestan, leyendo lo que cada herramienta deja en disco, sin pedirle nada a ninguna API.…
- `worktree.rs` — Git y worktrees: dónde trabaja cada agente (`.orion/worktrees/<tarea>-N`, rama `orion/…`) y cómo se fusiona, integra o borra su trabajo.…

**src/app**

- `agentbar.rs` — La banda del agente: una franja arriba de cada panel de agente (y de la terminal de un repo donde trabajan agentes), para que de un vistazo…
- `assist.rs` — El asistente en una pestaña. Cuando un comando falla no se pregunta nada todavía: a la derecha del prompt aparece, tenue, «⌘I Preguntar al…
- `chrome.rs` — Small pieces shared by Orion's own UI (the title bar and the sidebar): icons and text
- `file_graph.rs` — Vista interactiva del grafo de archivos (estilo Obsidian): simulación física force-directed con Barnes-Hut para proyectos grandes, cámara…
- `frame_stats.rs` — Diagnóstico de frames en la app real: con `ORION_FRAME_STATS=1`, cada 5 segundos Orion imprime cuántos frames dibujó y cuánta CPU le…
- `graph.rs` — La vista "Grafo": las ramas y los commits del repo, uno por fila, en cuatro columnas (refs, grafo, mensaje y fecha) que nunca se pisan
- `graph_actions.rs` — Las acciones de git de la pestaña Grafo: la barra de arriba, el panel de commit (WIP), los menús de clic derecho, la franja de conflictos y…
- `graph_panels.rs` — Los paneles de la pestaña Grafo: a la izquierda las refs del repo (ramas, tags, stashes y worktrees) y a la derecha el detalle del commit…
- `home.rs` — El inicio vacío: lo que se ve cuando no hay ninguna terminal abierta. Va al estilo de las pantallas de inicio de Linear, Zed o Claude: el…
- `macmenu.rs` — macOS: las opciones de Orion van en la barra de menú del sistema (la de la manzana), no en la ventana. Los atajos del menú (Cmd+Shift+T,…
- `menu.rs` — Ventana de configuración (Ctrl+, o Cmd+, en Mac, o clic derecho): el tema y elegir, agrandar y agregar fuentes
- `motion.rs` — El movimiento de la interfaz: una sola base para todo lo que se anima (la barra lateral, las carpetas, los menús, el cambio de pestaña),…
- `orchestrate.rs` — El orquestador, en su pestaña: escribes la tarea, Claude Code la planifica en un hilo aparte, revisas y editas las subtareas, sus modelos y…
- `overlay.rs` — La base común de las ventanas flotantes (paleta, nuevo proyecto, ver cambios y los diálogos del Grafo): el fondo atenuado, el panel con su…
- `palette.rs` — Paleta de comandos (Ctrl+Shift+P; Cmd+Shift+P en Mac): buscar cualquier acción de Orion por su nombre
- `panes.rs` — Splits: la vista reparte su espacio entre varias pestañas, una por panel (cada hoja es el `id` de una pestaña; ver `Orion::view`)
- `popmenu.rs` — Los menús de Orion (clic derecho, «+», desplegables con acciones): una sola fila para todos, con su ícono en una columna, el texto en otra…
- `project.rs` — La ventana de "Nuevo proyecto": un repo y uno o varios agentes, cada uno en su pestaña
- `render.rs` — Dibujar la terminal: celdas con sus colores y estilos, cursor, selección y mouse
- `restore.rs` — Volver a abrir las pestañas al abrir Orion, también después de un cierre inesperado
- `review.rs` — La ventana "Ver cambios" de una pestaña con worktree: qué hizo el agente en su rama, y desde ahí fusionarla o descartarla
- `session.rs` — Una pestaña: su shell, su grilla, sus bloques y lo que pasa con el teclado adentro
- `settings.rs` — Ventana de configuración: una barra de secciones a la izquierda y los ajustes de la elegida a la derecha
- `settings_agents.rs` — La sección «Agentes» de Configuración: qué CLIs hay, cuáles usa el orquestador, los modelos de Ollama y un formulario para sumar un agente…
- `settings_assistant.rs` — La sección «Asistente» de Configuración: qué modelo sugiere arreglos cuando un comando falla, dónde está (Ollama o una API compatible con…
- `settings_usage.rs` — Edición de topes diarios. El borrador se valida entero antes de guardar los cambios
- `sidebar.rs` — The tab sidebar: the "new tab" button, one row per tab (grouped by repo), the saved projects and the version at the bottom. Its right edge…
- `titlebar.rs` — La barra de título. Orion dibuja la suya en vez de la del sistema, al estilo de Claude Code, Zed o VS Code: a la izquierda el botón de la…
- `usage_panel.rs` — Vista del consumo de hoy. El resumen abre vistas acotadas por herramienta y modelo

**src/app/file_graph**

- `sim.rs` — La física del mapa de archivos: repulsión (con Barnes-Hut en grafos grandes), resortes y gravedad. No dibuja nada; de egui solo usa los…

**src/app/orchestrate**

- `cleanup.rs` — «Limpiar» un plan terminado: cierra las pestañas de sus agentes, borra sus worktrees y las ramas ya integradas, y olvida el plan. Nunca…
- `graph.rs` — La geometría del grafo de dependencias (al estilo `git log --graph`): qué líneas van a la izquierda de las tarjetas y por qué carril. No…
- `review.rs` — «Revisar cambios»: la vista grande de lo que hizo el agente de una subtarea, para validarlo antes de aprobarlo. A la izquierda sus commits…
- `view.rs` — Cómo se ve el orquestador en su pestaña, que ocupa toda la ventana. La tarea se escribe en una caja centrada (con lo adjuntado, el equipo y…

**src/app/render**

- `frame_cost.rs` — Cuánto le cuesta a la CPU un frame de la terminal, medido sin ventana
- `golden.rs` — La red de seguridad del dibujo con egui: los triángulos exactos de unas pantallas fijas
- `gpu.rs` — La grilla de la terminal dibujada en la GPU: una instancia por cosa que se ve (fondo, bloque, glifo, línea) en un buffer persistente, un…
- `grid_build.rs` — La foto de la grilla (`GridFrame`) a partir del `Term`: qué filas se ven, dónde va cada una y cómo se ve cada celda, con los colores ya…
- `grid_frame.rs` — Lo que muestra la grilla de la terminal en un frame, ya resuelto: el contrato entre quien lee el `Term` y quien lo dibuja

**src/app/render/gpu**

- `atlas.rs` — Un atlas de glifos: una textura de la GPU con su copia en la CPU, repartida en estantes
- `compare.rs` — La prueba de que la GPU dibuja lo mismo que egui: el mismo `GridFrame` por los dos caminos, a una textura fuera de pantalla con el mismo…
- `cost.rs` — Cuánto cuesta un frame de la grilla en la GPU, con los mismos escenarios y pantallas que `render::frame_cost` (la línea base del camino de…
- `glyphs.rs` — De dónde salen los glifos: un `epaint::Fonts` propio, con las mismas fuentes y opciones que el `egui::Context`, y lo que dibuja copiado a…
- `headless.rs` — Lo que comparten los tests de la GPU: un dispositivo de wgpu sin ventana, un `egui::Context` con las fuentes de Orion, la grilla dibujada…
- `pane.rs` — Lo que la GPU guarda de un panel (un split): las instancias de cada fila en un buffer persistente, y qué subir en cada frame
- `pipeline.rs` — El pipeline de wgpu de la grilla: un solo shader (`grid.wgsl`) y un solo tipo de instancia para todo lo que tiene la grilla, así cada panel…
- `row.rs` — Una fila de la grilla convertida en instancias: lo que la GPU dibuja, con la misma geometría que sale de teselar las formas de…

**src/file_graph**

- `cache.rs` — Caché centralizado e incremental del grafo de archivos
- `layout.rs` — Persistencia por proyecto de las posiciones manuales (nodos fijados) del mapa de archivos
- `query.rs` — Consultas puras sobre un `FileGraph` ya cargado

**src/i18n**

- `agents.rs` — Traducciones de la zona `agents`. Cómo se usa: ver `i18n`
- `git.rs` — Traducciones de la zona `git`. Cómo se usan: ver `i18n`
- `settings.rs` — Traducciones de Configuración (`app::settings`) y palabras comunes. Cómo se usan: ver `i18n`
- `ui.rs` — Traducciones de la zona `ui`. Cómo se usan: ver `i18n`

**src/orchestrator**

- `catalog.rs` — Qué hay para planificar y ejecutar: los planificadores de cada CLI y el catálogo de ejecutores, con lo que está instalado y lo que no
- `launch.rs` — Poner en marcha una subtarea y comprobar lo que dejó: su worktree (con las ramas de sus dependencias), la tarea que le deja en…

<!-- /orion:mapa -->

When Orion's orchestrator splits a task, the planner reads this file before splitting it, and each
subtask starts by reading it too. It is the only context all the agents share, so what it says
applies to all of them.

## Conventions

- **Language**: documentation (Markdown files) is written in English. Code comments, commit messages
  and UI keys stay in Spanish, as they always have. Text that Orion generates for the agents, such as
  this file's skeleton and the pointers, is in English.
- **UI text**: goes through `t` and `tf` in [`src/i18n.rs`](src/i18n.rs) (its header explains how).
  The key is the Spanish text itself. Each area has its own table in `src/i18n/` (`agents`, `git`,
  `settings`, `ui`) with the English, Portuguese, French and German versions. A key cannot be in two
  tables (a test checks it). Use `tf` for `{name}` placeholders: `format!` cannot build a key, because
  `t` takes a `&'static str`.
- **Comments**: say why, and what the code cannot show (a system limit, a value measured by eye).
  Don't repeat what the line already says.
- **`ponytail:`** marks a known limit or a deliberate decision, with the alternative when there is
  one, for example: `ponytail: corre en el hilo de la ventana (git tarda poco); en repos enormes
  convendría un hilo aparte`. It is the project's trail of debt: before changing something marked
  this way, search for its `ponytail`, and if you leave a new one, write it too.
- **Tests**: `#[cfg(test)] mod tests` goes at the end of the same file; there is no `tests/` folder.
  Nothing may depend on the network or on an installed agent, and platform-specific tests are
  skipped with `cfg`. Never put items after `mod tests`: clippy (`items_after_test_module`) rejects
  it. Ignored tests run with `-- --ignored`.
- **Threads**: the UI runs on the window thread, and short git calls run there too (each with its
  `ponytail`). Anything slow (planning with Claude Code, the Graph's operations, updating) runs on a
  separate thread that reports back through a channel.
- **Running programs**: start git through `git.rs` and other programs through `process.rs`, so no
  console window appears and nothing waits for a prompt.
- **Dependencies**: few and deliberate (see [`Cargo.toml`](Cargo.toml)). Ask before adding one.

## Commits and branches

- Conventional commits, written in Spanish and in lowercase: `feat:`, `fix:`, `docs:`, `test:`,
  `refactor:`. The title says what changes; the body says why, in lines of about 80 characters.
- If an agent wrote the commit, its `Co-Authored-By:` line goes at the end.
- Agents work in their own worktree, on a branch `orion/<task>-N`, and finish with a commit: without
  a commit, the subtasks that depend on it stay blocked. Integrating a finished plan merges its
  branches, in rounds, into a new `feat/…` branch.
- Changes reach `main` through a pull request, squash-merged.
- Don't push or open a PR unless the person asked for it.
