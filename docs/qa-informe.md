# Informe de QA: bugs, gaps y mejoras

Revisión del código en `6dec151` (rama `orion/qa-y-gaps-funcionales-1`). Es una lectura de punta a
punta de los flujos principales, no un refactor: no se tocó código fuente. Las líneas son las de ese
commit.

Fuera de alcance, porque hay otros agentes trabajando ahí: el lag al cerrar una pestaña
(`App::close_tab`/`App::remove_tab` en `src/app.rs`, y `src/app/orchestrate.rs` y
`src/app/orchestrate/cleanup.rs`). Igual se nombran abajo los hallazgos que caen en esos archivos,
marcados **(archivo en otra tarea)**, para que los tome quien corresponda.

## 1. Chequeos automáticos

| Comando | Resultado |
|---|---|
| `cargo fmt --check` | sin diferencias |
| `cargo clippy --all-targets -- -D warnings` | sin advertencias |
| `cargo test` | `361 passed; 0 failed; 10 ignored` (los ignorados son los que dependen de red, de un CLI instalado o escriben archivos: `real_plan`, `real_release_downloads_and_verifies`, `write_map`, etc.) |

Sin fallos que anotar. Corrido en Windows 11; los tests de `session.rs` con PowerShell real solo
corren en Windows (`#[cfg(all(test, windows))]`).

## 2. Hallazgos

Severidad: **alta** = puede perder trabajo o dejar la app en un estado roto; **media** = falla
visible o comportamiento engañoso en un flujo normal; **baja** = borde, cosmético o deuda.

### Riesgo de pérdida de datos (worktrees y ramas)

#### H1. «Borrar ramas ya fusionadas» del Grafo borra el worktree de un agente que está trabajando — alta
- **Arreglado en v1.0.0**: `app` le pasa al Grafo las rutas de worktree en uso (`GraphTab::set_in_use`) y `deletable` en `graph_actions.rs` saca esas y las ramas del plan.
- `src/agents.rs:768` (`merged_branches`), `src/app/graph_actions.rs:495` (`ask_delete_merged`).
- `merged_branches` descarta los worktrees con cambios, pero no los que tiene abiertos una
  pestaña. Un worktree recién creado (`orion/x-1` en el mismo commit que `HEAD`) es ancestro de
  `HEAD`, así que `integrated` da true y aparece en la lista. También aparecen las ramas de un plan
  en curso: `graph_panels.rs:478` solo les agrega un tooltip («De un plan del orquestador en
  curso»), no las saca de la lista.
- Cómo reproducirlo: abrir un agente con worktree, dejarlo pensando antes de que toque un archivo,
  ir a la pestaña Grafo → «Borrar ramas ya fusionadas» → Borrar. `remove_worktree` quita la
  carpeta (en Windows, si la shell la bloquea, cae en el `remove_dir_all` de `agents.rs:588`) y el
  agente queda en una carpeta que ya no existe. Su pestaña sigue creyendo que tiene worktree.
- Arreglo: pasarle a la pestaña Grafo las rutas en uso (como ya le pasa `set_plan_branches` en
  `app.rs:2558`) y excluirlas en `ask_delete_merged`/`delete_merged`; excluir también las ramas de
  `plan_branches`.

#### H2. «Limpiar worktrees» puede borrar uno que se está creando — media
- **Arreglado en v1.0.0**: `clean_worktrees` no corre mientras haya `worktree_jobs` o un `starting` del orquestador (`creating_worktrees`); avisa que esperes.
- `src/app.rs:1196-1244` (`clean_worktrees`), `src/app.rs:961-967` y `src/app.rs:1004`.
- `in_use` sale solo de `tab.worktree`. Mientras el hilo de `create_worktree` trabaja, la pestaña
  todavía no tiene `worktree`: se pone recién en `finish_worktrees` (`app.rs:1064`). Si «Limpiar
  worktrees» corre en ese momento, el worktree nuevo (limpio y con la rama en `HEAD`, o sea
  «integrada») se borra con su rama; después `finish_worktrees` escribe `cd` a una carpeta que ya no
  existe. Lo mismo pasa con los worktrees que prepara el orquestador (`orchestrate.rs:1240`).
