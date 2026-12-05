# Informe de estructura

Revisión de la organización de Orion (módulos, archivos, llamadas y dependencias internas) sobre
`main` en `6dec151`. Es un informe: no cambia código. Cada propuesta dice qué mover o unificar,
dónde, qué se gana, qué se arriesga y cuánto trabajo es. Al final hay un orden sugerido y qué se
puede hacer en paralelo.

**Tamaños**: S = menos de 1 h y un diff chico; M = medio día; L = más de un día o muchos archivos.
**Bloqueado** = toca `src/app.rs`, `src/app/orchestrate.rs` o `src/app/orchestrate/cleanup.rs`,
que hoy edita «Cierre instantáneo de pestañas»: conviene hacerlo después de que esa rama entre a
`main`.

## Resumen priorizado

| # | Propuesta | Valor | Riesgo | Tamaño | ¿Paralelo? |
|---|-----------|-------|--------|--------|------------|
| 1 | Poner al día «Estructura» y el mapa de `AGENTS.md` | alto | nulo | S | sí |
| 2 | Un solo runner de git (`agents::git` + `git_ops::command`) y sacar `update::quiet` del actualizador | alto | bajo | S–M | sí (no toca archivos bloqueados) |
| 3 | Descartar una subtarea con `agents::discard_worktree` (posible bug) | alto | bajo | S | bloqueado |
| 4 | Helper `background(ctx, f) -> Receiver<T>` para hilo+canal | medio | bajo | S (+ adopción gradual) | sí, por archivo |
| 5 | Unificar la carga de modelos de Ollama de Configuración | medio | bajo | S | sí |
| 6 | Un `same_path_key` compartido (hoy está dos veces) | medio | bajo | S | parcial (bloqueado en `app.rs`) |
| 7 | `config::data_file(nombre)` para los `.json` junto a `config.toml` | medio | bajo | S | parcial |
| 8 | Quitar `#![allow(dead_code)]` viejos (`git_ops`, `chrome::Icon`) | bajo | nulo | S | sí |
| 9 | Sacar de `app.rs`: `tab.rs`, `view.rs` (vista y arrastre), `launch.rs` (agentes y worktrees) | alto | medio | M cada uno | bloqueado; entre sí, en serie |
| 10 | Partir `agents.rs` en catálogo (`agents.rs`) y worktrees (`worktree.rs`) | medio | bajo | M | sí, después de 2 |
| 11 | Partir `orchestrator.rs` en `orchestrator/{catalog,launch}.rs` | medio | bajo | M | sí |
| 12 | Partir `app/orchestrate.rs`: `orchestrate/{run,store}.rs` | medio | medio | M | bloqueado |
| 13 | `app/graph*.rs` → `app/graph.rs` + `app/graph/{actions,panels}.rs` | bajo | bajo | S (solo mover) | sí, pero choca con cualquiera que edite el Grafo |
| 14 | Sacar la simulación de `app/file_graph.rs` a un módulo sin egui | medio | bajo | M | sí |
| 15 | Bajar visibilidad (`pub` → `pub(crate)`/privado) | bajo | nulo | S | sí, por archivo |
| 16 | Tests: ver la sección «Tests» | medio | nulo | S cada uno | sí |

Lo de más valor con menos riesgo: 1, 2, 3, 5 y 8. Los cortes grandes de archivos (9, 12) dan
el mayor alivio pero esperan a que se libere `app.rs`.

---

## 1. `AGENTS.md` desactualizado

La sección «Estructura» no nombra varios módulos que existen y el mapa generado se quedó atrás:

- **Faltan en «Estructura»**: `src/i18n.rs` y `src/i18n/` (solo aparecen en Convenciones),
  `src/cli_models.rs`, `src/assistant.rs` (+ `app/assist.rs`, `app/settings_assistant.rs`),
  `src/file_graph.rs` (+ `app/file_graph.rs`), y en `src/app/` también `settings_usage` y
  `usage_panel`.
