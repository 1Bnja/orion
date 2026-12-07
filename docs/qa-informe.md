# QA report: bugs, gaps and improvements

Review of the code at `6dec151` (branch `orion/qa-y-gaps-funcionales-1`). It is a read-through of the
main flows from start to finish, not a refactor: no source code was touched. The line numbers are the
ones from that commit.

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
- **Fixed in v1.0.0**: `app` passes the Graph the worktree paths in use (`GraphTab::set_in_use`), and `deletable` in `graph_actions.rs` removes those and the plan's branches.
- `src/agents.rs:768` (`merged_branches`), `src/app/graph_actions.rs:495` (`ask_delete_merged`).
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
- **Fixed in v1.0.0**: `clean_worktrees` does not run while there are `worktree_jobs` or an orchestrator `starting` (`creating_worktrees`); it warns you to wait.
- `src/app.rs:1196-1244` (`clean_worktrees`), `src/app.rs:961-967` and `src/app.rs:1004`.
- `in_use` comes only from `tab.worktree`. While the `create_worktree` thread works, the tab does not yet
  have a `worktree`: it is only set in `finish_worktrees` (`app.rs:1064`). If «Limpiar worktrees» runs at
  that moment, the new worktree (clean and with the branch at `HEAD`, that is, «integrated») is deleted
  along with its branch; then `finish_worktrees` writes `cd` to a folder that no longer exists. The same
  happens with the worktrees the orchestrator prepares (`orchestrate.rs:1240`).
- Fix: make `clean_worktrees` not run while there are `worktree_jobs` or an orchestrator `starting`, or add
  the expected paths (`worktree_path(repo, rama)`) to `in_use`.

#### H3. «Borrar…» («Delete…») a branch from the Graph removes the worktree even if a tab uses it, and does not restore it if it fails — medium
- **Fixed in v1.0.0**: `free_branch` (`worktree.rs`) checks that `branch -d` is going to pass before removing the worktree, and refuses if a tab has it open.
- `src/app/graph_actions.rs:1428` (the `ponytail` admits it only partly).
- `free_branch` removes Orion's worktree before `branch -d`. If the branch is not merged, `-d` fails and the
  worktree is already gone. And it does not check whether there is a tab inside: on macOS/Linux the folder
  disappears with the agent still running.
- Fix: check beforehand whether `-d` is going to pass (`integrated`, or `git branch --merged`) and, if not,
  do not touch the worktree; exclude worktrees with an open tab (as in H1).

#### H4. «Fusionar en …» («Merge into …») does not warn that uncommitted changes in the worktree are left out — medium
- **Already fixed**: `merge_branch` (`worktree.rs`) refuses with uncommitted changes or with no commits of its own, and `merge_tab` shows that in the notice.
- `src/app.rs:1380-1398` (`merge_tab`), `src/agents.rs:688` (`merge_branch`).
- `merge_branch` only requires the main checkout to be clean. If the agent left uncommitted changes, only
  the commits are merged, and the notice says «orion/x-1 fusionada en main» («orion/x-1 merged into main»).
  With zero commits, the merge is a no-op («Already up to date») and the notice still says «fusionada».
  The «Ver cambios» («View changes») window shows the yellow notice (`review.rs:104`), but the sidebar menu
  (`sidebar.rs:649`) merges without opening it.
- Fix: in `merge_tab`, if `is_dirty(worktree)` or `branch_summary.commits` is empty, do not merge and say
  so («el agente tiene cambios sin commitear» — "the agent has uncommitted changes" / «no hay commits que
  fusionar» — "there are no commits to merge").