- Arreglo: que `clean_worktrees` no corra mientras haya `worktree_jobs` o un `starting` del
  orquestador, o sumar las rutas esperadas (`worktree_path(repo, rama)`) a `in_use`.

#### H3. «Borrar…» una rama desde el Grafo quita el worktree aunque una pestaña lo use, y no lo devuelve si falla — media
- **Arreglado en v1.0.0**: `free_branch` (`worktree.rs`) comprueba que `branch -d` vaya a pasar antes de quitar el worktree y se niega si una pestaña lo tiene abierto.
- `src/app/graph_actions.rs:1428` (el `ponytail` lo admite a medias).
- `free_branch` quita el worktree de Orion antes de `branch -d`. Si la rama no está fusionada,
  `-d` falla y el worktree ya no está. Y no mira si hay una pestaña adentro: en macOS/Linux la
  carpeta se va con el agente corriendo.
- Arreglo: comprobar antes si `-d` va a pasar (`integrated`, o `git branch --merged`) y, si no,
  no tocar el worktree; excluir los worktrees con pestaña abierta (como en H1).

#### H4. «Fusionar en …» no avisa que los cambios sin commitear del worktree se quedan afuera — media
- **Ya estaba arreglado**: `merge_branch` (`worktree.rs`) se niega con cambios sin commitear o sin commits propios, y `merge_tab` lo muestra en el aviso.
- `src/app.rs:1380-1398` (`merge_tab`), `src/agents.rs:688` (`merge_branch`).
- `merge_branch` solo exige limpio el checkout principal. Si el agente dejó cambios sin commit,
  se fusionan solo los commits y el aviso dice «orion/x-1 fusionada en main». Con cero commits, el
  merge es un no-op («Already up to date») y el aviso igual dice «fusionada». La ventana «Ver
  cambios» muestra el aviso amarillo (`review.rs:104`), pero el menú de la barra lateral
  (`sidebar.rs:649`) fusiona sin abrirla.
- Arreglo: en `merge_tab`, si `is_dirty(worktree)` o `branch_summary.commits` está vacío, no
  fusionar y decirlo («el agente tiene cambios sin commitear» / «no hay commits que fusionar»).

#### H5. «Descartar» del orquestador falla si el worktree tiene cambios, y puede marcar error después de haber borrado — media **(archivo en otra tarea)**
- **Arreglado en v1.0.0**: «Descartar» usa `agents::discard_worktree`, que ahora trata la carpeta o la rama que ya no están como descartadas.
- `src/app/orchestrate.rs:1428-1462`.
- Usa `remove_worktree` (sin `--force`): con cambios sin commitear falla, aunque el botón dice
  «Descartar» y el de la pestaña (`discard_tab` → `discard_worktree`, `agents.rs:849`) sí fuerza.
  Además, `remove_worktree` ya borra la rama si está integrada; el `branch -D` que sigue falla
  («branch not found»), el `match` cae en `Err`, avisa «No pude descartar» y la subtarea no pasa a
  `Blocked`, aunque el worktree y la rama ya no están.
- Arreglo: usar `agents::discard_worktree` (el mismo que la pestaña) y tratar «la rama ya no
  existe» como éxito.

#### H6. Dos `git worktree add` en paralelo pueden elegir el mismo nombre — baja
- `src/agents.rs:451-470` (`create_worktree`), llamado desde hilos en `app.rs:964` y
  `orchestrator.rs:988`.
