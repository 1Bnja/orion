# Structure report

Review of Orion's organization (modules, files, calls and internal dependencies) on
`main` at `6dec151`. It is a report: it does not change code. Each proposal says what to move or
unify, where, what is gained, what is risked, and how much work it is. At the end there is a
suggested order and what can be done in parallel.

**Sizes**: S = less than 1 h and a small diff; M = half a day; L = more than a day or many files.
**Blocked** = touches `src/app.rs`, `src/app/orchestrate.rs` or `src/app/orchestrate/cleanup.rs`,
which today is being edited by «Cierre instantáneo de pestañas» («Instant tab close»): it is best
to do it after that branch lands in `main`.

**Review note (2026-12-15, at `7eeca96`)**: this report is the snapshot at `6dec151`; the proposals
below are kept as written. Several of them have since landed (`src/git.rs`, `src/process.rs`,
`src/paths.rs`, `src/worktree.rs`, `src/orchestrator/{catalog,launch}.rs`,
`src/app/file_graph/sim.rs`, `src/app/restore.rs`, `src/app/render/` with the GPU grid, and
`src/shell_integration.bash`). The section «Current module tree» describes `src/` today; line
numbers and file paths in the original sections still refer to `6dec151`.

## Current module tree of `src/` (reviewed 2026-12-15)

No module was removed since `6dec151`; several files/modules were added or split out. The current tree:

- **root**
  - `main.rs` — module list, panic hook to `crash.log`, window setup and renderer fallback.
  - `agents.rs` — agent profiles and `PROVIDERS` catalog; re-exports the worktree module.
  - `app.rs` — `Orion`, `Tab`/`Content`, actions, shortcuts, frame `logic`/`ui` (still the large
    file; the proposed `tab`/`view`/`launch` cuts are not done).
  - `assistant.rs` — assistant logic (suggests a fix through Ollama or an OpenAI-compatible API).
  - `backdrop.rs` — Mica/acrylic/vibrancy behind the window.
  - `blocks.rs` — command blocks from OSC 133 marks.
  - `cli_models.rs` — models offered by each agent CLI.
  - `colors.rs` — themes, ANSI palette, truecolor, minimum contrast.
  - `config.rs` — `config.toml`, `window.json`, `data_file`, `write_atomic`, settings parsing.
  - `file_graph.rs` — file and link graph engine (no egui); used by the map and orchestrator.
  - `fonts.rs` — font discovery and loading.
  - `git.rs` — **new** (split from `update::quiet`/`agents::git` logic): single git runner
    (`command`, `git`) with `GIT_TERMINAL_PROMPT=0`, `GIT_EDITOR=true` and null stdin.
  - `git_graph.rs` — data for the Graph tab (branches, commits, lanes).
  - `git_ops.rs` — git operations for the Graph tab and `deletable` for branch deletion.
  - `grid.rs` — terminal grid geometry.
  - `i18n.rs` — translation lookup (`t`, `tf`), language selection and key tests.
  - `i18n/{agents,git,settings,ui}.rs` — translation tables per area.
  - `icon.rs` — app icon drawn in code.
  - `input.rs` — keyboard/mouse input to shell bytes.
  - `links.rs` — URL and `file:line` links (`link_at`, `split_location`).
  - `local_models.rs` — Ollama models and templates.
  - `logo.rs` — agent logos from `assets/agents`.
  - `orchestrator.rs` — planning, plan editing and submission; declares `catalog` and `launch`.
  - `orchestrator/catalog.rs` — **new** (split from `orchestrator.rs`): planners, executors
    catalog, installed/available detection.
  - `orchestrator/launch.rs` — **new** (split from `orchestrator.rs`): worktree preparation,
    `task_text`/`write_task`, `run_check*`, `kill_tree`, `has_commits`, `program`,
    `agent_command`.
  - `paths.rs` — **new**: `key` path comparison (separators, trailing slash, case on Windows/macOS
    only).
  - `process.rs` — **new**: `quiet` (no console window on Windows) and `CURL`.
  - `project_map.rs` — generates and updates the project map in `AGENTS.md`.
  - `pty.rs` — PTY/ConPTY shell launch, shell kinds (`SHELLS`), OSC handling.
  - `renderer.rs` — graphics backend selection (wgpu/OpenGL) and grid renderer selection.
  - `shell_integration.bash` — **new**: bash integration (OSC 133, same marks as zsh).
  - `shell_integration.ps1`, `shell_integration.zsh` — PowerShell and zsh integration.
  - `update.rs` — self-update from GitHub Releases (Windows, macOS and Linux).
  - `usage.rs` — token/cost usage from Claude Code and Codex session files, daily limits.
  - `worktree.rs` — **new** (split from `agents.rs`): worktrees and branches (`create_worktree`,
    `remove_worktree`, `merge_branch`, `integrate`, `merged_branches`, `discard_worktree`, …).
