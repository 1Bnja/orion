# AGENTS.md

El mapa del proyecto para los agentes que trabajan acá (y para cualquiera que recién llega).
Orion lanza varios agentes en paralelo: este archivo es lo que todos leen primero, así no hay
que explicarle lo mismo a cada uno.

## Qué es Orion

Una terminal en Rust para Windows 11, macOS y Linux, con el mismo código en los tres.
`eframe`/`egui` dibuja la ventana, `alacritty_terminal` interpreta la salida de la shell y
`portable-pty` la lanza. Sin servidor, sin plugins: un solo binario.

## Antes de entregar

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

Los tres corren en CI (`.github/workflows/ci.yml`) en Windows, macOS y Linux, y una advertencia
de clippy rompe el build. `cargo run` abre Orion para probarlo a mano.

## Estructura

Cada archivo abre con un comentario `//!` que dice qué hace y por qué está así: leelo antes de
tocarlo, es la documentación real.

- **Arranque**: [`src/main.rs`](src/main.rs) (su cabecera cuenta el recorrido de los datos),
  [`build.rs`](build.rs) (ícono y datos del `.exe` en Windows).
- **La terminal**: [`pty.rs`](src/pty.rs) (la shell), [`grid.rs`](src/grid.rs) (la grilla),
  [`blocks.rs`](src/blocks.rs) (bloques de comandos, marcas OSC 133),
  [`input.rs`](src/input.rs) (teclado y mouse → bytes), [`links.rs`](src/links.rs).
- **Cómo se ve**: [`colors.rs`](src/colors.rs) (temas), [`fonts.rs`](src/fonts.rs),
  [`renderer.rs`](src/renderer.rs) (wgpu o OpenGL), [`backdrop.rs`](src/backdrop.rs) (Mica,
  vibrancy), [`icon.rs`](src/icon.rs), [`logo.rs`](src/logo.rs).
- **Estado**: [`app.rs`](src/app.rs) (pestañas y el frame), [`config.rs`](src/config.rs)
  (`config.toml`, `projects.json`, `window.json`).
- **La interfaz**, en [`src/app/`](src/app): `titlebar`, `sidebar`, `agentbar` (la banda que
  separa la terminal del repo de las ramas de los agentes), `chrome`, `home`, `panes`,
  `session`, `render`, `settings` (+ `settings_agents`, `menu`, `macmenu`), `palette`,
  `overlay` (base de las ventanas flotantes), `project`, `review`.
- **Agentes**: [`agents.rs`](src/agents.rs) (perfiles, worktrees, el catálogo `PROVIDERS`),
  [`orchestrator.rs`](src/orchestrator.rs) (el plan y sus subtareas),
  [`local_models.rs`](src/local_models.rs), [`project_map.rs`](src/project_map.rs) (este archivo:
  buscarlo, generarlo y los punteros de cada CLI), y la ventana en
  [`src/app/orchestrate/`](src/app/orchestrate) (`view`, `graph`, `cleanup`).
- **Consumo**: [`usage.rs`](src/usage.rs) (tokens y costo, leídos de las sesiones que Claude Code
  y Codex guardan en disco).
- **Git**: [`git_graph.rs`](src/git_graph.rs) (leer el grafo),
  [`git_ops.rs`](src/git_ops.rs) (operaciones), y la pestaña en `src/app/graph*.rs`.
- **Lo demás**: [`update.rs`](src/update.rs) (actualizador), [`scripts/`](scripts) (los paquetes
  de cada sistema), [`docs/agent-providers.md`](docs/agent-providers.md) (los CLIs y de dónde
  salen sus comandos), [`assets/`](assets).
- **La landing**: [`site/`](site), en Astro (`npm run dev` adentro). Se publica en GitHub Pages
  con `.github/workflows/pages.yml`; la CI de Rust la ignora.

### Mapa de archivos

Lo escribe Orion y se pone al día desde la paleta («Actualizar el mapa del proyecto») o con
`cargo test write_map -- --ignored`. Solo cambia lo que hay entre los marcadores.