- Busca el primer `slug-N` libre y después crea: entre las dos cosas no hay lock. El orquestador
  serializa los suyos por proyecto (`orchestrate.rs:1226`), pero `launch_agent` no. Abrir dos veces
  seguidas un perfil con `worktree = true`, o un perfil `[[agent]]` con el mismo nombre que un
  proveedor (`project.rs:581` lanza los dos), hace que el segundo falle con «already exists».
- Arreglo: si `git worktree add` falla porque la rama o la carpeta ya existen, seguir con el
  siguiente `n` en vez de devolver el error.

#### H7. `Pop` de la barra del Grafo saca siempre `stash@{0}`, sin comprobar cuál es — media
- `src/app/graph_actions.rs:771`.
- La pila de stashes es una sola para todos los worktrees (lo dice `git_ops.rs:444`), y el menú
  contextual del stash ya usa `stash_check` (`graph_actions.rs:1477`). El botón de la barra no: si
  un agente hizo `stash push` en su worktree entre que se pintó la barra y el clic, se aplica y se
  borra su stash en el repo principal.
- Arreglo: guardar el hash de `stash@{0}` con el que se pintó la barra y pasar por
  `stash_check(repo, 0, &hash)` antes del pop, como en el menú.

#### H8. Cerrar Orion (o una pestaña) con agentes trabajando no pide confirmación — media
- **Arreglado en v1.0.0**: con un agente en `Starting`/`Running`, cerrar Orion (`CancelClose`) o la pestaña abre «Hay agentes trabajando» con «Cerrar igual».
- No hay manejo de `close_requested` en `src/app.rs` (solo `settings.rs:288` lo mira, para la
  ventana de configuración); `on_exit` (`app.rs:2365`) solo guarda el tamaño.
- Cmd/Ctrl+Q o la X de la ventana matan todas las shells: los agentes cortan a mitad de un cambio,
  sin commit. En el orquestador, sus subtareas quedan `Closed` al volver a abrir. Lo mismo con
  `CloseTab` de una pestaña con `AgentStatus::Running`.
- Arreglo: si alguna pestaña tiene `agent_status() == Some(Running)`, cancelar el cierre
  (`ViewportCommand::CancelClose`) y mostrar un aviso con «Cerrar igual».

#### H9. Guardar desde la UI borra los comentarios de `config.toml` — media
- `src/config.rs:44` (`ponytail` vigente), disparado por `Action::FontSize` (`app.rs:1723`),
  `Action::Theme`, `Action::Backdrop` y cualquier cambio en Configuración.
- El `ponytail` lo tiene asumido, pero el disparador es demasiado fácil: un Ctrl+= reescribe el
  archivo entero y borra los comentarios que el usuario dejó en sus `[[agent]]`/`[[executor]]`.
- Arreglo: `toml_edit` (ya lo sugiere el `ponytail`; es dependencia nueva, hay que preguntar) o,
  sin dependencia, no guardar el tamaño de fuente de Ctrl+=/− en `config.toml` y dejarlo en
  `window.json`.

### Trabajo pesado en el hilo de la ventana

Los `ponytail` dicen «git tarda poco», pero estos casos corren procesos que pueden tardar
segundos y congelan la ventana:

#### H10. «Fusionar» corre `git merge` en el hilo de la ventana — media
- `src/app.rs:1380` (`merge_tab`), `src/agents.rs:688`.
- Un merge corre hooks (`post-merge`, LFS) y, con ramas grandes, tarda. El `ponytail` de
  `agents.rs:687` no se sostiene para este caso: el orquestador ya manda `integrate` a un hilo
  (`orchestrate.rs:386`) justo por eso.
- Arreglo: mismo patrón que `integrate_plan`, con un `Receiver<String>` y el aviso al llegar.

#### H11. «Descartar rama» corre `git worktree remove --force` en el hilo de la ventana — media
- `src/app.rs:1402-1429` (`discard_tab`), `src/agents.rs:849`.
- Borrar un worktree con `node_modules` o `target/` son miles de archivos. Además, antes llama a
  `close_tab`/`remove_tab`, que esperan hasta 1 s por panel (eso lo arregla la otra tarea).