- **`app/`**
  - `agentbar.rs`, `assist.rs`, `chrome.rs`, `home.rs`, `macmenu.rs`, `menu.rs`, `overlay.rs`,
    `palette.rs`, `panes.rs`, `project.rs`, `review.rs`, `session.rs`, `settings.rs`,
    `settings_agents.rs`, `settings_assistant.rs`, `settings_usage.rs`, `sidebar.rs`,
    `titlebar.rs`, `usage_panel.rs` — as described in the original report.
  - `file_graph.rs` — interactive file map view.
  - `file_graph/sim.rs` — **new** (split from `app/file_graph.rs`): force-directed physics with
    Barnes–Hut; no drawing.
  - `frame_stats.rs` — **new**: `ORION_FRAME_STATS=1` frame/CPU diagnostics in the real app.
  - `graph.rs`, `graph_actions.rs`, `graph_panels.rs` — Graph tab (still flat prefixes, not
    `graph/`).
  - `orchestrate.rs` — orchestrator tab state/actions (still no `orchestrate/{run,store}.rs`).
  - `orchestrate/cleanup.rs`, `orchestrate/graph.rs`, `orchestrate/view.rs` — as described.
  - `orchestrate/review.rs` — **new**: «Revisar cambios» view for one subtask (commits, files,
    diff, approve/discard/request changes).
  - `render.rs` — terminal drawing; declares the render submodules.
  - `render/grid_build.rs` — **new**: snapshot of the grid (`GridFrame`) built from `Term`.
  - `render/grid_frame.rs` — **new**: the `GridFrame` contract shared by egui and GPU renderers.
  - `render/frame_cost.rs` — **new**: CPU frame cost harness without a window.
  - `render/golden.rs` — **new**: golden triangle snapshots for the egui path.
  - `render/gpu.rs` + `render/gpu/{atlas,compare,cost,glyphs,headless,pane,pipeline,row}.rs` and
    `render/gpu/grid.wgsl` — **new**: GPU grid renderer, glyph atlas, pipeline, measurement and
    comparison tests.
  - `restore.rs` — **new**: saves/restores tabs in `session.json` (`Saver`, `restore_session`,
    `reopen`, resume/fresh card for agents).

## Prioritized summary

| # | Proposal | Value | Risk | Size | Parallel? |
|---|-----------|-------|--------|--------|------------|
| 1 | Update «Estructura» (Structure) and the map in `AGENTS.md` | high | none | S | yes |
| 2 | One git runner (`agents::git` + `git_ops::command`) and move `update::quiet` out of the updater | high | low | S–M | yes (does not touch blocked files) |
| 3 | Discard a subtask with `agents::discard_worktree` (possible bug) | high | low | S | blocked |
| 4 | Helper `background(ctx, f) -> Receiver<T>` for thread+channel | medium | low | S (+ gradual adoption) | yes, per file |
| 5 | Unify loading of Ollama models in Settings | medium | low | S | yes |
| 6 | One shared `same_path_key` (today it exists twice) | medium | low | S | partial (blocked in `app.rs`) |
| 7 | `config::data_file(name)` for the `.json` files next to `config.toml` | medium | low | S | partial |
| 8 | Remove old `#![allow(dead_code)]` (`git_ops`, `chrome::Icon`) | low | none | S | yes |
| 9 | Move out of `app.rs`: `tab.rs`, `view.rs` (view and drag), `launch.rs` (agents and worktrees) | high | medium | M each | blocked; among themselves, in series |
| 10 | Split `agents.rs` into the catalog (`agents.rs`) and worktrees (`worktree.rs`) | medium | low | M | yes, after 2 |
| 11 | Split `orchestrator.rs` into `orchestrator/{catalog,launch}.rs` | medium | low | M | yes |
| 12 | Split `app/orchestrate.rs` into `orchestrate/{run,store}.rs` | medium | medium | M | blocked |
| 13 | `app/graph*.rs` → `app/graph.rs` + `app/graph/{actions,panels}.rs` | low | low | S (move only) | yes, but it conflicts with anyone editing the Graph |
| 14 | Move the simulation out of `app/file_graph.rs` into a module without egui | medium | low | M | yes |
| 15 | Lower visibility (`pub` → `pub(crate)`/private) | low | none | S | yes, per file |
| 16 | Tests: see the «Tests» section | medium | none | S each | yes |

