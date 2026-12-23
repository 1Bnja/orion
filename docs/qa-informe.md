# QA report: bugs, gaps and improvements

Review of the code at `6dec151` (branch `orion/qa-y-gaps-funcionales-1`). It is a read-through of the
main flows from start to finish, not a refactor: no source code was touched. The line numbers are the
ones from that commit.

**Review note (2026-12-15, at `7eeca96`)**: every finding below was checked against the current
tree. Items marked **Resolved** cite the file and function where the fix now lives; open or partial
items carry current `file:line` references. The original line numbers, the severity labels and the
command output in section 1 are from `6dec151`. Since then `src/worktree.rs` was split out of
`src/agents.rs`, so refs to `agents.rs` for git/worktree code now point to `worktree.rs`.

Out of scope, because other agents are working there: the lag when closing a tab
(`App::close_tab`/`App::remove_tab` in `src/app.rs`, and `src/app/orchestrate.rs` and
`src/app/orchestrate/cleanup.rs`). The findings that fall in those files are still named below, marked
**(file in another task)**, so that whoever owns them can pick them up.

## 1. Automatic checks

| Command | Result |
|---|---|
| `cargo fmt --check` | no differences |
| `cargo clippy --all-targets -- -D warnings` | no warnings |
| `cargo test` | `361 passed; 0 failed; 10 ignored` (the ignored ones are those that depend on the network, on an installed CLI, or write files: `real_plan`, `real_release_downloads_and_verifies`, `write_map`, etc.) |

No failures to note. Run on Windows 11; the `session.rs` tests with real PowerShell only run on Windows
(`#[cfg(all(test, windows))]`).

## 2. Findings

Severity: **high** = can lose work or leave the app in a broken state; **medium** = visible failure or
misleading behavior in a normal flow; **low** = edge case, cosmetic or debt.

### Data loss risk (worktrees and branches)