#### H5. The orchestrator's «Descartar» («Discard») fails if the worktree has changes, and can report an error after having deleted — medium **(file in another task)**
- **Fixed in v1.0.0**: «Descartar» uses `agents::discard_worktree`, which now treats a folder or branch that is already gone as discarded.
- `src/app/orchestrate.rs:1428-1462`.
- It uses `remove_worktree` (without `--force`): with uncommitted changes it fails, even though the button
  says «Descartar» and the tab's button (`discard_tab` → `discard_worktree`, `agents.rs:849`) does force it.
  In addition, `remove_worktree` already deletes the branch if it is integrated; the `branch -D` that follows
  fails («branch not found»), the `match` falls into `Err`, it warns «No pude descartar» («I couldn't discard»)
  and the subtask does not move to `Blocked`, even though the worktree and the branch are already gone.
- Fix: use `agents::discard_worktree` (the same one the tab uses) and treat «the branch no longer exists» as
  success.

#### H6. Two `git worktree add` at the same time can pick the same name — low
- `src/agents.rs:451-470` (`create_worktree`), called from threads in `app.rs:964` and `orchestrator.rs:988`.
- It looks for the first free `slug-N` and then creates it: there is no lock between the two steps. The
  orchestrator serializes its own per project (`orchestrate.rs:1226`), but `launch_agent` does not. Opening
  a profile with `worktree = true` twice in a row, or a `[[agent]]` profile with the same name as a provider
  (`project.rs:581` launches both), makes the second one fail with «already exists».
- Fix: if `git worktree add` fails because the branch or the folder already exists, continue with the next `n`
  instead of returning the error.

#### H7. The Graph bar's `Pop` always takes `stash@{0}`, without checking which one it is — medium
- `src/app/graph_actions.rs:771`.
- The stash stack is a single one shared by all worktrees (`git_ops.rs:444` says so), and the stash context
  menu already uses `stash_check` (`graph_actions.rs:1477`). The bar's button does not: if an agent ran
  `stash push` in its worktree between the moment the bar was painted and the click, its stash is applied
  and deleted in the main repo.
- Fix: store the hash of `stash@{0}` that the bar was painted with and go through `stash_check(repo, 0, &hash)`
  before the pop, as the menu does.

#### H8. Closing Orion (or a tab) with agents working does not ask for confirmation — medium
- **Fixed in v1.0.0**: with an agent in `Starting`/`Running`, closing Orion (`CancelClose`) or the tab opens «Hay agentes trabajando» («There are agents working») with «Cerrar igual» («Close anyway»).
- There is no handling of `close_requested` in `src/app.rs` (only `settings.rs:288` looks at it, for the settings window); `on_exit` (`app.rs:2365`) only saves the size.
- Cmd/Ctrl+Q or the window's X kills all the shells: the agents are cut off in the middle of a change, without a commit. In the orchestrator, their subtasks are left `Closed` when reopening. The same happens with `CloseTab` on a tab with `AgentStatus::Running`.
- Fix: if any tab has `agent_status() == Some(Running)`, cancel the close (`ViewportCommand::CancelClose`) and show a warning with «Cerrar igual».

#### H9. Saving from the UI erases the comments in `config.toml` — medium
- `src/config.rs:44` (the `ponytail` in force), triggered by `Action::FontSize` (`app.rs:1723`), `Action::Theme`, `Action::Backdrop` and any change in Settings.
- The `ponytail` assumes it, but the trigger is too easy: Ctrl+= rewrites the whole file and deletes the comments the user left in their `[[agent]]`/`[[executor]]` sections.
- Fix: `toml_edit` (the `ponytail` already suggests it; it is a new dependency, so ask first) or, without a dependency, do not save the font size from Ctrl+=/− in `config.toml` and leave it in `window.json`.

### Heavy work on the window thread

The `ponytail` comments say «git tarda poco» («git is quick»), but these cases run processes that can take
seconds and freeze the window:

#### H10. «Fusionar» («Merge») runs `git merge` on the window thread — medium
- `src/app.rs:1380` (`merge_tab`), `src/agents.rs:688`.
- A merge runs hooks (`post-merge`, LFS) and, with large branches, it takes time. The `ponytail` at
  `agents.rs:687` does not hold for this case: the orchestrator already sends `integrate` to a thread
  (`orchestrate.rs:386`) precisely for this reason.
- Fix: same pattern as `integrate_plan`, with a `Receiver<String>` and the notice when it arrives.

#### H11. «Descartar rama» («Discard branch») runs `git worktree remove --force` on the window thread — medium
- `src/app.rs:1402-1429` (`discard_tab`), `src/agents.rs:849`.
- Deleting a worktree with `node_modules` or `target/` means thousands of files. In addition, it first calls
  `close_tab`/`remove_tab`, which wait up to 1 s per pane (the other task fixes that).
- Fix: kill the shells on the window thread and send `discard_worktree` to a thread.

#### H12. «Ver cambios» («View changes») builds the branch summary on the window thread — medium
- `src/app/review.rs:24` (`ponytail`), `src/agents.rs:670`.
- The doc of `branch_summary` says «Es lento con ramas grandes: el orquestador lo llama desde un hilo» («It is
  slow with large branches: the orchestrator calls it from a thread»), and the `ponytail` in `review.rs` says the
  opposite. `git diff --stat` on a large branch does not take little time. In addition, the summary is not
  refreshed: if the agent commits while the window is open, what gets merged is different from what is shown.
- Fix: open the window with «Cargando…» («Loading…») and fill the summary from a thread; read it again when «Fusionar» is pressed.

#### H13. Other short git/IO calls on the window thread — low
- `src/app/project.rs:96` (`set_dir`): `rev-parse` + `branch --show-current` + `read_dir` of the parent folder, on every folder picked or typed (`project.rs:326`).
- `src/app/sidebar.rs:647`: `current_branch` on every frame while the menu is open (the `ponytail` says so, and it holds).
- `src/app.rs:1247` → `project_map::update` reads the whole repo (`project_map.rs:81`, `ponytail` in force).
- `src/app/orchestrate.rs:1389` (`check_agent`): a `has_commits` for each agent that finishes.
- `src/app/orchestrate/view.rs:1292`: reads `.orion/instructions.md` on every frame (`ponytail` in force; it is small).
- `src/app/orchestrate/cleanup.rs:3` **(file in another task)**: git and folder deletion on the window thread.
- Fix: none urgent; if H10–H12 are moved to threads, `cleanup` should follow the same path.

### Swallowed or misreported errors

#### H14. Cancelling the planning on Windows leaves the CLI running — medium
- `src/orchestrator.rs:457-462` (`cancel`).
- `claude`/`gemini`/`codex` are `.cmd` shims on Windows: `child.kill()` kills `cmd.exe`, and the `node` it launched stays alive, using up usage. In addition, the `plan` thread stays blocked in `out.read_to_string` (line 517) until that `node` finishes, because it keeps the pipe open. `kill_tree` already exists (line 1114) with `taskkill /T`, and the project check uses it.
- Fix: `cancel` with `kill_tree`. It adds to the `ponytail` at `orchestrate.rs:1084` (cancelling right before it starts leaves the process running).

#### H15. If writing the prompt to the planner fails, the process is left orphaned — low
- `src/orchestrator.rs:501-505`.
- The `?` on `write_all` exits before `child` is saved in `planner`: nobody kills or waits for it.
- Fix: save `child` in `planner` before writing, or `kill`+`wait` on that error.

#### H16. `.orion/.gitignore` may not be written and nobody finds out — low
- `src/agents.rs:446`.
- If it fails (permissions, disk), the worktrees appear as untracked files in the main repo's `git status`, and `merge_branch` (`agents.rs:689`) refuses to merge because the checkout «tiene cambios sin guardar» («has unsaved changes»).
- Fix: return the error from `create_worktree` (without that file, the rest of the flow breaks).

#### H17. When closing a worktree tab with the repo on a loose HEAD, the notice is false — low **(file in another task)**
- `src/app.rs:1274-1286` (`close_tab`).
- `branch_summary` calls `current_branch(repo)`, which fails with a loose HEAD (a rebase in progress, a checkout of a commit). The `match` falls into `_` and warns «El worktree tiene trabajo» («The worktree has work»), even if it is empty, and the worktree stays.
- Fix: distinguish the `Err` (show the real error) from the case with work.

#### H18. Launching several agents from «Nuevo proyecto» («New project»): a failure in the middle duplicates the ones that already started — medium
- `src/app.rs:2723-2726` and `src/app.rs:1143-1173` (`launch_project`).
- The loop continues after a failure. The first one that succeeds sets `project.open = false`, the one that fails sets `project.error` again, and the window is closed with an error that is not visible. If the first fails and the second succeeds, the window closes anyway. If it is reopened and «Abrir» is pressed again, the ones that already started are launched again.
- Fix: collect the results, close only if all of them succeeded, and on error say which ones failed and unmark the ones that already opened.

#### H19. With several agents you can turn off the worktree and they all end up in the same checkout — medium
- `src/app/project.rs:575-577` and `project_blocker` (`project.rs:397`).
- `refresh_worktree` turns it on with more than one agent, but the switch lets it be turned off and nothing blocks it: two agents edit the same folder and the same branch.
- Fix: in `project_blocker`, `picked.len() > 1 && !worktree` → «Con varios agentes, cada uno necesita su rama» («With several agents, each one needs its own branch»).

### Partial or missing features

#### H20. A saved project remembers only one agent — medium
- `src/app/project.rs:28` (`Saved::upsert`).
- `retain(|s| s.dir != saved.dir)`: when opening a project with Claude + Codex, the saved entry keeps only the last one launched. Reopening it from the sidebar opens only that one. It also compares the raw `PathBuf`: `C:\repo` and `c:\repo\` count as two projects on Windows.
- Fix: `agents: Vec<String>` in `Saved` (also reading the old `agent` field) and compare with `same_path_key`.

#### H21. On Linux there is no updater even though the release publishes Linux — medium
- `src/update.rs:71-75` and `asset_name` (`update.rs:115`); `.github/workflows/release.yml:76` builds `orion-<v>-linux-x64.tar.gz` (`scripts/package-linux.sh`).
- «Buscar actualizaciones» («Check for updates») on Linux answers «en este sistema no se actualiza solo» («on this system it does not update itself»). The header of `update.rs` only talks about Windows and macOS.
- Fix: the `linux-x64.tar.gz` asset, `sha256sum` and `tar -xzf`, and replace the binary the same way as on Windows (on Linux a running executable can be renamed).

#### H22. On Linux with bash or fish, Orion does not know when an agent finishes — medium
- `src/pty.rs:61-64` and `SHELLS` (`pty.rs:71-100`); `src/app/orchestrate.rs:1470`.
- The integration (blocks, OSC 133) exists for PowerShell and zsh. On a distro without zsh, the first shell installed is bash: there are no blocks, `AgentWatch` never sees `Done`, and the orchestrator's subtasks do not move to review on their own; each one has to be «Marcada terminada» («Marked as finished») by hand.
- Fix: a `shell_integration.bash` (with `PROMPT_COMMAND` + `PS0`, or `bash-preexec`) loaded with `--rcfile`, like the ZDOTDIR for zsh. Meanwhile, say so in the UI when the shell has no integration.

#### H23. Backend error messages are not translated — medium
- `src/agents.rs:652` («el repo no está en ninguna rama (HEAD suelto)» — "the repo is not on any branch (loose HEAD)"), `agents.rs:691`, `agents.rs:708`, `agents.rs:443`; `src/config.rs:884-913` (all the errors of `parse_settings`); `src/orchestrator.rs:530` («cancelado» — "cancelled") and those of `run_check_for` (`orchestrator.rs:1092`).
- They reach the UI inside a translated `tf`: in English you see «Not merged: el repo principal tiene cambios sin guardar: guárdalos antes de fusionar» («Not merged: the main repo has unsaved changes: save them before merging»). `update.rs` and `git_ops.rs` already use `t` for their errors; `agents.rs`, `config.rs` and `orchestrator.rs` do not.
- Fix: pass through `t`/`tf` the `Err`s that end up in the UI (in `src/i18n/agents.rs` and `settings.rs`), starting with `merge_branch`, `integrate`, `current_branch` and `parse_settings`.

The rest of i18n is fine: a script that compares each literal of `t(`/`tf(`/`tr(` with the tables in `src/i18n/` found the 889 keys translated. The only UI text outside `t` is `ui.button("Hoy")` in `usage_panel.rs:752`, and it is inside a test. There are 75 keys in the tables that do not appear as a literal in the code; several are used through a constant (`t(FULL_VIEW)`, `t(provider.about)`), so they are not necessarily dead keys. A test that fails when a new key has no translation is missing: today it silently falls back to Spanish.

#### H24. Tabs and splits are not remembered when reopening — low
- `src/app.rs:741` (`Orion::new`) always starts with one tab; only projects (`projects.json`), plans (`orchestrate.json`) and the size (`window.json`) are saved.
- A user who closes with 6 agent tabs in their worktrees comes back to a single terminal; the worktrees are left orphaned until «Limpiar worktrees».
- Fix: on exit, save `(cwd, repo, worktree, agent)` for each tab and offer «Reabrir las pestañas de la última vez» («Reopen the tabs from last time») on the home screen, without relaunching the agents on their own.

### Differences between systems

#### H25. `same_path_key` also lowercases on macOS and Linux — low
- `src/app.rs:727`.
- On Linux (and on case-sensitive APFS volumes) `~/Repo` and `~/repo` are different folders, and this function makes them equal: `close_tab` and `discard_tab` would think a worktree is shared, or would close tabs of another one.
- Fix: `to_lowercase` only with `cfg!(windows)` (on macOS by default it is also case-insensitive, so there it can stay as it is).

#### H26. `write_atomic` uses a temporary file with a fixed name — low
- `src/config.rs:289-291`.
- Two open Orion instances that save `projects.json` at the same time write the same `projects.json.tmp`; one can rename the other's temporary file while it is half written.
- Fix: add the pid to the temporary file name (`.{pid}.tmp`).

### Minor

- **H27. Assistant suggestion with a stale index after `cls`** — low. `src/app/assist.rs:105` stores `Assist::Failed(index)`; `blocks.rs:347` empties the list with `cls` without resetting `assist`. With new commands, `get(index)` (`assist.rs:138`) points to another block and asks about the wrong command. Fix: set `assist = Idle` when `after_output` empties the list.
- **H28. `integrate` leaves the main checkout on `feat/…` even if it fails halfway** — low. `src/agents.rs:719`. It is the documented behavior, but the repo's terminal changes branch without warning while the user is working there. Fix: on error, say which branch it was left on and how to go back (`git checkout <la de antes>` — "the previous one").

## 3. The `ponytail:` notes that no longer hold

There are 61 in `src/`. These are out of date or contradict the code:

| Where | What it says | What happens today |
|---|---|---|
| `src/agents.rs:432` | `create_worktree` «corre en el hilo de la ventana» («runs on the window thread») | No longer: it is only called from threads (`app.rs:964`, `orchestrate.rs:1245`). It should be deleted and the race of H6 noted in its place. |
| `src/pty.rs:61` | «solo PowerShell; cmd y WSL andan … sin bloques» («only PowerShell; cmd and WSL work … without blocks») | zsh also has integration (`zsh: bool`, `shell_integration.zsh`). What is missing is bash and fish (H22). |
| `src/app/graph.rs:172` | «el contrato solo trae el nombre», so `is_remote` looks at `origin/`/`upstream/` («the contract only carries the name») | `git_graph` already reads `refs/remotes` (`git_graph.rs:280-303`, `Refs::remote`). With another remote name (`fork/`, `gitlab/`) the chips show up as local branches, and that can be fixed with data that is already loaded. |
| `src/usage.rs:13` | «cada refresco vuelve a leer enteros los archivos» («each refresh reads the files in full again») | For Claude Code it no longer does: `ClaudeCache` (`usage.rs:587`) reads only what is new. It is still true for Codex (`usage.rs:714-717`). |
| `src/app/review.rs:24` | «en el hilo de la ventana (git tarda poco)» («on the window thread (git is quick)») | Contradicted by the doc of `branch_summary` (`agents.rs:669`: «Es lento con ramas grandes» — "It is slow with large branches"). See H12. |
| `src/agents.rs:687` | `merge_branch` «corre en el hilo de la ventana (git tarda poco)» | From `integrate` it runs on a thread; from `merge_tab`, on the window, and it does not always take little time (H10). |
| `src/agents.rs:848` | `discard_worktree` «git tarda poco» («git is quick») | `worktree remove --force` on a `node_modules` takes seconds (H11). |
| `src/app/orchestrate.rs:370` **(file in another task)** | «el plan no guarda un nombre» («the plan does not store a name») | In memory there is `o.task` (the task that was written); what is not persisted is that in `Stored`. It could be used for the name of `feat/…` and stored. |

The others hold. Some to review soon because the limit already shows: `config.rs:44` (lost comments, H9),
`app/graph_actions.rs:1428` (H3) and `orchestrate.rs:1084` (H14).

## 4. Prioritized list of improvements and gaps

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
