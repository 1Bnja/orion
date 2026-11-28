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
- **La interfaz**, en [`src/app/`](src/app): `titlebar`, `sidebar`, `chrome`, `home`, `panes`,
  `session`, `render`, `settings` (+ `settings_agents`, `menu`, `macmenu`), `palette`,
  `overlay` (base de las ventanas flotantes), `project`, `review`.
- **Agentes**: [`agents.rs`](src/agents.rs) (perfiles, worktrees, el catálogo `PROVIDERS`),
  [`orchestrator.rs`](src/orchestrator.rs) (el plan y sus subtareas),
  [`local_models.rs`](src/local_models.rs), y la ventana en
  [`src/app/orchestrate/`](src/app/orchestrate) (`view`, `graph`, `cleanup`).
- **Git**: [`git_graph.rs`](src/git_graph.rs) (leer el grafo),
  [`git_ops.rs`](src/git_ops.rs) (operaciones), y la pestaña en `src/app/graph*.rs`.
- **Lo demás**: [`update.rs`](src/update.rs) (actualizador), [`scripts/`](scripts) (los paquetes
  de cada sistema), [`docs/agent-providers.md`](docs/agent-providers.md) (los CLIs y de dónde
  salen sus comandos), [`assets/`](assets).

Cuando el orquestador de Orion reparte una tarea, el planificador lee este archivo antes de
dividirla y cada subtarea arranca leyéndolo: es el único contexto que comparten todos los agentes,
así que lo que diga acá vale para todos.

## Convenciones

- **Idioma**: español en los comentarios, en los mensajes de commit y en los textos de la UI.
  Queda código viejo comentado en inglés; no hace falta traducirlo, pero lo nuevo va en español.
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