#### H1. The Graph's «Borrar ramas ya fusionadas» («Delete merged branches») deletes the worktree of an agent that is working — high
- **Resolved**: `Orion::worktrees_in_use` (`src/app.rs:1434`) feeds `GraphTab::set_in_use` (`src/app/graph.rs:1598`); `deletable` (`src/app/graph_actions.rs:1794`) filters out in-use worktrees and the plan's branches supplied by `Orion::plan_branches` (`src/app/orchestrate.rs:1007`). `merged_branches` (`src/worktree.rs:438`) also skips worktrees whose branch never moved.
- `src/worktree.rs:438` (`merged_branches`), `src/app/graph_actions.rs:510` (`ask_delete_merged`).
- `merged_branches` discards the worktrees with changes, but not the ones an open tab is using. A newly
  created worktree (`orion/x-1` at the same commit as `HEAD`) is an ancestor of `HEAD`, so `integrated`
  returns true and it appears in the list. The branches of an ongoing plan also appear:
  `graph_panels.rs:478` only adds a tooltip to them («De un plan del orquestador en curso» — "From an
  orchestrator plan in progress"), it does not remove them from the list.
- How to reproduce: open an agent with a worktree, leave it thinking before it touches a file, go to the
  Graph tab → «Borrar ramas ya fusionadas» → Borrar (Delete). `remove_worktree` removes the folder (on
  Windows, if the shell blocks it, it falls back to the `remove_dir_all` at `agents.rs:588`) and the agent
  is left in a folder that no longer exists. Its tab still believes it has a worktree.
- Fix: pass the Graph tab the paths in use (as `set_plan_branches` already does in `app.rs:2558`) and
  exclude them in `ask_delete_merged`/`delete_merged`; also exclude the branches in `plan_branches`.

#### H2. «Limpiar worktrees» («Clean worktrees») can delete one that is being created — medium
- **Resolved**: `Orion::clean_worktrees` (`src/app.rs:1381`) returns early via `Orion::creating_worktrees` (`src/app.rs:1443`, checks `worktree_jobs` and `Orchestrators::starting` at `src/app/orchestrate.rs:560`) and shows a toast asking to wait.
- `src/app.rs:1381-1391` (`clean_worktrees`), `src/app.rs:1434-1445` (`worktrees_in_use`, `creating_worktrees`).
- `in_use` comes only from `tab.worktree`. While the `create_worktree` thread works, the tab does not yet
  have a `worktree`: it is only set in `finish_worktrees` (`app.rs:1064`). If «Limpiar worktrees» runs at
  that moment, the new worktree (clean and with the branch at `HEAD`, that is, «integrated») is deleted
  along with its branch; then `finish_worktrees` writes `cd` to a folder that no longer exists. The same
  happens with the worktrees the orchestrator prepares (`orchestrate.rs:1240`).
- Fix: make `clean_worktrees` not run while there are `worktree_jobs` or an orchestrator `starting`, or add
  the expected paths (`worktree_path(repo, rama)`) to `in_use`.

#### H3. «Borrar…» («Delete…») a branch from the Graph removes the worktree even if a tab uses it, and does not restore it if it fails — medium
- **Resolved**: `free_branch` (`src/worktree.rs:192`) refuses when the worktree is in `in_use` (`:197`) and returns without touching it when `git_ops::deletable` (`src/git_ops.rs:378`) says `branch -d` would fail (`src/worktree.rs:200`). `graph_actions.rs:1438-1452` passes the Graph's `in_use` paths.
- `src/app/graph_actions.rs:1438-1452`.
- `free_branch` removes Orion's worktree before `branch -d`. If the branch is not merged, `-d` fails and the
  worktree is already gone. And it does not check whether there is a tab inside: on macOS/Linux the folder
  disappears with the agent still running.
- Fix: check beforehand whether `-d` is going to pass (`integrated`, or `git branch --merged`) and, if not,
  do not touch the worktree; exclude worktrees with an open tab (as in H1).

#### H4. «Fusionar en …» («Merge into …») does not warn that uncommitted changes in the worktree are left out — medium
- **Resolved**: `merge_branch` (`src/worktree.rs:315`) refuses when the agent's worktree is dirty (`:317-319`) or the branch has no commits of its own (`:320-323`), and `Orion::merge_tab` (`src/app.rs:1603`) shows that error in the notice. The sidebar merge goes through the same `Action::Merge` (`src/app/sidebar.rs:1416`).
- `src/app.rs:1603-1621` (`merge_tab`), `src/worktree.rs:315-325` (`merge_branch`), `src/app/review.rs:123-126`.
- `merge_branch` only requires the main checkout to be clean. If the agent left uncommitted changes, only
  the commits are merged, and the notice says «orion/x-1 fusionada en main» («orion/x-1 merged into main»).
  With zero commits, the merge is a no-op («Already up to date») and the notice still says «fusionada».
  The «Ver cambios» («View changes») window shows the yellow notice (`review.rs:104`), but the sidebar menu
  (`sidebar.rs:649`) merges without opening it.
- Fix: in `merge_tab`, if `is_dirty(worktree)` or `branch_summary.commits` is empty, do not merge and say
  so («el agente tiene cambios sin commitear» — "the agent has uncommitted changes" / «no hay commits que
  fusionar» — "there are no commits to merge").

#### H5. The orchestrator's «Descartar» («Discard») fails if the worktree has changes, and can report an error after having deleted — medium **(file in another task)**
- **Resolved**: `Orion::discard` (`src/app/orchestrate.rs:1680`) calls `agents::discard_worktree` at `:1705`; `worktree::discard_worktree` (`src/worktree.rs:547`) forces removal and treats a missing folder or branch as discarded.
- `src/app/orchestrate.rs:1680-1716`.
- It uses `remove_worktree` (without `--force`): with uncommitted changes it fails, even though the button
  says «Descartar» and the tab's button (`discard_tab` → `discard_worktree`, `agents.rs:849`) does force it.
  In addition, `remove_worktree` already deletes the branch if it is integrated; the `branch -D` that follows
  fails («branch not found»), the `match` falls into `Err`, it warns «No pude descartar» («I couldn't discard»)
  and the subtask does not move to `Blocked`, even though the worktree and the branch are already gone.
- Fix: use `agents::discard_worktree` (the same one the tab uses) and treat «the branch no longer exists» as
  success.

#### H6. Two `git worktree add` at the same time can pick the same name — low
- **Resolved**: `worktree::create_worktree` (`src/worktree.rs:75-80`) retries with the next `n` when `git worktree add` fails with "already exists" (`n < 100`), so a lost race no longer fails the launch.
- `src/worktree.rs:57-85` (`create_worktree`).
- It looks for the first free `slug-N` and then creates it: there is no lock between the two steps. The
  orchestrator serializes its own per project (`orchestrate.rs:1226`), but `launch_agent` does not. Opening
  a profile with `worktree = true` twice in a row, or a `[[agent]]` profile with the same name as a provider
  (`project.rs:581` launches both), makes the second one fail with «already exists».
- Fix: if `git worktree add` fails because the branch or the folder already exists, continue with the next `n`
  instead of returning the error.

#### H7. The Graph bar's `Pop` always takes `stash@{0}`, without checking which one it is — medium
- **Resolved**: the bar stores the `stash@{0}` commit (`src/app/graph_actions.rs:443`) and its Pop button calls `git_ops::stash_check(r, 0, &hash)` before `stash_pop` (`src/app/graph_actions.rs:785-790`).
- `src/app/graph_actions.rs:785-790`.
- The stash stack is a single one shared by all worktrees (`git_ops.rs:444` says so), and the stash context
  menu already uses `stash_check` (`graph_actions.rs:1477`). The bar's button does not: if an agent ran
  `stash push` in its worktree between the moment the bar was painted and the click, its stash is applied
  and deleted in the main repo.
- Fix: store the hash of `stash@{0}` that the bar was painted with and go through `stash_check(repo, 0, &hash)`
  before the pop, as the menu does.

#### H8. Closing Orion (or a tab) with agents working does not ask for confirmation — medium
- **Resolved**: `Orion::ui` handles `close_requested` and sends `ViewportCommand::CancelClose` when any tab has `working(tab)` (`src/app.rs:3088-3092`, `working` at `:3106`); `Orion::close_window` (`:3116`) shows «Hay agentes trabajando» with «Cerrar igual». `Action::CloseTab` asks the same way for a single working tab (`src/app.rs:1960-1962`).
- `src/app.rs:3088-3092`, `src/app.rs:3116-3188`, `src/app.rs:1960-1962`.
- Cmd/Ctrl+Q or the window's X kills all the shells: the agents are cut off in the middle of a change, without a commit. In the orchestrator, their subtasks are left `Closed` when reopening. The same happens with `CloseTab` on a tab with `AgentStatus::Running`.
- Fix: if any tab has `agent_status() == Some(Running)`, cancel the close (`ViewportCommand::CancelClose`) and show a warning with «Cerrar igual».

#### H9. Saving from the UI erases the comments in `config.toml` — medium
- **Still open**: `config::config_text` (`src/config.rs:46`, `ponytail` at `:45`) still regenerates the whole file. Triggered by `Action::FontSize` (`src/app.rs:1983`), `Action::Theme` (`:2016`), `Action::Backdrop` (`:2011`) through `Orion::change_settings` (`src/app/menu.rs:229`) → `save_config` (`:241`) → `config::save_settings` (`src/config.rs:295`), and any change in Settings.
- `src/config.rs:44-46`, `src/app.rs:1983-2020`, `src/app/menu.rs:229-249`.
- The `ponytail` assumes it, but the trigger is too easy: Ctrl+= rewrites the whole file and deletes the comments the user left in their `[[agent]]`/`[[executor]]` sections.
- Fix: `toml_edit` (the `ponytail` already suggests it; it is a new dependency, so ask first) or, without a dependency, do not save the font size from Ctrl+=/− in `config.toml` and leave it in `window.json`.

### Heavy work on the window thread

The `ponytail` comments say «git tarda poco» («git is quick»), but these cases run processes that can take
seconds and freeze the window:

#### H10. «Fusionar» («Merge») runs `git merge` on the window thread — medium
- **Still open**: `Orion::merge_tab` (`src/app.rs:1603-1621`) calls `agents::merge_branch` (`src/worktree.rs:315`) → `merge_commits` (`:331`) on the window thread; its `ponytail` is at `src/worktree.rs:329`.
- `src/app.rs:1603-1621` (`merge_tab`), `src/worktree.rs:315-345`.
- A merge runs hooks (`post-merge`, LFS) and, with large branches, it takes time. The `ponytail` at
  `src/worktree.rs:329` does not hold for this case: the orchestrator already sends `integrate` to a thread
  (`integrate_plan`, `src/app/orchestrate.rs:485`) precisely for this reason.
- Fix: same pattern as `integrate_plan`, with a `Receiver<String>` and the notice when it arrives.

#### H11. «Descartar rama» («Discard branch») runs `git worktree remove --force` on the window thread — medium
- **Still open**: `Orion::discard_tab` (`src/app.rs:1625-1651`) calls `discard_worktree` (`src/worktree.rs:547`, `ponytail` at `:545`) on the window thread and closes tabs through `remove_tab` (`src/app.rs:1493`, `ponytail` at `:1490`), which waits up to 1 s per shell. `close_tab` (`src/app.rs:1468`) was moved to a thread, but `discard_tab` does not use it.
- `src/app.rs:1625-1651` (`discard_tab`), `src/app.rs:1493-1496` (`remove_tab`), `src/worktree.rs:543-561` (`discard_worktree`).
- Deleting a worktree with `node_modules` or `target/` means thousands of files.
- Fix: kill the shells on the window thread and send `discard_worktree` to a thread.

#### H12. «Ver cambios» («View changes») builds the branch summary on the window thread — medium
- **Partially resolved**: `Review::load` (`src/app/review.rs:29-44`) now runs `agents::branch_summary` (`src/worktree.rs:298`) on a thread and the window shows «Cargando…» (`src/app/review.rs:100`). The summary still does not refresh by itself (`ponytail` at `src/app/review.rs:28`), although `merge_branch` (`src/worktree.rs:315`) re-checks dirty worktree and commits before merging.
- `src/app/review.rs:27-44`, `src/worktree.rs:296-311`.
- The doc of `branch_summary` says «Es lento con ramas grandes: el orquestador lo llama desde un hilo» («It is
  slow with large branches: the orchestrator calls it from a thread»). `git diff --stat` on a large branch does not take little time. In addition, the summary is not
  refreshed: if the agent commits while the window is open, what gets merged is different from what is shown.
- Fix: open the window with «Cargando…» («Loading…») and fill the summary from a thread; read it again when «Fusionar» is pressed.

#### H13. Other short git/IO calls on the window thread — low
- **Still open** (except `cleanup`): `Project::set_dir` (`src/app/project.rs:98-107`) runs `repo_root`, `current_branch` and `sibling_repos` on every folder picked or typed (`src/app/project.rs:567`).
- `src/app/sidebar.rs:1411`: `current_branch` on every frame while the menu is open (`ponytail` at `:1410`).
- `Orion::update_map` (`src/app.rs:1454`) → `project_map::update` reads the whole repo (`src/project_map.rs:83`, `ponytail` in force).
- `Orion::check_agent` (`src/app/orchestrate.rs:1651`) calls `has_commits` at `:1663` for each finishing agent, from `advance_one` (`:1460`).
- `src/app/orchestrate/view.rs:1400`: reads `.orion/instructions.md` on every frame (`ponytail` at `:1399`; it is small).
- **Resolved**: `src/app/orchestrate/cleanup.rs` moved shell killing and worktree/branch deletion to a thread (`cleanup.rs:3-10`); only `ask_clean_plan` still calculates on the window thread (`ponytail` at `cleanup.rs:8`).
- Fix: none urgent; if H10–H12 are moved to threads, `ask_clean_plan` should follow the same path.

### Swallowed or misreported errors

#### H14. Cancelling the planning on Windows leaves the CLI running — medium
- **Resolved**: `orchestrator::cancel` (`src/orchestrator.rs:208-213`) now calls `kill_tree` (`src/orchestrator/launch.rs:186-198`), which uses `taskkill /PID <pid> /T /F` on Windows and then `child.kill()`/`wait()`. The remaining race if cancel happens just before the process starts is recorded in the `ponytail` at `src/app/orchestrate.rs:1319`.
- `src/orchestrator.rs:204-213` (`cancel`), `src/orchestrator/launch.rs:184-198` (`kill_tree`).

#### H15. If writing the prompt to the planner fails, the process is left orphaned — low
- **Resolved**: on a `write_all` error `orchestrator::plan` (`src/orchestrator.rs:258-262`) now calls `kill_tree(&mut child)` before returning the error.
- `src/orchestrator.rs:258-264`.

#### H16. `.orion/.gitignore` may not be written and nobody finds out — low
- **Resolved**: `worktree::create_worktree` (`src/worktree.rs:44-55`) now returns the error if writing `.orion/.gitignore` fails, so the flow stops before creating the worktree.
- `src/worktree.rs:44-56`.

#### H17. When closing a worktree tab with the repo on a loose HEAD, the notice is false — low **(file in another task)**
- **Still open**: `drop_empty_worktree` (`src/app.rs:2671-2689`, called by `Orion::close_tab` at `src/app.rs:1481`) still maps `current_branch`/`branch_summary` errors into `_ => Some("El worktree tiene trabajo…")` at `src/app.rs:2685-2688`.
- `src/app.rs:2671-2689` (`drop_empty_worktree`).
- `branch_summary` calls `current_branch(repo)`, which fails with a loose HEAD (a rebase in progress, a checkout of a commit). The `match` falls into `_` and warns «El worktree tiene trabajo» («The worktree has work»), even if it is empty, and the worktree stays.
- Fix: distinguish the `Err` (show the real error) from the case with work.

#### H18. Launching several agents from «Nuevo proyecto» («New project»): a failure in the middle duplicates the ones that already started — medium
- **Still open**: `Orion::launch_project` (`src/app.rs:1328-1358`) still sets `project.open = false` on each success and `project.error` on failure, while `Orion::ui` loops over choices at `src/app.rs:3078-3081`; see also the comment in `src/app/project.rs:590-591`.
- `src/app.rs:3078-3081` and `src/app.rs:1328-1358` (`launch_project`).
- The loop continues after a failure. The first one that succeeds sets `project.open = false`, the one that fails sets `project.error` again, and the window is closed with an error that is not visible. If the first fails and the second succeeds, the window closes anyway. If it is reopened and «Abrir» is pressed again, the ones that already started are launched again.
- Fix: collect the results, close only if all of them succeeded, and on error say which ones failed and unmark the ones that already opened.

#### H19. With several agents you can turn off the worktree and they all end up in the same checkout — medium
- **Resolved**: `Project::project_blocker` (`src/app/project.rs:399-414`) blocks `picked.len() > 1 && !p.worktree` at `:405-406`, and the switch is disabled when several agents are picked (`switch_row` call at `src/app/project.rs:528`, `!several`).
- `src/app/project.rs:399-414` (`project_blocker`), `src/app/project.rs:516-530`.
- `refresh_worktree` turns it on with more than one agent, but the switch lets it be turned off and nothing blocks it: two agents edit the same folder and the same branch.
- Fix: in `project_blocker`, `picked.len() > 1 && !worktree` → «Con varios agentes, cada uno necesita su rama» («With several agents, each one needs its own branch»).

### Partial or missing features

#### H20. A saved project remembers only one agent — medium
- **Partially resolved**: `Saved::upsert` (`src/app/project.rs:28-33`) now compares directories with `crate::paths::key` (`:30-31`), so `C:\repo` and `c:\repo\` match. `Saved` still stores a single `agent: String` (`src/app/project.rs:22`), so reopening a multi-agent project only remembers the last one.
- `src/app/project.rs:17-33` (`Saved`, `Saved::upsert`).
- `retain(...)`: when opening a project with Claude + Codex, the saved entry keeps only the last one launched. Reopening it from the sidebar opens only that one.
- Fix: `agents: Vec<String>` in `Saved` (also reading the old `agent` field).

#### H21. On Linux there is no updater even though the release publishes Linux — medium
- **Partially resolved; new Linux bug visible**: `update.rs` now accepts Linux (`check` at `src/update.rs:73`), builds `orion-<v>-linux-x64.tar.gz` (`asset_name` `:113-121`, `EXT` `:124-128`), verifies with `sha256sum` (`:282-292`) and unpacks with `tar -xzf` (`:237-242`). But `copy` (`src/update.rs:351-358`) still calls `ditto` on every non-Windows platform (macOS-only) and `restart` (`src/update.rs:369-379`) runs `open -n` on every non-Windows platform, so on Linux `replace` fails at the copy step and a restart cannot launch the new binary.
- `src/update.rs:113-128` (`asset_name`, `EXT`), `src/update.rs:351-358` (`copy`), `src/update.rs:369-379` (`restart`).
- Fix: on Linux copy with `std::fs::copy` (as Windows does) and restart by spawning the binary directly (or `xdg-open`); the `replacing_keeps_the_old_version_aside` test is still skipped on Linux (`src/update.rs:466`).

#### H22. On Linux with bash or fish, Orion does not know when an agent finishes — medium
- **Partially resolved**: bash now has integration: `src/shell_integration.bash`, included at `src/pty.rs:41-43`, launched by `ShellKind::spawn` (`src/pty.rs:192-194`) through `spawn_bash` (`src/pty.rs:361-369`, `--rcfile`). Fish (and cmd/WSL) still have no integration, as the `ponytail` at `src/pty.rs:65-66` and `src/app/orchestrate.rs:1722` says.
- `src/pty.rs:41-43`, `src/pty.rs:192-194`, `src/pty.rs:361-369`; `src/app/orchestrate.rs:1722`.
- The integration (blocks, OSC 133) exists for PowerShell and zsh. On a distro without zsh, the first shell installed is bash: there are no blocks, `AgentWatch` never sees `Done`, and the orchestrator's subtasks do not move to review on their own; each one has to be «Marcada terminada» («Marked as finished») by hand.
- Fix: a `shell_integration.bash` (with `PROMPT_COMMAND` + `PS0`, or `bash-preexec`) loaded with `--rcfile`, like the ZDOTDIR for zsh. Meanwhile, say so in the UI when the shell has no integration.

#### H23. Backend error messages are not translated — medium
- **Resolved**: the cited messages now go through `t`/`tf`: `current_branch` (`src/worktree.rs:277-283`), `merge_branch`/`merge_commits` (`src/worktree.rs:315-345`), `integrate` (`src/worktree.rs:351-388`), `create_worktree`'s `.gitignore` error (`src/worktree.rs:44-56`), `config::parse_settings` (`src/config.rs:908-1003`), `orchestrator::plan` ("cancelado" at `src/orchestrator.rs:278`) and `run_check_for` (`src/orchestrator/launch.rs:129-134`, `:157-167`). The missing test was also added: `every_literal_key_has_a_translation` (`src/i18n.rs:232-254`).
- `src/worktree.rs:277-388`, `src/config.rs:908-1003`, `src/orchestrator.rs:277-285`, `src/orchestrator/launch.rs:129-167`, `src/i18n.rs:232-254`.
- They reach the UI inside a translated `tf`: in English you see «Not merged: el repo principal tiene cambios sin guardar: guárdalos antes de fusionar» («Not merged: the main repo has unsaved changes: save them before merging»). `update.rs` and `git_ops.rs` already use `t` for their errors; `agents.rs`, `config.rs` and `orchestrator.rs` do not.
- Fix: pass through `t`/`tf` the `Err`s that end up in the UI (in `src/i18n/agents.rs` and `settings.rs`), starting with `merge_branch`, `integrate`, `current_branch` and `parse_settings`.

The rest of i18n is fine: a script that compares each literal of `t(`/`tf(`/`tr(` with the tables in `src/i18n/` found the 889 keys translated (count at `6dec151`). The only UI text outside `t` is `ui.button("Hoy")` in `usage_panel.rs:752`, and it is inside a test. There are 75 keys in the tables that do not appear as a literal in the code (at `6dec151`); several are used through a constant (`t(FULL_VIEW)`, `t(provider.about)`), so they are not necessarily dead keys. The missing test now exists: `every_literal_key_has_a_translation` in `src/i18n.rs:232-254`.

#### H24. Tabs and splits are not remembered when reopening — low
- **Resolved**: `src/app/restore.rs` saves terminals in `session.json` (`Saver::new` `:110`, `session_snapshot` `:204`, `save_session` `:237`, `flush_session` `:257`) and restores them on startup (`restore_session` `:274`, `reopen` `:310`), wired from `Orion::new` (`src/app.rs:929`), `Orion::logic` (`:2763`) and `Orion::on_exit` (`:2712`). Restored agents are not relaunched; their tab shows the resume/fresh card (`restore_card` `src/app/restore.rs:371`, `apply_restore` `:399`). Splits and Graph/Map tabs are still not restored (`ponytail` `src/app/restore.rs:20-23`).
- `src/app/restore.rs:100-441`.
- A user who closes with 6 agent tabs in their worktrees comes back to a single terminal; the worktrees are left orphaned until «Limpiar worktrees».
- Fix: on exit, save `(cwd, repo, worktree, agent)` for each tab and offer «Reabrir las pestañas de la última vez» («Reopen the tabs from last time») on the home screen, without relaunching the agents on their own.

### Differences between systems

#### H25. `same_path_key` also lowercases on macOS and Linux — low
- **Still open in `app.rs`**: `same_path_key` (`src/app.rs:837-839`) still lowercases on every platform (11 uses in `app.rs`). The shared `paths::key` (`src/paths.rs:9-17`) handles Windows/macOS only, but `app.rs` has not switched to it (`ponytail` at `src/paths.rs:4-5`).
- `src/app.rs:837-839`.
- On Linux (and on case-sensitive APFS volumes) `~/Repo` and `~/repo` are different folders, and this function makes them equal: `close_tab` and `discard_tab` would think a worktree is shared, or would close tabs of another one.
- Fix: `to_lowercase` only with `cfg!(windows)` (on macOS by default it is also case-insensitive, so there it can stay as it is).

#### H26. `write_atomic` uses a temporary file with a fixed name — low
- **Resolved**: `config::write_atomic` (`src/config.rs:303-319`) now appends `.{pid}.tmp` (`:310-313`).
- `src/config.rs:310-318`.
- Two open Orion instances that save `projects.json` at the same time write the same `projects.json.tmp`; one can rename the other's temporary file while it is half written.
- Fix: add the pid to the temporary file name (`.{pid}.tmp`).

### Minor

- **H27. Assistant suggestion with a stale index after `cls`** — low. **Resolved**: `Session::update_assist` (`src/app/assist.rs:131-136`) resets `Assist::Failed(index)` to `Assist::Idle` when `index >= self.blocks.list.len()` after `cls` (`blocks.after_output`, `src/blocks.rs:340-349`).
- **H28. `integrate` leaves the main checkout on `feat/…` even if it fails halfway** — low. **Resolved**: `worktree::integrate` (`src/worktree.rs:351-390`) now appends «El repo quedó en {target}; para volver: git checkout {antes}» (`:379-385`) to the merge error.

## 3. The `ponytail:` notes that no longer hold

There are 78 in `src/` today (61 at `6dec151`). These were out of date or contradicted the code; the
status as of `7eeca96`:

| Where | What it says | What happens today |
|---|---|---|
| ~~`src/agents.rs:432`~~ | `create_worktree` «corre en el hilo de la ventana» («runs on the window thread») | **Resolved**: the note is gone; `create_worktree` (`src/worktree.rs:25`) now says it is called from a thread and the race is handled by the retry at `src/worktree.rs:75-80` (H6). |
| `src/pty.rs:65` (was `:61`) | «PowerShell, zsh y bash (fuera de Windows); cmd, WSL y fish andan como terminal normal, sin bloques» | Updated: PowerShell, zsh and bash now have integration (`src/shell_integration.bash`, `spawn_bash` at `src/pty.rs:361-369`). What is still missing is fish (and cmd/WSL by design), matching H22. |
| `src/app/graph.rs:172` | «solo `origin/` y `upstream/`; con otros nombres de remoto el chip sale como local» | Still present at `src/app/graph.rs:172-176`; `git_graph` already reads `refs/remotes` (`src/git_graph.rs:280-303`, `Refs::remote`), so the chip could use that data. |
| `src/usage.rs:13` | «en Codex, cada refresco vuelve a leer enteros los archivos tocados…» | Updated: the note now applies only to Codex; Claude Code uses `ClaudeCache` (`src/usage.rs:587`). Codex reading is in `scan`/`codex` (`src/usage.rs:496`, `:705`). |
| `src/app/review.rs:28` (was `:24`) | «en un hilo. ponytail: no se refresca solo; «Fusionar» igual mira los cambios sin commitear» | Updated: the summary now runs in a thread (H12 fixed for threading); the remaining limit is that it does not auto-refresh. |
| `src/worktree.rs:329` (was `agents.rs:687`) | `merge_commits` «desde «Fusionar» corre en el hilo de la ventana; con hooks o LFS puede tardar…» | Still true from `merge_tab` on the window (H10); from `integrate` it runs on a thread. |
| `src/worktree.rs:545` (was `agents.rs:848`) | `discard_worktree` «corre en el hilo de la ventana; con un `node_modules` o un `target/` tarda segundos…» | Still true (H11). |
| `src/app/orchestrate.rs:483` (was `:370`) | «el plan no guarda un nombre; se usa el título de su primera subtarea» | Still true: in memory there is `o.task`; what is not persisted is that in `Stored`. It could be used for the name of `feat/…` and stored. |

The others hold. Some to review soon because the limit already shows: `src/config.rs:45` (lost comments,
H9), `src/worktree.rs:329` and `:545` (H10/H11), and `src/app/orchestrate.rs:1319` (H14's remaining race).

## 4. Prioritized list of improvements and gaps

Status as of `7eeca96` is in section 2; this list keeps the order from `6dec151`.

1. **H1 + H3**: the Graph should not delete worktrees with an open tab or branches of a plan in progress.
   It is the only way to lose work with two clicks.
2. **H8**: ask for confirmation before closing Orion or a tab with an agent running.
3. **H2**: «Limpiar worktrees» must not run while a worktree is being created.
4. **H4**: do not say «fusionada» (merged) if uncommitted changes were left or there were no commits.
5. **H14**: cancel the planning with `kill_tree` (on Windows today it stops nothing).
6. **H5** (other task): the orchestrator's «Descartar» with `discard_worktree`.
7. **H7**: `stash_check` also on the Pop button.
8. **H10–H12**: merge, discard and «Ver cambios» on a thread, as `integrate` and the Graph tab already do.
9. **H18 + H19**: launching several agents from «Nuevo proyecto» (partial failures, mandatory worktree).
10. **H23**: translate the errors of `agents.rs`, `config.rs` and `orchestrator.rs`, and add a test that fails if a `t` key is not in any table.
11. **H22**: bash integration (Linux) so the orchestrator works without «Marcar terminada».
12. **H21**: updater on Linux.
13. **H20**: saved projects with several agents.
14. **H9**: do not rewrite `config.toml` because of a Ctrl+=.
15. **H24**: reopen the tabs from last time.
16. Update the `ponytail` notes in section 3.
17. The low-severity items: H6, H13, H15, H16, H17, H25–H28.