The most valuable with the least risk: 1, 2, 3, 5 and 8. The large file splits (9, 12) give the
most relief but wait until `app.rs` is freed up.

---

## 1. Outdated `AGENTS.md`

The «Estructura» (Structure) section does not name several modules that exist, and the generated
map has fallen behind:

- **Missing from «Estructura»**: `src/i18n.rs` and `src/i18n/` (they only appear in Convenciones
  («Conventions»)), `src/cli_models.rs`, `src/assistant.rs` (+ `app/assist.rs`,
  `app/settings_assistant.rs`), `src/file_graph.rs` (+ `app/file_graph.rs`), and in `src/app/` also
  `settings_usage` and `usage_panel`.
- **Missing from the map** (between `<!-- orion:mapa -->`): `cli_models.rs`, `i18n.rs`, `src/i18n/*`.
  It is fixed by running `cargo test write_map -- --ignored`, not by hand.
- Headers that are out of date: `main.rs` says «para Windows 11» («for Windows 11») (today there are
  three systems); `config.rs` says `%APPDATA%\orion\config.toml` (on Mac and Linux it is a different
  folder); the comment in `git_ops.rs` says «Todavía nada llama a este módulo» («Nothing calls this
  module yet») and the whole Graph uses it.

**Proposal**: in «Estructura», add a **Asistente** (Assistant) line (`assistant.rs` → `app/assist`,
`app/settings_assistant`), add `file_graph.rs` to **Git**/**Agentes** (Agents) as «the file map and
its links (used by the orchestrator and the Map tab)», add `cli_models.rs` to **Agentes**, `i18n.rs`
to **Estado** (State), and `settings_usage`/`usage_panel` to **Consumo** (Usage). Explain in one
sentence the convention already in use but not written down: **the logic lives in `src/x.rs` and its
window in `src/app/`** (`orchestrator` → `orchestrate`, `assistant` → `assist`, `git_graph`/`git_ops`
→ `graph*`, `file_graph` → `app/file_graph`, `usage` → `usage_panel`).

- Files: `AGENTS.md`, the headers of `src/main.rs`, `src/config.rs`, `src/git_ops.rs`.
- Risk: none. Size: S. Parallel: yes (it is the only text nobody else is editing; the headers are one
  line each).

## 2. Duplicated logic

### 2.1 Two ways to run git (and the process helper lives in the updater)

Today there are two runners with different rules:

| | `agents::git` (`src/agents.rs:401`) | `git_ops::command`/`output` (`src/git_ops.rs:48`) |
|---|---|---|
| Used by | `agents`, `git_graph` (11 calls), `graph_actions`, `orchestrate`, tests | only `git_ops` |
| `GIT_TERMINAL_PROMPT=0`, `GIT_EDITOR=true`, null stdin | **no** | yes |
| Output | trimmed (`trim`) | as is (+ stderr separately) |
| Messages | fixed in Spanish («no encuentro git» — "can't find git") | through `tf` |

In addition, there are three hand-written `quiet("git")` calls: `file_graph.rs:148` (`ls-files -z`),
`usage.rs:761`, and `git_ops` itself. And `update::quiet` (creating a process without a console
window on Windows) is used by 12 files that have nothing to do with the updater (`agents`,
`assistant`, `links`, `local_models`, `orchestrator`, `git_ops`, `file_graph`, `usage`…).

**Proposal** (without rewriting calls):

1. Move `quiet` (and `CURL`) from `update.rs` to a small module `src/process.rs`; in `update` keep a
   `use crate::process::quiet`. The calls only change their path.
2. Create `src/git.rs` with `git(dir, args) -> Result<String, String>` (today's version in `agents`,
   with the non-interactive environment of `git_ops::command`) and `git_raw(dir, args) -> Command` for
   those that need bytes (`ls-files -z`) or untrimmed stdout (`git_graph.rs:370` notes it in a
   `ponytail` comment). `agents::git` stays as a re-export (`pub(crate) use crate::git::git;`) until
   the calls are changed, so nobody has to touch blocked files.
3. `git_ops::command` becomes `git::git_raw` + its messages.

- Benefit: one single place to decide «git never waits for a password» («git never gets stuck waiting
  for a credential»); today an `agents::git` against a remote with credentials could hang the thread
  that calls it.
- Risk: low. Be careful with the `trim`: `agents::git` trims and some code depends on that. Keep the
  behavior of each function as it is.
- Size: S for (1), M for (2)+(3). Parallel: yes; it does not touch blocked files if the re-export is
  used.

### 2.2 Deleting worktrees and branches: four similar paths

`agents.rs` already has the primitives (`remove_worktree`, safe and with retries, `discard_worktree`
with `--force`, `delete_if_integrated`, `free_branch`, `delete_merged`). But the callers repeat the
part «close the tabs that have a shell inside first»:

- `Orion::discard_tab` (`src/app.rs:1402`): closes the worktree's tabs and calls
  `discard_worktree`.
- `Orion::discard` of the orchestrator (`src/app/orchestrate.rs:1428`): closes the worktree's tabs and
  does `remove_worktree` **+** `git branch -D` by hand.
- `clean_plan` (`src/app/orchestrate/cleanup.rs:152`) and `close_tab` (`src/app.rs:1261`):
  `remove_worktree`.
- `git_ops::delete_branch` and `agents` (`branch -D`) are the same operation with two runners.

**Possible bug** in `orchestrate.rs:1451`: `remove_worktree` already deletes the branch if it is
integrated and returns `Ok(true)`; the next `branch -D` then fails («branch not found»), and the user
sees «No pude descartar…» («I couldn't discard…») even though it was discarded, and the subtask is not
marked as blocked. In addition, `remove_worktree` does not use `--force`: with uncommitted changes the
discard fails, while the function's comment says it deletes «aunque no esté fusionada» («even if it is
not merged»). `agents::discard_worktree` does exactly what the comment promises.

**Proposal**: (a) in `orchestrate.rs` use `agents::discard_worktree(&repo, &tree, &branch)`; (b) a
method `Orion::close_tabs_in(worktree: &Path)` (the loop of `same_path_key` + `remove_tab` that today is
in `discard_tab` and in `discard`), used by both.

- Risk: low; (a) changes one line. Add a test in `agents.rs` for the case «integrated branch +
  discard» if you want to pin it down.
- Size: S. Parallel: **blocked** (the three files belong to «Cierre instantáneo», which is exactly about
  closing tabs; that task should know about this).

### 2.3 Thread + channel + `request_repaint`

The same 5-line pattern appears at least 14 times:

```rust
let (tx, rx) = mpsc::channel();
let ctx = ctx.clone();
std::thread::spawn(move || {
    let _ = tx.send(trabajo());
    ctx.request_repaint();
});
self.algo = Some(rx);
```

In `app.rs` (962 worktree, 1211 clean worktrees, 2537 the tab's repo), `app/graph.rs` (1434, 1527),
`app/graph_actions.rs:524`, `app/graph_panels.rs` (170, 226, 242), `app/file_graph.rs:1629`,
`app/orchestrate.rs` (384, 747, 1102, 1242, 1315, 1372), `usage.rs:823`. On the other side, the
`try_recv` with `TryRecvError::Empty`/`Disconnected` is also repeated.

**Proposal**: in `src/app/` (it needs an `egui::Context`), a free function, no trait or new type:

```rust
/// Corre `job` en un hilo y avisa a la ventana al terminar.
pub(super) fn background<T: Send + 'static>(
    ctx: &egui::Context,
    job: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T>
```

(The doc comment says: «Runs `job` on a thread and notifies the window when it finishes».)

Adopt it file by file, starting with the ones that are not blocked (`graph*`, `file_graph`).
`update.rs` (shared state in an `Arc`) and `settings_*` (an `Arc<Mutex<Vec>>`, see 2.4) have a different
shape: do not force them.

- Risk: low (same behavior). Size: S to create it + S per file.
- Parallel: creating the helper in a new file (`src/app/background.rs`) and declaring it in `app.rs` is
  one line in a blocked file; if that is a problem, put it in `app/chrome.rs` or wait.

### 2.4 Ollama models in Settings, copied

`settings_assistant.rs:164-183` and `settings_agents.rs:524-543` are the same code (fields
`models: Arc<Mutex<Vec<String>>>` + `models_asked: Option<Instant>`, the thread that calls
`local_models::ollama_models()`, the double `request_repaint_of`, the `lock().unwrap_or_else`).

**Proposal**: a `struct OllamaModels { list, asked }` with `fn get(&mut self, ctx) -> Vec<String>` in
`settings.rs` (or `settings_agents.rs`), used by both sections.

- Risk: low. Size: S. Parallel: yes.

### 2.5 Comparing paths

`same_path_key` (`app.rs:727`) and `usage::path_key` (`usage.rs:699`) are the same function (backslashes
to `/` + lowercase). Move it to one place (`config.rs`, or the `src/git.rs` of 2.1) and use it from both.
Note: lowercasing is correct on Windows and on the default macOS disk, but on Linux two folders that
differ only in case would be confused; if that ever matters, the function should decide it with
`cfg!(windows)`/`cfg!(target_os = "macos")` in that single place.

- Risk: low. Size: S. Parallel: `usage.rs` yes; `app.rs` blocked.

### 2.6 The `.json` files next to `config.toml`

Four almost identical functions: `graph.rs:314 prefs_path`, `orchestrate.rs:360 stored_path`,
`project.rs:35 saved_path`, `config.rs:832 window_path`. Three have the guard
`if cfg!(test) { return None }` and **`project.rs` does not** (today no test calls `save_saved`, but the
day one does it would overwrite the user's projects).

**Proposal**: `config::data_file(name: &str) -> Option<PathBuf>` with the test guard inside. Each caller
is one line.

- Risk: low. Size: S. Parallel: `graph.rs`, `project.rs`, `config.rs` yes; `orchestrate.rs` blocked (it
  can keep its function until later).

### 2.7 Test repositories in the tests

Seven test modules build their temporary repo by hand (`git init`, `user.email`, initial commit, folder
in `temp_dir()` with the pid): `agents.rs` (`repo_with_agent`, `commit_file`), `git_graph.rs`
(`temp_repo`, `run`), `git_ops.rs` (`temp_repo`, `Temp`, `git`), `graph_actions.rs`, `orchestrator.rs`,
`project_map.rs`, `project.rs`. `git_ops` also deletes the folder when it finishes (`Temp` with `Drop`),
and the others do not.

**Proposal**: a `#[cfg(test)] mod test_repo;` in `main.rs` with `TempRepo::new(nombre)` (creates it,
configures the user, deletes it on `Drop`) and `commit(archivo, texto)`. It is an exception to «the tests
go at the end of the same file», so **check it first**; the alternative without an exception is to leave
`git_ops::tests::temp_repo` as `pub(crate)` inside `#[cfg(test)]` and have the others use it.

- Risk: none in production. Size: M (many files, mechanical changes). Parallel: per file.

## 3. Large files

Lines of code, not counting the `mod tests`:

| File | Code | Tests |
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

### 3.1 `src/app.rs` (blocked)

Today it gathers four things that barely touch each other. Cuts from lowest to highest risk, all as
submodules of `app` (so they still see the private fields of `Orion`, as `session`, `panes`, etc. already
do):

1. **`app/tab.rs`** — `Content`, `Tab` and its `impl` (lines 75-352), the titles (`SHELL_NAMES`,
   `says_what_it_does`, `without_folder`, `meaningful_row`, `last_row`, `plain_title`, `tab_label`,
   `agent_logo`, 354-412 and 676-713), `grouped_order` and `repo_to_check`. ~450 lines, almost all pure
   functions with their tests (the title and grouping tests move with them). Low risk.
2. **`app/view.rs`** — the split view and dragging: `split`, `split_auto`, `view_full`, `move_tab`, `hide`,
   `sync_view` (1432-1566), `draw_panes`, `draw_alone`, `drop_tab` (1840-2193), and the free functions
   `glide`, `DropOption`, `moved`, `drop_options`, `pick_drop`, `arrange_view`, `FULL_VIEW`, `draw_grip`,
   `PANE_*`, `MAX_PANES` (2194-2344). ~650 lines. `panes.rs` already has the `Split` tree; this is what
   draws it and reorders it. Low-to-medium risk (a lot of `Orion` state, but it is only moved).
3. **`app/launch.rs`** — opening agents and projects: `AgentChoice`, `WorktreeJob`, `new_tab`,
   `open_agent`, `open_provider`, `launch_agent`, `finish_worktrees`, `repo_busy`, `providers`,
   `broken_providers`, `agent_choices`, `saved_logo`, `open_project`, `launch_project`, `open_saved`,
   `clean_worktrees`, `merge_tab`, `discard_tab`, `open_review` (895-1430). ~500 lines. It is what
   most collides with «Cierre instantáneo» (closing and cleaning up), so it goes last.

What remains in `app.rs`: `Orion`, `new`, `Action` + `apply_action`, `shortcuts`, `watch_config`,
`collect_alerts`, the toast and `eframe::App` (`logic`/`ui`). About 1100 lines.

`Action` + `apply_action` + `shortcuts` (~240 lines) could go to `app/actions.rs`, but they are the index
of what the app does: leaving them in `app.rs` helps reading it. I do not recommend it.

- Size: M per cut. Parallel: **no** among themselves (all three edit `app.rs`); one per PR.

### 3.2 `src/app/orchestrate.rs` (blocked)

It already has `view`, `graph` and `cleanup` separate. Two clear blocks remain:

- **`orchestrate/run.rs`**: the state of each subtask, `Run` and its `impl` (50-215), `Step`,
  `interrupted`. Pure, with a good part of the `orchestrate.rs` tests (retry, blocks).
- **`orchestrate/store.rs`**: saving and restoring plans, `Prefs`, `Stored`, `parse_stored`,
  `split_stored`, `stored_path`, `planner_index`, and from `Orchestrators` `restore`, `from_stored`,
  `persist`, `mark_saved`, `stored` (299-370 + 435-683). Its tests (`a_saved_plan_…`,
  `the_old_single_plan_file_still_reads`, …) move with it.

`orchestrate.rs` is left with `Orchestrate`, `Orchestrators` (the window's part) and the `impl Orion`
that advances the plan. Low-to-medium risk. Size: M. Parallel: blocked.

### 3.3 `src/orchestrator.rs`

1192 lines of logic with four parts that do not call each other in a circle:

- **catalog** (20-305): `PlannerCli`, `planners`, `catalog*`, `ExecutorSource`, `installed`, `problem`,
  `unavailable`, `detected_codex_models`.
- **planning** (305-660): `Subtask`, `schema`, instructions, `plan`, `cancel`, `parse_*`.
- **editing the plan** (660-957): `map_files`, `forbid_parallel`, `clashes`, `add/remove_subtask`,
  `toggle_dependency`, `gate`, `Dep`, `Gate`.
- **launching and checking** (957-1192): `prepare_worktree`, `Conflict`, `run_check*`, `kill_tree`,
  `has_commits`, `program`, `agent_command`.

**Proposal**: `src/orchestrator.rs` + `src/orchestrator/catalog.rs` and `src/orchestrator/launch.rs`
(the two ends, the most independent ones), with `pub(crate) use` in `orchestrator.rs` so no call changes.
Planning and editing stay together: they share `Subtask` all the time.

- Risk: low. Size: M. Parallel: yes (nobody is editing it now), but it is better after 2.1 if `launch`
  ends up using `crate::git`.

### 3.4 `src/agents.rs`

It is two modules in one: the **CLI catalog** (`Provider`, `PROVIDERS`, `slug`, finding binaries,
`locate`, `installed`, `broken`, `launch_input`; 14-398 and 628-647) and **git/worktrees** (`git`,
`repo_root`, `create_worktree`, `worktree_*`, `orion_worktrees`, `free_branch`, `remove_worktree`,
`is_dirty`, `branch_exists`, `delete_if_integrated`, `current_branch`, `branch_summary`, `merge_branch`,
`integrate`, `integrated`, `Merged`, `merged_branches`, `delete_merged`, `discard_worktree`; 399-857).

**Proposal**: move the second half to `src/worktree.rs` (or inside the `src/git.rs` of 2.1) with a
temporary `pub(crate) use crate::worktree::*;` in `agents.rs`, so the blocked callers are not touched.
The git tests (`repo_with_agent` and following) move with it.

- Benefit: `git_graph` and the Graph stop depending on «agents» to run git, which today is hard to read.
  Risk: low. Size: M. Parallel: yes, after 2.1.

### 3.5 `src/app/graph*.rs`

`graph.rs`, `graph_actions.rs` and `graph_panels.rs` are already well divided by responsibility. The only
issue is the shape: the orchestrator uses a folder (`orchestrate.rs` + `orchestrate/`) and the Graph uses
prefixes. Moving them to `app/graph.rs` + `app/graph/{actions,panels}.rs` is just a rename (and changing
`super::` to `super::super::` in a few lines). Low value; do it only if nobody else is touching the Graph,
because a `git mv` collides with any edit in progress.

### 3.6 `src/app/file_graph.rs`

It mixes the view (camera, toolbar, inspector, `canvas`) with a physics simulation (`Forces`, `QuadTree`,
`QuadNode`, `pair_repulsion`, `Simulation`, 60-712) that draws nothing and only uses `Pos2`/`Vec2`. Moving
it to `app/file_graph/sim.rs` leaves ~1000 lines of UI and a part that can be tested on its own (that the
step converges, that Barnes-Hut gives the same result as the pairwise calculation with few nodes).

- Risk: low. Size: M. Parallel: yes.

About the two `file_graph.rs` files: they follow the logic/view convention (like `git_graph` → `app/graph`),
and the one at the root does not depend on egui, as its header promises. They are fine; they only lacked
documentation (point 1). They are not dead code either: the Map tab, the orchestrator (`map_files`,
`clashes`) and `orchestrate/view.rs` use them.

### 3.7 `assistant.rs` / `assist.rs`

Same pattern (logic in `src/`, tab in `src/app/`, section in `settings_assistant.rs`). The similar name
confuses less once `AGENTS.md` states the rule (point 1). No need to rename.

## 4. Coupling and visibility

- **Logic that depends on the UI**: little and reasonable. `update.rs`, `usage.rs` and `orchestrator.rs`
  receive an `egui::Context` only for `request_repaint` from their thread; `config.rs` uses
  `egui::Color32` for the theme colors. It is not worth abstracting (it would be a trait with a single
  implementation). `file_graph.rs`, `git_graph.rs`, `git_ops.rs` and `agents.rs` do not touch egui.
- **UI doing domain work**:
  - `app.rs` decides which worktrees to delete in `clean_worktrees` (1196) and in `close_tab`: the «what
    to delete» could be a function of `agents` (`unused_worktrees(repos, in_use)`) that can be tested
    without a window. Blocked.
  - `orchestrate.rs:1451` builds its own branch discard (see 2.2).
  - `graph_actions.rs` calls `agents::git` directly in two places (39 and 1182) instead of going through
    `git_ops`/`git_graph`. Minor.
- **`agents` as a git dependency**: `git_graph` (11 calls), `graph_actions` and the tests use
  `crate::agents::git`. It is solved with 2.1 + 3.4.
- **Visibility**:
  - `git_ops.rs` (42), `git_graph.rs` (18) and `file_graph.rs` (4) use `pub` while the rest of the project
    uses `pub(crate)`. In a binary it is the same, but it breaks the rule used everywhere else: switching
    to `pub(crate)` is a mechanical replacement.
  - `app/menu.rs` declares `SettingsMenu` and 23 `pub(crate)` fields that only `app` uses: `pub(super)`
    is enough (likewise 6 in `settings.rs` and 3 in `render.rs`).
  - `pub(crate)` items that nobody uses outside their file (candidates for private; review one by one
    because some appear in public signatures): `assistant::{Preset, parse_suggestion, redact}`,
    `cli_models::parse_codex_cache`, `colors::{default_color, MIN_CONTRAST}`,
    `config::{config_text, ColorSettings, parse_settings}`, `file_graph::{MAX_FILE_BYTES, MIN_RADIUS,
    MAX_RADIUS}`, several in `fonts.rs` (`FontFile`, `face_weight`, `registry_fonts`, `find_font`,
    `is_monospace`, `family_name`, `fonts_dir`, `font_definitions`), `i18n::set_lang`, `icon::{to_ico,
    to_png}`, `local_models::parse_ollama_list`, `orchestrator::{PlannerCli, CHECK_FILE, Conflict}`,
    `pty::{PtyWriter, spawn_program}`, `usage::ClaudeCache`. (Some are used only by the tests in the same
    file: with `super::*` they still see them even if they are private.)

## 5. Dead code

- `#![allow(dead_code)]` in `src/git_ops.rs:4` with the comment «Todavía nada llama a este módulo» («Nothing
  calls this module yet»): today all its public functions have callers. Remove the `allow` and let clippy
  say whether anything private is left over.
- `#[allow(dead_code)]` on `chrome::Icon` (`src/app/chrome.rs:20`, «son para las acciones de git de la
  tarea siguiente» — "they are for the git actions of the next task"): all the variants are used. Remove it.
- I did not find entire modules without use. `file_graph`, `assistant`, `cli_models` and `local_models`
  have callers.

Risk: none. Size: S. Parallel: yes (if clippy flags something, delete it or justify it with a
`ponytail:` comment).

## 6. Tests

What has no tests and would be worth covering, from most to least valuable (all without network or agents,
as the convention requires):

1. **Discarding a subtask** (2.2): a test in `agents.rs` that does `remove_worktree` + deleting the branch on
   an already integrated branch pins the bug and its fix. S.
2. **`app/orchestrate/cleanup.rs`**: it only tests the text of the summary. `clean_plan` decides what is
   deleted and what is kept (dirty, not integrated); if «what to delete» moves to a pure function (section 4),
   it can be tested without a window. M, blocked.
3. **`app/review.rs`** (0 tests): `Review::load` (no worktree, no branch) is the only part with logic;
   `agents::branch_summary` and `merge_branch` are already covered. Low value, S.
4. **`links.rs`**: a single test for `link_at`; `split_location` (`archivo:12:5`, `archivo(12,5)`, Windows
   paths with `:` such as `C:\x.rs:3`) deserves its own cases. S.
5. **`update.rs`**: `is_newer` and `version_from_url` are there; `asset_name` per system is missing. S.
6. **`app/settings_assistant.rs`** and **`app/menu.rs`** (0 tests): almost all of it is drawing; not worth it
   until they have their own logic.
7. **The simulation of `file_graph`** if it is split out (3.6): convergence and Barnes-Hut against the direct
   calculation.

## 7. Order and parallelism

**Now, in parallel with each other** (they do not touch `src/app.rs`, `orchestrate.rs`, `cleanup.rs` or
`docs/qa-informe.md`):

- A: point 1 (`AGENTS.md`, headers) + 5 (the `allow(dead_code)`s).
- B: 2.1 step 1 (`src/process.rs`) and then steps 2-3 (`src/git.rs`), with a re-export in `agents`.
- C: 2.4 (Ollama in Settings) + 2.6 without `orchestrate.rs` (`graph.rs`, `project.rs`, `config.rs`).
- D: 3.3 (`orchestrator/`), 3.6 (simulation of `file_graph`).
- E: tests 4 and 5.

B and D touch each other if D changes `run_check`/`program` and B moves `quiet`: do B step 1 first; it is one
line per caller.

**After B**: 3.4 (`worktree.rs`), and the `pub` → `pub(crate)` changes in `git_ops`/`git_graph`.

**After «Cierre instantáneo de pestañas» («Instant tab close») lands**, in series because they all edit
`app.rs`:

1. 2.2 (discard with `discard_worktree` + `close_tabs_in`) and test 1.
2. 2.3 (`background`) in `app.rs` and `orchestrate.rs`; 2.5 and 2.6 in those files.
3. 3.1 cuts: `tab.rs`, then `view.rs`, then `launch.rs`.
4. 3.2 (`orchestrate/{run,store}.rs`).

What I do **not** recommend: rewriting the git runners into a `Repo` type with methods, a trait for
«background work», or moving to a workspace with several crates. The project is a single binary on
purpose, and the cuts above are enough so that no file goes past ~1500 lines of code.