<!-- orion:mapa -->
<!-- Lo escribe Orion (paleta → «Actualizar el mapa del proyecto»): no lo edites a mano. -->

**raíz**

- `Cargo.toml`
- `README.md`
- `build.rs` — Se corre antes de compilar Orion: mete el ícono y los datos (nombre, versión, descripción) dentro del .exe, como "recursos" de Windows. Es…

**.cargo**

- `config.toml` — El runtime de C de Microsoft (vcruntime140.dll) va *dentro* del .exe

**.github/workflows**

- `ci.yml` — CI: en cada push y pull request, revisa que Orion compile, esté formateado, sin advertencias y con los tests en verde
- `claude-code-review.yml`
- `claude.yml`
- `release.yml` — Release: al subir un tag v* (ej. v0.1.0), compila Orion para Windows, macOS y Linux, arma los archivos y los publica juntos en una sola…
- `reviewer.yml`

**assets/agents**

- `README.md`

**assets/icons**

- `README.md`

**docs**

- `agent-providers.md` — Agentes y ejecutores

**scripts**

- `icon-png.ps1` — Arma assets/orion.png (el ícono que muestra el README) a partir del render de src/icon.rs
- `logo-svg.py` — Convierte el SVG de un logo al formato que lee Orion (src/logo.rs): un solo <path> blanco en un viewBox de 24×24, hecho solo de rectas…
- `package-linux.sh` — Arma Orion para Linux: target/dist/orion-<versión>-linux-x64.tar.gz (+ su SHA256)
- `package-macos.sh` — Arma la app de Orion para macOS: target/dist/orion-<versión>-macos.zip (+ su SHA256)
- `package.ps1` — Arma el zip portable de Orion: target\dist\orion-<versión>-windows-x64.zip (+ su SHA256)

**src**

- `agents.rs` — Perfiles de agente: una pestaña que lanza un comando (el agente), opcionalmente en un git worktree propio para que varios agentes trabajen…
- `app.rs` — La app: las pestañas, la configuración y lo que pasa en cada frame
- `assistant.rs` — Asistente de la terminal: cuando un comando falla y se lo pides (Cmd+I, o Ctrl+Shift+I), le pregunta a un modelo de lenguaje por qué y qué…
- `backdrop.rs` — Material detrás de la ventana: Mica (un tinte suave y casi sólido) o acrílico (desenfoca lo que hay detrás). Lo pinta el sistema: en…
- `blocks.rs` — Bloques de comandos: detectar las marcas OSC 133 que manda la shell y armar, para cada comando, qué se escribió, dónde está su salida, su…
- `colors.rs` — Colores: temas, paleta ANSI de 16/256 colores, truecolor y contraste mínimo
- `config.rs` — Configuración del usuario: leer y guardar %APPDATA%\orion\config.toml
- `file_graph.rs` — Motor de análisis de archivos y vínculos: recorre un repositorio (o carpeta), lee los archivos de código y documentación y construye un…
- `fonts.rs` — Fuentes: buscarlas en Windows y macOS, detectar las monoespaciadas y cargarlas en egui
- `git_graph.rs` — Datos para la pestaña "Grafo" (`app::graph`): las ramas y commits del repo, en filas con su carril y las líneas que bajan a la fila…
- `git_ops.rs` — Operaciones de git para la pestaña "Grafo". Devuelven `Ok` con lo que imprimió git o `Err` con su mensaje de error
- `grid.rs` — Geometría de la grilla: qué celdas se ven, cuántas caben y qué celda hay bajo el mouse
- `icon.rs` — El ícono de Orion, dibujado con código: la cara de un gato (Orion se llama por un gato) hecha con rectas, que guiña: un ojo cerrado (^) y…
- `input.rs` — Entrada → bytes para la shell: teclado, pegado, mouse y rueda (convenciones de xterm)
- `links.rs` — Links y rutas en la salida: Ctrl+clic (Cmd+clic en Mac) abre las URLs en el navegador y las rutas (`src/app.rs:42:5`, `app.ts(12,5)`) en el…
- `local_models.rs` — Modelos de Ollama y plantillas para ejecutarlos con agentes instalados
- `logo.rs` — El logo de cada agente: qué dibujo le toca y cómo se convierte en píxeles
- `main.rs` — Orion: una terminal simple para Windows 11, escrita en Rust
- `orchestrator.rs` — Orquestador: le das una tarea, Claude Code la divide en subtareas y elige un ejecutor para cada una; después Orion abre una pestaña de…
- `project_map.rs` — El mapa del proyecto que comparten los agentes: un `AGENTS.md` en la raíz del repo con la estructura al día y las convenciones de la casa
- `pty.rs` — Pseudo-terminal (ConPTY en Windows): lanzar la shell, leer su salida y responderle
- `renderer.rs` — Con qué dibuja Orion. Como Warp: wgpu sobre la API gráfica nativa de cada sistema (DirectX 12 en Windows, Metal en macOS), y OpenGL de…
- `shell_integration.ps1` — Integración de Orion con PowerShell
- `shell_integration.zsh` — Orion shell integration for zsh
- `update.rs` — Actualizador: busca una versión más nueva en GitHub Releases y la instala sin salir de Orion
- `usage.rs` — Consumo: cuántos tokens gastó cada agente y cuánto cuestan, leyendo lo que cada herramienta deja en disco, sin pedirle nada a ninguna API.…