- Arreglo: matar las shells en el hilo de la ventana y mandar `discard_worktree` a un hilo.

#### H12. «Ver cambios» arma el resumen de la rama en el hilo de la ventana — media
- `src/app/review.rs:24` (`ponytail`), `src/agents.rs:670`.
- El doc de `branch_summary` dice «Es lento con ramas grandes: el orquestador lo llama desde un
  hilo», y el `ponytail` de `review.rs` dice lo contrario. `git diff --stat` de una rama grande no
  tarda poco. Además, el resumen no se refresca: si el agente hace commit con la ventana abierta,
  se fusiona algo distinto de lo que se ve.
- Arreglo: abrir la ventana con «Cargando…» y llenar el resumen desde un hilo; volver a leerlo al
  apretar «Fusionar».

#### H13. Otros git/IO cortos en el hilo de la ventana — baja
- `src/app/project.rs:96` (`set_dir`): `rev-parse` + `branch --show-current` + `read_dir` de la
  carpeta madre, en cada carpeta elegida o escrita (`project.rs:326`).
- `src/app/sidebar.rs:647`: `current_branch` en cada frame mientras el menú está abierto (el
  `ponytail` lo dice y se sostiene).
- `src/app.rs:1247` → `project_map::update` lee el repo entero (`project_map.rs:81`, `ponytail`
  vigente).
- `src/app/orchestrate.rs:1389` (`check_agent`): un `has_commits` por agente que termina.
- `src/app/orchestrate/view.rs:1292`: lee `.orion/instructions.md` en cada frame (`ponytail`
  vigente; es chico).
- `src/app/orchestrate/cleanup.rs:3` **(archivo en otra tarea)**: git y borrado de carpetas en el
  hilo de la ventana.
- Arreglo: ninguno urgente; si se mueven H10–H12 a hilos, `cleanup` debería seguir el mismo
  camino.

### Errores tragados o mal informados

#### H14. Cancelar la planificación en Windows deja corriendo el CLI — media
- `src/orchestrator.rs:457-462` (`cancel`).
- `claude`/`gemini`/`codex` son shims `.cmd` en Windows: `child.kill()` mata `cmd.exe` y el
  `node` que lanzó sigue vivo, gastando uso. Además, el hilo de `plan` queda bloqueado en
  `out.read_to_string` (línea 517) hasta que ese `node` termina, porque tiene el pipe abierto. Ya
  existe `kill_tree` (línea 1114) con `taskkill /T`, que usa la comprobación del proyecto.
- Arreglo: `cancel` con `kill_tree`. Se suma al `ponytail` de `orchestrate.rs:1084` (cancelar
  justo antes de que arranque deja el proceso corriendo).

#### H15. Si falla escribir el prompt al planificador, el proceso queda huérfano — baja
- `src/orchestrator.rs:501-505`.
- El `?` de `write_all` sale antes de guardar `child` en `planner`: nadie lo mata ni lo espera.
- Arreglo: guardar `child` en `planner` antes de escribir, o `kill`+`wait` en ese error.

#### H16. `.orion/.gitignore` puede no escribirse y nadie se entera — baja
- `src/agents.rs:446`.
- Si falla (permisos, disco), los worktrees aparecen como archivos sin seguimiento en el
  `git status` del repo principal, y `merge_branch` (`agents.rs:689`) se niega a fusionar porque
  el checkout «tiene cambios sin guardar».
- Arreglo: devolver el error de `create_worktree` (sin ese archivo, el resto del flujo se rompe).

#### H17. Al cerrar una pestaña de worktree con el repo en HEAD suelto, el aviso es falso — baja **(archivo en otra tarea)**
- `src/app.rs:1274-1286` (`close_tab`).
- `branch_summary` llama a `current_branch(repo)`, que falla con HEAD suelto (un rebase a medias,
  un checkout de un commit). El `match` cae en `_` y avisa «El worktree tiene trabajo», aunque esté
  vacío, y el worktree queda.