- **Faltan en el mapa** (entre `<!-- orion:mapa -->`): `cli_models.rs`, `i18n.rs`, `src/i18n/*`.
  Se arregla corriendo `cargo test write_map -- --ignored`, no a mano.
- Cabeceras que quedaron viejas: `main.rs` dice «para Windows 11» (hoy son tres sistemas);
  `config.rs` dice `%APPDATA%\orion\config.toml` (en Mac y Linux es otra carpeta); el comentario
  de `git_ops.rs` dice «Todavía nada llama a este módulo» y lo usa todo el Grafo.

**Propuesta**: en «Estructura», sumar una línea **Asistente** (`assistant.rs` → `app/assist`,
`app/settings_assistant`), sumar `file_graph.rs` a **Git**/**Agentes** como «el mapa de archivos y
sus vínculos (lo usan el orquestador y la pestaña Mapa)», `cli_models.rs` a **Agentes**,
`i18n.rs` a **Estado** y `settings_usage`/`usage_panel` a **Consumo**. Explicar en una frase la
convención que ya se usa y no está escrita: **la lógica vive en `src/x.rs` y su ventana en
`src/app/`** (`orchestrator` → `orchestrate`, `assistant` → `assist`, `git_graph`/`git_ops` →
`graph*`, `file_graph` → `app/file_graph`, `usage` → `usage_panel`).

- Archivos: `AGENTS.md`, cabeceras de `src/main.rs`, `src/config.rs`, `src/git_ops.rs`.
- Riesgo: nulo. Tamaño: S. Paralelo: sí (es el único texto que no edita nadie más; las cabeceras
  son una línea cada una).

## 2. Lógica duplicada

### 2.1 Dos maneras de correr git (y el helper de procesos vive en el actualizador)

Hoy hay dos runners con reglas distintas:

| | `agents::git` (`src/agents.rs:401`) | `git_ops::command`/`output` (`src/git_ops.rs:48`) |
|---|---|---|
| Lo usan | `agents`, `git_graph` (11 llamadas), `graph_actions`, `orchestrate`, tests | solo `git_ops` |
| `GIT_TERMINAL_PROMPT=0`, `GIT_EDITOR=true`, stdin nulo | **no** | sí |
| Salida | recortada (`trim`) | tal cual (+ stderr aparte) |
| Mensajes | en español fijo («no encuentro git») | por `tf` |

Además hay tres `quiet("git")` a mano: `file_graph.rs:148` (`ls-files -z`), `usage.rs:761`, y
el propio `git_ops`. Y `update::quiet` (crear un proceso sin ventana de consola en Windows) lo
usan 12 archivos que no tienen nada que ver con el actualizador (`agents`, `assistant`,
`links`, `local_models`, `orchestrator`, `git_ops`, `file_graph`, `usage`…).

**Propuesta** (sin reescribir llamadas):

1. Mover `quiet` (y `CURL`) de `update.rs` a un módulo chico `src/process.rs`; dejar en `update`
   un `use crate::process::quiet`. Las llamadas cambian solo el camino.
2. Crear `src/git.rs` con `git(dir, args) -> Result<String, String>` (el de hoy de `agents`, con el
   entorno no interactivo de `git_ops::command`) y `git_raw(dir, args) -> Command` para los que
   necesitan bytes (`ls-files -z`) o stdout sin recortar (`git_graph.rs:370` lo anota en un
   `ponytail`). `agents::git` queda como reexport (`pub(crate) use crate::git::git;`) hasta que
   se vayan cambiando las llamadas, así nadie tiene que tocar archivos bloqueados.
3. `git_ops::command` pasa a ser `git::git_raw` + sus mensajes.

- Beneficio: un solo lugar donde decidir «git nunca se queda esperando una clave»; hoy un
  `agents::git` contra un remoto con credenciales podría colgar el hilo que lo llama.
- Riesgo: bajo. Cuidado con el `trim`: `agents::git` recorta y hay código que depende de eso.
  Mantener el comportamiento de cada función tal cual.
- Tamaño: S para (1), M para (2)+(3). Paralelo: sí, no toca archivos bloqueados si se usa el
  reexport.

### 2.2 Borrar worktrees y ramas: cuatro caminos parecidos

`agents.rs` ya tiene las primitivas (`remove_worktree` seguro y con reintentos,
`discard_worktree` con `--force`, `delete_if_integrated`, `free_branch`, `delete_merged`). Pero
quienes las llaman repiten la parte de «cerrar primero las pestañas que tienen una shell adentro»:

- `Orion::discard_tab` (`src/app.rs:1402`): cierra pestañas del worktree y llama a
  `discard_worktree`.
- `Orion::discard` del orquestador (`src/app/orchestrate.rs:1428`): cierra pestañas del worktree
  y hace `remove_worktree` **+** `git branch -D` a mano.
- `clean_plan` (`src/app/orchestrate/cleanup.rs:152`) y `close_tab` (`src/app.rs:1261`):
  `remove_worktree`.
- `git_ops::delete_branch` y `agents` (`branch -D`) son la misma operación con dos runners.

**Posible bug** en `orchestrate.rs:1451`: `remove_worktree` ya borra la rama si está integrada y
devuelve `Ok(true)`; el `branch -D` siguiente falla entonces («rama no encontrada») y el usuario
ve «No pude descartar…» aunque se descartó, y la subtarea no queda marcada como bloqueada.
Además `remove_worktree` no usa `--force`: con cambios sin commitear el descarte falla, cuando
el comentario de la función dice que borra «aunque no esté fusionada». `agents::discard_worktree`
hace exactamente lo que el comentario promete.

**Propuesta**: (a) en `orchestrate.rs` usar `agents::discard_worktree(&repo, &tree, &branch)`;
(b) un método `Orion::close_tabs_in(worktree: &Path)` (el bucle de `same_path_key` + `remove_tab`
que hoy está en `discard_tab` y en `discard`), usado por los dos.

- Riesgo: bajo; (a) cambia una línea. Sumar un test en `agents.rs` del caso «rama integrada +
  descartar» si se quiere fijar.
- Tamaño: S. Paralelo: **bloqueado** (los tres archivos son de «Cierre instantáneo», que
  justamente toca cerrar pestañas; conviene que esa tarea lo sepa).

### 2.3 Hilo + canal + `request_repaint`

El mismo patrón de 5 líneas aparece al menos 14 veces:

```rust
let (tx, rx) = mpsc::channel();
let ctx = ctx.clone();
std::thread::spawn(move || {
    let _ = tx.send(trabajo());
    ctx.request_repaint();
});
self.algo = Some(rx);
```

En `app.rs` (962 worktree, 1211 limpiar worktrees, 2537 repo de la pestaña),
`app/graph.rs` (1434, 1527), `app/graph_actions.rs:524`, `app/graph_panels.rs` (170, 226, 242),
`app/file_graph.rs:1629`, `app/orchestrate.rs` (384, 747, 1102, 1242, 1315, 1372),
`usage.rs:823`. Del otro lado, el `try_recv` con `TryRecvError::Empty`/`Disconnected` también se
repite.

**Propuesta**: en `src/app/` (necesita `egui::Context`), una función libre, nada de trait ni
tipo nuevo:

```rust
/// Corre `job` en un hilo y avisa a la ventana al terminar.
pub(super) fn background<T: Send + 'static>(
    ctx: &egui::Context,
    job: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T>
```

Adoptarla archivo por archivo, empezando por los que no están bloqueados (`graph*`, `file_graph`).
`update.rs` (estado compartido en `Arc`) y `settings_*` (un `Arc<Mutex<Vec>>`, ver 2.4) tienen otra
forma: no forzarlos.

- Riesgo: bajo (mismo comportamiento). Tamaño: S para crearla + S por archivo.
- Paralelo: crear el helper en un archivo nuevo (`src/app/background.rs`) y declararlo en
  `app.rs` es una línea en un archivo bloqueado; si eso molesta, ponerlo en `app/chrome.rs` o
  esperar.

### 2.4 Modelos de Ollama en Configuración, copiados

`settings_assistant.rs:164-183` y `settings_agents.rs:524-543` son el mismo código (campos
`models: Arc<Mutex<Vec<String>>>` + `models_asked: Option<Instant>`, el hilo que llama a
`local_models::ollama_models()`, el doble `request_repaint_of`, el `lock().unwrap_or_else`).

**Propuesta**: un `struct OllamaModels { list, asked }` con `fn get(&mut self, ctx) -> Vec<String>`
en `settings.rs` (o `settings_agents.rs`), usado por las dos secciones.

- Riesgo: bajo. Tamaño: S. Paralelo: sí.

### 2.5 Comparar rutas

`same_path_key` (`app.rs:727`) y `usage::path_key` (`usage.rs:699`) son la misma función (barras
a `/` + minúsculas). Llevarla a un solo lugar (`config.rs`, o el `src/git.rs` de 2.1) y usarla
desde los dos. Nota: pasar a minúsculas es correcto en Windows y en el disco por defecto de macOS,
pero en Linux dos carpetas que difieren solo en mayúsculas se confundirían; si alguna vez importa,
que la función lo decida con `cfg!(windows)`/`cfg!(target_os = "macos")` en ese único lugar.

- Riesgo: bajo. Tamaño: S. Paralelo: `usage.rs` sí; `app.rs` bloqueado.

### 2.6 Los `.json` junto a `config.toml`

Cuatro funciones casi iguales: `graph.rs:314 prefs_path`, `orchestrate.rs:360 stored_path`,
`project.rs:35 saved_path`, `config.rs:832 window_path`. Tres tienen la guarda
`if cfg!(test) { return None }` y **`project.rs` no** (hoy ningún test llama a `save_saved`, pero
el día que alguno lo haga pisa los proyectos del usuario).

**Propuesta**: `config::data_file(name: &str) -> Option<PathBuf>` con la guarda de test adentro.
Cada llamador queda en una línea.

- Riesgo: bajo. Tamaño: S. Paralelo: `graph.rs`, `project.rs`, `config.rs` sí; `orchestrate.rs`
  bloqueado (puede quedar con su función hasta después).

### 2.7 Repos de prueba en los tests

Siete módulos de tests arman su repo temporal a mano (`git init`, `user.email`, commit inicial,
carpeta en `temp_dir()` con el pid): `agents.rs` (`repo_with_agent`, `commit_file`),
`git_graph.rs` (`temp_repo`, `run`), `git_ops.rs` (`temp_repo`, `Temp`, `git`),
`graph_actions.rs`, `orchestrator.rs`, `project_map.rs`, `project.rs`. `git_ops` además borra la
carpeta al terminar (`Temp` con `Drop`) y los demás no.

**Propuesta**: un `#[cfg(test)] mod test_repo;` en `main.rs` con `TempRepo::new(nombre)` (crea,
configura usuario, borra en `Drop`) y `commit(archivo, texto)`. Es una excepción a «los tests van
al final del mismo archivo», así que **consultarlo antes**; la alternativa sin excepción es dejar
`git_ops::tests::temp_repo` como `pub(crate)` dentro de `#[cfg(test)]` y que los demás lo usen.

- Riesgo: nulo en producción. Tamaño: M (muchos archivos, cambios mecánicos). Paralelo: por
  archivo.

## 3. Archivos grandes

Líneas de código sin contar el `mod tests`:

| Archivo | Código | Tests |
|---|---|---|
| `src/app.rs` | 2735 | 230 |
| `src/app/orchestrate/view.rs` | 1935 | 150 |
| `src/app/graph_actions.rs` | 1772 | 600 |
| `src/app/file_graph.rs` | 1721 | 375 |
| `src/app/graph.rs` | 1636 | 400 |
| `src/app/orchestrate.rs` | 1598 | 380 |
| `src/app/settings.rs` | 1269 | 140 |
| `src/app/palette.rs` | 1223 | 60 |
| `src/orchestrator.rs` | 1192 | 900 |
| `src/agents.rs` | 857 | 515 |

### 3.1 `src/app.rs` (bloqueado)

Hoy junta cuatro cosas que casi no se tocan entre sí. Cortes de menor a mayor riesgo, todos
como submódulos de `app` (así siguen viendo los campos privados de `Orion`, como ya hacen
`session`, `panes`, etc.):

1. **`app/tab.rs`** — `Content`, `Tab` y su `impl` (líneas 75-352), los títulos
   (`SHELL_NAMES`, `says_what_it_does`, `without_folder`, `meaningful_row`, `last_row`,
   `plain_title`, `tab_label`, `agent_logo`, 354-412 y 676-713), `grouped_order` y
   `repo_to_check`. ~450 líneas, casi todo funciones puras con sus tests (los de títulos y
   agrupado se mudan con ellas). Riesgo bajo.
2. **`app/view.rs`** — la vista dividida y el arrastre: `split`, `split_auto`, `view_full`,
   `move_tab`, `hide`, `sync_view` (1432-1566), `draw_panes`, `draw_alone`, `drop_tab`
   (1840-2193), y las libres `glide`, `DropOption`, `moved`, `drop_options`, `pick_drop`,
   `arrange_view`, `FULL_VIEW`, `draw_grip`, `PANE_*`, `MAX_PANES` (2194-2344). ~650 líneas.
   `panes.rs` ya tiene el árbol `Split`; esto es lo que lo dibuja y lo reordena. Riesgo bajo-medio
   (mucho estado de `Orion`, pero solo se mueve).
3. **`app/launch.rs`** — abrir agentes y proyectos: `AgentChoice`, `WorktreeJob`, `new_tab`,
   `open_agent`, `open_provider`, `launch_agent`, `finish_worktrees`, `repo_busy`, `providers`,
   `broken_providers`, `agent_choices`, `saved_logo`, `open_project`, `launch_project`,
   `open_saved`, `clean_worktrees`, `merge_tab`, `discard_tab`, `open_review` (895-1430). ~500
   líneas. Es lo que más choca con «Cierre instantáneo» (cerrar y limpiar), así que va último.

Lo que queda en `app.rs`: `Orion`, `new`, `Action` + `apply_action`, `shortcuts`, `watch_config`,
`collect_alerts`, el toast y `eframe::App` (`logic`/`ui`). Unas 1100 líneas.

`Action` + `apply_action` + `shortcuts` (~240 líneas) podrían ir a `app/actions.rs`, pero son el
índice de lo que hace la app: dejarlos en `app.rs` ayuda a leerla. No lo recomiendo.

- Tamaño: M cada corte. Paralelo: **no** entre sí (los tres editan `app.rs`); uno por PR.

### 3.2 `src/app/orchestrate.rs` (bloqueado)

Tiene ya `view`, `graph` y `cleanup` aparte. Quedan dos bloques claros:

- **`orchestrate/run.rs`**: el estado de cada subtarea, `Run` y su `impl` (50-215), `Step`,
  `interrupted`. Puro, con buena parte de los tests de `orchestrate.rs` (retry, bloqueos).
- **`orchestrate/store.rs`**: guardar y restaurar planes, `Prefs`, `Stored`, `parse_stored`,
  `split_stored`, `stored_path`, `planner_index`, y de `Orchestrators` `restore`, `from_stored`,
  `persist`, `mark_saved`, `stored` (299-370 + 435-683). Sus tests (`a_saved_plan_…`,
  `the_old_single_plan_file_still_reads`, …) se mudan con él.

Queda `orchestrate.rs` con `Orchestrate`, `Orchestrators` (lo de la ventana) y el `impl Orion`
que avanza el plan. Riesgo bajo-medio. Tamaño: M. Paralelo: bloqueado.

### 3.3 `src/orchestrator.rs`

1192 líneas de lógica con cuatro partes que no se llaman en círculo:

- **catálogo** (20-305): `PlannerCli`, `planners`, `catalog*`, `ExecutorSource`, `installed`,
  `problem`, `unavailable`, `detected_codex_models`.
- **planificar** (305-660): `Subtask`, `schema`, instrucciones, `plan`, `cancel`, `parse_*`.
- **editar el plan** (660-957): `map_files`, `forbid_parallel`, `clashes`, `add/remove_subtask`,
  `toggle_dependency`, `gate`, `Dep`, `Gate`.
- **lanzar y comprobar** (957-1192): `prepare_worktree`, `Conflict`, `run_check*`, `kill_tree`,
  `has_commits`, `program`, `agent_command`.

**Propuesta**: `src/orchestrator.rs` + `src/orchestrator/catalog.rs` y
`src/orchestrator/launch.rs` (las dos puntas, las más independientes), con `pub(crate) use` en
`orchestrator.rs` para no cambiar ninguna llamada. Planificar y editar quedan juntos: comparten
`Subtask` todo el tiempo.

- Riesgo: bajo. Tamaño: M. Paralelo: sí (nadie lo edita ahora), pero conviene después de 2.1 si
  `launch` termina usando `crate::git`.

### 3.4 `src/agents.rs`

Son dos módulos en uno: el **catálogo de CLIs** (`Provider`, `PROVIDERS`, `slug`, buscar
binarios, `locate`, `installed`, `broken`, `launch_input`; 14-398 y 628-647) y **git/worktrees**
(`git`, `repo_root`, `create_worktree`, `worktree_*`, `orion_worktrees`, `free_branch`,
`remove_worktree`, `is_dirty`, `branch_exists`, `delete_if_integrated`, `current_branch`,
`branch_summary`, `merge_branch`, `integrate`, `integrated`, `Merged`, `merged_branches`,
`delete_merged`, `discard_worktree`; 399-857).

**Propuesta**: la segunda mitad a `src/worktree.rs` (o dentro del `src/git.rs` de 2.1) con un
`pub(crate) use crate::worktree::*;` temporal en `agents.rs` para no tocar a los llamadores
bloqueados. Los tests de git (`repo_with_agent` y siguientes) se mudan con ella.

- Beneficio: `git_graph` y el Grafo dejan de depender de «agents» para correr git, que hoy es
  raro de leer. Riesgo: bajo. Tamaño: M. Paralelo: sí, después de 2.1.

### 3.5 `src/app/graph*.rs`

`graph.rs`, `graph_actions.rs` y `graph_panels.rs` ya están bien repartidos por responsabilidad.
Lo único es la forma: el orquestador usa una carpeta (`orchestrate.rs` + `orchestrate/`) y el
Grafo usa prefijos. Moverlos a `app/graph.rs` + `app/graph/{actions,panels}.rs` es solo renombrar
(y cambiar `super::` por `super::super::` en unas pocas líneas). Valor bajo; hacerlo solo si nadie
más está tocando el Grafo, porque un `git mv` choca con cualquier edición en curso.

### 3.6 `src/app/file_graph.rs`

Mezcla la vista (cámara, toolbar, inspector, `canvas`) con una simulación física (`Forces`,
`QuadTree`, `QuadNode`, `pair_repulsion`, `Simulation`, 60-712) que no dibuja nada y solo usa
`Pos2`/`Vec2`. Sacarla a `app/file_graph/sim.rs` deja ~1000 líneas de UI y una parte testeable
sola (que el paso converja, que Barnes-Hut dé lo mismo que el par a par con pocos nodos).

- Riesgo: bajo. Tamaño: M. Paralelo: sí.

Sobre los dos `file_graph.rs`: siguen la convención lógica/vista (como `git_graph` →
`app/graph`) y el de la raíz no depende de egui, como su cabecera promete. Están bien; solo
faltaba documentarlos (punto 1). Tampoco es código muerto: lo usan la pestaña Mapa, el orquestador
(`map_files`, `clashes`) y `orchestrate/view.rs`.

### 3.7 `assistant.rs` / `assist.rs`

Mismo patrón (lógica en `src/`, pestaña en `src/app/`, sección en `settings_assistant.rs`). El
nombre parecido confunde menos si `AGENTS.md` dice la regla (punto 1). No hace falta renombrar.

## 4. Acoplamiento y visibilidad

- **Lógica que depende de la UI**: poca y razonable. `update.rs`, `usage.rs` y `orchestrator.rs`
  reciben un `egui::Context` solo para `request_repaint` desde su hilo; `config.rs` usa
  `egui::Color32` para los colores del tema. No vale la pena abstraerlo (sería un trait con una
  sola implementación). `file_graph.rs`, `git_graph.rs`, `git_ops.rs` y `agents.rs` no tocan egui.
- **UI que hace trabajo de dominio**:
  - `app.rs` decide qué worktrees borrar en `clean_worktrees` (1196) y en `close_tab`: el «qué
    borrar» podría ser una función de `agents` (`unused_worktrees(repos, in_use)`) que se pueda
    testear sin ventana. Bloqueado.
  - `orchestrate.rs:1451` arma su propio descarte de rama (ver 2.2).
  - `graph_actions.rs` llama a `agents::git` directo en dos lugares (39 y 1182) en vez de pasar por
    `git_ops`/`git_graph`. Menor.
- **`agents` como dependencia de git**: `git_graph` (11 llamadas), `graph_actions` y los tests
  usan `crate::agents::git`. Se resuelve con 2.1 + 3.4.
- **Visibilidad**:
  - `git_ops.rs` (42), `git_graph.rs` (18) y `file_graph.rs` (4) usan `pub` y el resto del
    proyecto `pub(crate)`. En un binario es lo mismo, pero rompe la regla del resto: pasar a
    `pub(crate)` es un reemplazo mecánico.
  - `app/menu.rs` declara `SettingsMenu` y 23 campos `pub(crate)` que solo usa `app`:
    `pub(super)` alcanza (ídem 6 en `settings.rs` y 3 en `render.rs`).
  - Ítems `pub(crate)` que nadie usa fuera de su archivo (candidatos a privados, revisar uno por
    uno porque algunos aparecen en firmas públicas): `assistant::{Preset, parse_suggestion,
    redact}`, `cli_models::parse_codex_cache`, `colors::{default_color, MIN_CONTRAST}`,
    `config::{config_text, ColorSettings, parse_settings}`, `file_graph::{MAX_FILE_BYTES,
    MIN_RADIUS, MAX_RADIUS}`, varios de `fonts.rs` (`FontFile`, `face_weight`, `registry_fonts`,
    `find_font`, `is_monospace`, `family_name`, `fonts_dir`, `font_definitions`), `i18n::set_lang`,
    `icon::{to_ico, to_png}`, `local_models::parse_ollama_list`,
    `orchestrator::{PlannerCli, CHECK_FILE, Conflict}`, `pty::{PtyWriter, spawn_program}`,
    `usage::ClaudeCache`. (Algunos los usan solo los tests del mismo archivo: con `super::*` siguen
    viéndolos aunque sean privados.)

## 5. Código muerto

- `#![allow(dead_code)]` en `src/git_ops.rs:4` con el comentario «Todavía nada llama a este
  módulo»: hoy todas sus funciones públicas tienen llamadores. Quitar el `allow` y dejar que
  clippy diga si sobra algo privado.
- `#[allow(dead_code)]` sobre `chrome::Icon` (`src/app/chrome.rs:20`, «son para las acciones de git
  de la tarea siguiente»): todas las variantes se usan. Quitarlo.
- No encontré módulos enteros sin uso. `file_graph`, `assistant`, `cli_models` y `local_models`
  tienen llamadores.

Riesgo nulo, tamaño S, paralelo sí (si clippy marca algo, borrarlo o justificarlo con
`ponytail:`).

## 6. Tests

Lo que no tiene tests y valdría cubrir, de más a menos valor (todo sin red ni agentes, como pide
la convención):

1. **Descartar una subtarea** (2.2): un test en `agents.rs` que haga `remove_worktree` + borrar
   rama sobre una rama ya integrada fija el bug y su arreglo. S.
2. **`app/orchestrate/cleanup.rs`**: solo prueba el texto del resumen. `clean_plan` decide qué se
   borra y qué se deja (sucios, no integrados); si «qué borrar» sale a una función pura (sección 4),
   se testea sin ventana. M, bloqueado.
3. **`app/review.rs`** (0 tests): `Review::load` (sin worktree, sin rama) es lo único con lógica;
   `agents::branch_summary` y `merge_branch` ya están cubiertas. Valor bajo, S.
4. **`links.rs`**: un solo test para `link_at`; `split_location` (`archivo:12:5`,
   `archivo(12,5)`, rutas con `:` de Windows como `C:\x.rs:3`) merece casos propios. S.
5. **`update.rs`**: `is_newer` y `version_from_url` están; falta `asset_name` por sistema. S.
6. **`app/settings_assistant.rs`** y **`app/menu.rs`** (0 tests): casi todo es dibujo; no
   vale la pena hasta que tengan lógica propia.
7. **La simulación de `file_graph`** si se separa (3.6): convergencia y Barnes-Hut contra el
   cálculo directo.

## 7. Orden y paralelismo

**Ya, en paralelo entre sí** (no tocan `src/app.rs`, `orchestrate.rs`, `cleanup.rs` ni
`docs/qa-informe.md`):

- A: punto 1 (`AGENTS.md`, cabeceras) + 5 (los `allow(dead_code)`).
- B: 2.1 paso 1 (`src/process.rs`) y luego paso 2-3 (`src/git.rs`), con reexport en `agents`.
- C: 2.4 (Ollama en Configuración) + 2.6 sin `orchestrate.rs` (`graph.rs`, `project.rs`,
  `config.rs`).
- D: 3.3 (`orchestrator/`), 3.6 (simulación de `file_graph`).
- E: tests 4 y 5.

B y D se rozan si D toca `run_check`/`program` y B cambia `quiet` de lugar: hacer B paso 1 antes,
es una línea por llamador.

**Después de B**: 3.4 (`worktree.rs`), y los `pub` → `pub(crate)` de `git_ops`/`git_graph`.

**Después de que entre «Cierre instantáneo de pestañas»**, en serie porque todos editan `app.rs`:

1. 2.2 (descartar con `discard_worktree` + `close_tabs_in`) y el test 1.
2. 2.3 (`background`) en `app.rs` y `orchestrate.rs`; 2.5 y 2.6 en esos archivos.
3. 3.1 cortes: `tab.rs`, después `view.rs`, después `launch.rs`.
4. 3.2 (`orchestrate/{run,store}.rs`).

Lo que **no** recomiendo: reescribir los runners de git en un tipo `Repo` con métodos, un trait
para «trabajo en segundo plano», o pasar a un workspace con varios crates. El proyecto es un solo
binario a propósito y los cortes de arriba alcanzan para que ningún archivo pase de ~1500 líneas
de código.