**src/app**

- `agentbar.rs` — La banda del agente: una franja arriba de cada panel de agente (y de la terminal de un repo donde trabajan agentes), para que de un vistazo…
- `assist.rs` — El asistente en una pestaña. Cuando un comando falla no se pregunta nada todavía: a la derecha del prompt aparece, tenue, «⌘I Preguntar al…
- `chrome.rs` — Small pieces shared by Orion's own UI (the title bar and the sidebar): icons and text
- `file_graph.rs` — Vista interactiva del grafo de archivos (estilo Obsidian): simulación física force-directed con Barnes-Hut para proyectos grandes, cámara…
- `graph.rs` — La vista "Grafo": las ramas y los commits del repo, uno por fila, en cuatro columnas (refs, grafo, mensaje y fecha) que nunca se pisan
- `graph_actions.rs` — Las acciones de git de la pestaña Grafo: la barra de arriba, el panel de commit (WIP), los menús de clic derecho, la franja de conflictos y…
- `graph_panels.rs` — Los paneles de la pestaña Grafo: a la izquierda las refs del repo (ramas, tags, stashes y worktrees) y a la derecha el detalle del commit…
- `home.rs` — Empty home: the logo, the name and the quick actions with their shortcuts, shown when no terminal is open. Every color comes from the theme
- `macmenu.rs` — macOS: las opciones de Orion van en la barra de menú del sistema (la de la manzana), no en la ventana. Los atajos del menú (Cmd+Shift+T,…
- `menu.rs` — Ventana de configuración (Ctrl+, o Cmd+, en Mac, o clic derecho): el tema y elegir, agrandar y agregar fuentes
- `orchestrate.rs` — La ventana del orquestador: escribes la tarea, Claude Code la planifica en un hilo aparte, revisas y editas las subtareas, sus modelos y…
- `overlay.rs` — La base común de las ventanas flotantes (paleta y orquestador): el fondo atenuado, el panel con su sombra y su entrada animada, y las…
- `palette.rs` — Paleta de comandos (Ctrl+Shift+P; Cmd+Shift+P en Mac): buscar cualquier acción de Orion por su nombre
- `panes.rs` — Splits: la vista reparte la ventana entre varias pestañas, una por panel
- `project.rs` — La ventana de "Nuevo proyecto": un repo y uno o varios agentes, cada uno en su pestaña
- `render.rs` — Dibujar la terminal: celdas con sus colores y estilos, cursor, selección y mouse
- `review.rs` — La ventana "Ver cambios" de una pestaña con worktree: qué hizo el agente en su rama, y desde ahí fusionarla o descartarla
- `session.rs` — Una pestaña: su shell, su grilla, sus bloques y lo que pasa con el teclado adentro
- `settings.rs` — Ventana de configuración: una barra de secciones a la izquierda y los ajustes de la elegida a la derecha
- `settings_agents.rs` — La sección «Agentes» de Configuración: qué CLIs hay, cuáles usa el orquestador, los modelos de Ollama y un formulario para sumar un agente…
- `settings_assistant.rs` — La sección «Asistente» de Configuración: qué modelo sugiere arreglos cuando un comando falla, dónde está (Ollama o una API compatible con…
- `settings_usage.rs` — Edición de topes diarios. El borrador se valida entero antes de guardar los cambios
- `sidebar.rs` — The tab sidebar: the "new tab" button, one row per tab (grouped by repo), the saved projects and the version at the bottom. Its right edge…
- `titlebar.rs` — The title bar. Orion draws its own instead of the system one: the logo and the name on the left, the folder of the focused pane in the…
- `usage_panel.rs` — Vista del consumo de hoy. El resumen abre vistas acotadas por herramienta y modelo

**src/app/orchestrate**

- `cleanup.rs` — «Limpiar» un plan terminado: cierra las pestañas de sus agentes, borra sus worktrees y las ramas ya integradas, y olvida el plan. Nunca…
- `graph.rs` — La geometría del grafo de dependencias (al estilo `git log --graph`): qué líneas van en el margen izquierdo de las tarjetas y en qué…
- `view.rs` — Cómo se ve el orquestador: un panel por pasos (describir, revisar el plan, en marcha) y, con más de un proyecto, una fila de pestañas…

<!-- /orion:mapa -->

Cuando el orquestador de Orion reparte una tarea, el planificador lee este archivo antes de
dividirla y cada subtarea arranca leyéndolo: es el único contexto que comparten todos los agentes,
así que lo que diga acá vale para todos.

## Convenciones

- **Idioma**: español en los comentarios, en los mensajes de commit y en los textos de la UI.
  Queda código viejo comentado en inglés; no hace falta traducirlo, pero lo nuevo va en español.
- **Textos de la UI**: van por `t`/`tf` de [`src/i18n.rs`](src/i18n.rs) (su cabecera dice cómo); la
  clave es el texto en español y cada zona tiene su tabla en `src/i18n/`.
- **Comentarios**: cuentan el porqué y lo que no se ve en el código (un límite del sistema, una
  medida tomada a ojo); no repiten lo que la línea ya dice.
- **`ponytail:`** marca un límite conocido o una decisión tomada a propósito, con la alternativa
  si la hay: `ponytail: corre en el hilo de la ventana (git tarda poco); en repos enormes
  convendría un hilo aparte`. Es el rastro de deuda del proyecto: antes de cambiar algo así,
  buscá su `ponytail`; si dejás uno nuevo, escribilo igual.
- **Tests**: `#[cfg(test)] mod tests` al final del mismo archivo, no hay carpeta `tests/`. Nada
  que dependa de la red ni de un agente instalado; lo que es de un solo sistema se salta con
  `cfg`. No pongas items después de `mod tests`: clippy (`items_after_test_module`) lo rechaza.
- **Hilos**: la UI corre en el hilo de la ventana, y el git corto corre ahí mismo (cada caso con
  su `ponytail`). Lo que tarda —planificar con Claude Code, las operaciones de la pestaña Grafo,
  actualizar— va a un hilo aparte que avisa por un canal.
- **Dependencias**: son pocas y a propósito. Preguntá antes de sumar una.

## Commits y ramas

- Conventional commits en español y en minúscula: `feat:`, `fix:`, `docs:`, `test:`, `refactor:`.
  El título dice qué cambia; el cuerpo, por qué, en líneas de hasta ~80 caracteres.
- Si lo escribió un agente, al final va su `Co-Authored-By:`.
- Los agentes trabajan en su worktree, en una rama `orion/<tarea>-N`, y terminan con commit: sin
  commit, las subtareas que dependen de esa quedan bloqueadas.
- Los cambios entran a `main` por pull request, con squash.
- No pushees ni abras un PR si la persona no lo pidió.