- Arreglo: distinguir el `Err` (avisar el error real) del caso con trabajo.

#### H18. Lanzar varios agentes desde «Nuevo proyecto»: un fallo a mitad duplica los que ya arrancaron — media
- `src/app.rs:2723-2726` y `src/app.rs:1143-1173` (`launch_project`).
- El bucle sigue después de un fallo. El primero que sale bien pone `project.open = false`, el que
  falla vuelve a poner `project.error`, y la ventana queda cerrada con un error que no se ve. Si el
  primero falla y el segundo sale bien, la ventana se cierra igual. Si se reabre y se aprieta
  «Abrir» otra vez, los que ya arrancaron se lanzan de nuevo.
- Arreglo: juntar los resultados, cerrar solo si salieron todos, y en el error decir cuáles
  fallaron y desmarcar los que ya abrieron.

#### H19. Con varios agentes se puede apagar el worktree y quedan todos en el mismo checkout — media
- `src/app/project.rs:575-577` y `project_blocker` (`project.rs:397`).
- `refresh_worktree` lo prende con más de un agente, pero el interruptor lo deja apagar y nada lo
  bloquea: dos agentes editando la misma carpeta y la misma rama.
- Arreglo: en `project_blocker`, `picked.len() > 1 && !worktree` → «Con varios agentes, cada uno
  necesita su rama».

### Funciones a medias o faltantes

#### H20. Un proyecto guardado recuerda un solo agente — media
- `src/app/project.rs:28` (`Saved::upsert`).
- `retain(|s| s.dir != saved.dir)`: al abrir un proyecto con Claude + Codex, el guardado queda con
  el último que se lanzó. Reabrirlo desde la barra lateral abre solo ese. Además compara
  `PathBuf` crudo: `C:\repo` y `c:\repo\` cuentan como dos proyectos en Windows.
- Arreglo: `agents: Vec<String>` en `Saved` (leyendo también el `agent` viejo) y comparar con
  `same_path_key`.

#### H21. En Linux no hay actualizador aunque la release publica Linux — media
- `src/update.rs:71-75` y `asset_name` (`update.rs:115`); `.github/workflows/release.yml:76`
  arma `orion-<v>-linux-x64.tar.gz` (`scripts/package-linux.sh`).
- «Buscar actualizaciones» en Linux contesta «en este sistema no se actualiza solo». La cabecera
  de `update.rs` habla solo de Windows y macOS.
- Arreglo: el asset `linux-x64.tar.gz`, `sha256sum` y `tar -xzf`, y reemplazar el binario igual
  que en Windows (en Linux se puede renombrar un ejecutable en uso).

#### H22. En Linux con bash o fish, Orion no sabe cuándo termina un agente — media
- `src/pty.rs:61-64` y `SHELLS` (`pty.rs:71-100`); `src/app/orchestrate.rs:1470`.
- La integración (bloques, OSC 133) existe para PowerShell y zsh. En una distro sin zsh, la
  primera shell instalada es bash: no hay bloques, `AgentWatch` nunca ve `Done` y las subtareas
  del orquestador no pasan solas a revisión; hay que «Marcar terminada» cada una.
- Arreglo: un `shell_integration.bash` (con `PROMPT_COMMAND` + `PS0`, o `bash-preexec`) cargado
  con `--rcfile`, como el ZDOTDIR de zsh. Mientras tanto, decirlo en la UI cuando la shell no
  tiene integración.

#### H23. Los mensajes de error del backend no se traducen — media
- `src/agents.rs:652` («el repo no está en ninguna rama (HEAD suelto)»), `agents.rs:691`,
  `agents.rs:708`, `agents.rs:443`; `src/config.rs:884-913` (todos los errores de
  `parse_settings`); `src/orchestrator.rs:530` («cancelado») y los de `run_check_for`
  (`orchestrator.rs:1092`).
- Llegan a la UI dentro de un `tf` traducido: en inglés se ve «Not merged: el repo principal tiene
  cambios sin guardar: guárdalos antes de fusionar». `update.rs` y `git_ops.rs` ya usan `t` en sus
  errores; `agents.rs`, `config.rs` y `orchestrator.rs` no.
- Arreglo: pasar por `t`/`tf` los `Err` que terminan en la UI (en `src/i18n/agents.rs` y
  `settings.rs`), empezando por `merge_branch`, `integrate`, `current_branch` y `parse_settings`.

Lo demás de i18n está bien: un script que compara cada literal de `t(`/`tf(`/`tr(` con las tablas
de `src/i18n/` encontró las 889 claves traducidas. El único texto de UI fuera de `t` es
`ui.button("Hoy")` en `usage_panel.rs:752`, y está dentro de un test. Hay 75 claves en las tablas
que no aparecen como literal en el código; varias se usan por constante (`t(FULL_VIEW)`,
`t(provider.about)`), así que no son necesariamente claves muertas. Falta un test que falle si una
clave nueva no tiene traducción: hoy cae en silencio al español.

#### H24. Pestañas y splits no se recuerdan al reabrir — baja
- `src/app.rs:741` (`Orion::new`) arranca siempre con una pestaña; solo se guardan proyectos
  (`projects.json`), planes (`orchestrate.json`) y el tamaño (`window.json`).
- Un usuario que cierra con 6 pestañas de agentes en sus worktrees vuelve a una sola terminal; los
  worktrees quedan huérfanos hasta «Limpiar worktrees».
- Arreglo: guardar al salir `(cwd, repo, worktree, agent)` de cada pestaña y ofrecer «Reabrir las
  pestañas de la última vez» en el inicio, sin relanzar los agentes solos.

### Diferencias entre sistemas

#### H25. `same_path_key` pasa a minúsculas también en macOS y Linux — baja
- `src/app.rs:727`.
- En Linux (y en volúmenes APFS case-sensitive) `~/Repo` y `~/repo` son carpetas distintas, y
  esta función las iguala: `close_tab` y `discard_tab` creerían que un worktree está compartido o
  cerrarían pestañas de otro.
- Arreglo: `to_lowercase` solo con `cfg!(windows)` (en macOS por defecto también es
  case-insensitive; ahí se puede dejar como está).

#### H26. `write_atomic` usa un temporal con nombre fijo — baja
- `src/config.rs:289-291`.
- Dos Orion abiertos que guardan `projects.json` a la vez escriben el mismo `projects.json.tmp`;
  uno puede renombrar el temporal a medio escribir del otro.
- Arreglo: sumar el pid al nombre del temporal (`.{pid}.tmp`).

### Menores

- **H27. Sugerencia del asistente con índice viejo tras `cls`** — baja. `src/app/assist.rs:105`
  guarda `Assist::Failed(index)`; `blocks.rs:347` vacía la lista con `cls` sin resetear `assist`.
  Con comandos nuevos, `get(index)` (`assist.rs:138`) apunta a otro bloque y se pregunta por el
  comando equivocado. Arreglo: poner `assist = Idle` cuando `after_output` vacía la lista.
- **H28. `integrate` deja el checkout principal en `feat/…` aunque falle a mitad** — baja.
  `src/agents.rs:719`. Es lo documentado, pero la terminal del repo cambia de rama sin aviso
  mientras el usuario trabaja ahí. Arreglo: en el error, decir en qué rama quedó y cómo volver
  (`git checkout <la de antes>`).

## 3. Los `ponytail:` que ya no se sostienen

Hay 61 en `src/`. Estos están desactualizados o se contradicen con el código:

| Dónde | Qué dice | Qué pasa hoy |
|---|---|---|
| `src/agents.rs:432` | `create_worktree` «corre en el hilo de la ventana» | Ya no: se llama solo desde hilos (`app.rs:964`, `orchestrate.rs:1245`). Hay que borrarlo y anotar en su lugar la carrera de H6. |
| `src/pty.rs:61` | «solo PowerShell; cmd y WSL andan … sin bloques» | zsh también tiene integración (`zsh: bool`, `shell_integration.zsh`). Lo que falta es bash y fish (H22). |
| `src/app/graph.rs:172` | «el contrato solo trae el nombre», por eso `is_remote` mira `origin/`/`upstream/` | `git_graph` ya lee `refs/remotes` (`git_graph.rs:280-303`, `Refs::remote`). Con otro nombre de remoto (`fork/`, `gitlab/`) los chips salen como ramas locales, y eso se puede resolver con datos que ya están cargados. |
| `src/usage.rs:13` | «cada refresco vuelve a leer enteros los archivos» | Para Claude Code ya no: `ClaudeCache` (`usage.rs:587`) lee solo lo nuevo. Sigue siendo cierto para Codex (`usage.rs:714-717`). |
| `src/app/review.rs:24` | «en el hilo de la ventana (git tarda poco)» | Lo contradice el doc de `branch_summary` (`agents.rs:669`: «Es lento con ramas grandes»). Ver H12. |
| `src/agents.rs:687` | `merge_branch` «corre en el hilo de la ventana (git tarda poco)» | Desde `integrate` corre en un hilo; desde `merge_tab`, en la ventana y no siempre tarda poco (H10). |
| `src/agents.rs:848` | `discard_worktree` «git tarda poco» | `worktree remove --force` sobre un `node_modules` tarda segundos (H11). |
| `src/app/orchestrate.rs:370` **(archivo en otra tarea)** | «el plan no guarda un nombre» | En memoria está `o.task` (la tarea escrita); lo que no se persiste es eso en `Stored`. Se podría usar `task` para el nombre de `feat/…` y guardarlo. |

Los demás se sostienen. Algunos que conviene revisar pronto porque el límite ya se nota:
`config.rs:44` (comentarios perdidos, H9), `app/graph_actions.rs:1428` (H3) y
`orchestrate.rs:1084` (H14).

## 4. Lista priorizada de mejoras y gaps

1. **H1 + H3**: que el Grafo no borre worktrees con pestaña abierta ni ramas de un plan en curso.
   Es la única forma de perder trabajo con dos clics.
2. **H8**: confirmar antes de cerrar Orion o una pestaña con un agente corriendo.
3. **H2**: «Limpiar worktrees» no debe correr mientras se crea un worktree.
4. **H4**: no decir «fusionada» si quedaron cambios sin commitear o no había commits.
5. **H14**: cancelar la planificación con `kill_tree` (en Windows hoy no corta nada).
6. **H5** (otra tarea): «Descartar» del orquestador con `discard_worktree`.
7. **H7**: `stash_check` también en el botón Pop.
8. **H10–H12**: fusionar, descartar y «Ver cambios» en un hilo, como ya hacen `integrate` y la
   pestaña Grafo.
9. **H18 + H19**: el lanzamiento de varios agentes desde «Nuevo proyecto» (fallos parciales,
   worktree obligatorio).
10. **H23**: traducir los errores de `agents.rs`, `config.rs` y `orchestrator.rs`, y sumar un test
    que falle si una clave de `t` no está en ninguna tabla.
11. **H22**: integración para bash (Linux) para que el orquestador funcione sin «Marcar terminada».
12. **H21**: actualizador en Linux.
13. **H20**: proyectos guardados con varios agentes.
14. **H9**: no reescribir `config.toml` por un Ctrl+=.
15. **H24**: reabrir las pestañas de la última vez.
16. Actualizar los `ponytail` de la sección 3.
17. Lo de severidad baja: H6, H13, H15, H16, H17, H25–H28.
