# Report: Ctrl+C closing Orion, and restoring tabs after a crash

Research only: no application code was changed. File and function names refer to the tree at
`3e165c0` (Release 1.2.0).

**Review note (2026-12-15, at `7eeca96`)**: the findings and line numbers below are kept as written
for `3e165c0`. References were checked against the current tree; the only identifier that no longer
matches is `Orchestrator::persist`, corrected to `Orchestrators::persist` (`src/app/orchestrate.rs:755`).
Part 2's recommendation was later implemented in `src/app/restore.rs` (with `session.json`, the
crash-loop guard and a resume/fresh card for agents); the research conclusions are unchanged.

## Part 1: Ctrl+C sometimes closes Orion

### Update: the cause in the release build is a panic in `links.rs`

The everyday (release) Orion left this in `crash.log`:

```
panicked at src\links.rs:100:29:
end byte index 18446744073709551615 is out of bounds for string of length 3
```

`split_location` (`src/links.rs:85`) splits a word such as `a.rs:42:5` with `rsplitn(3, ':')`.
The pattern meant for "file:line" is `[.., line]`, which **also matches a single part**. For a word
made only of digits (`200`, `100`, a PID, a counter), `parts == ["200"]`. `line` is the whole word,
so `word.len() - line.len() - 1` = `3 - 3 - 1` underflows to `usize::MAX`
(18446744073709551615) and `&word[..usize::MAX]` panics. The numbers in the log match exactly.

`link_at` runs on every frame while **Ctrl is held** with the mouse over the terminal
(`src/app/render.rs:821-829`, the Ctrl+click on links). Pressing Ctrl+C with the pointer resting on a
number therefore panics on the window thread, and Orion closes. That is why it happens "sometimes":
it depends on what the mouse is over. Ctrl+V, Ctrl+Shift+C or any other Ctrl combination trigger it
too. Confidence: **certain**.

**Fix** (one line, in `split_location`): require at least two parts in that pattern,
`[_, .., line] if num(line).is_some()`, so a bare number goes to the last arm
(`(word, None, None)`, then `is_file()` decides). Add a test for `split_location("200")` and
`link_at` over a numeric word. The console-event mechanism below stays true for debug builds
started inside a tab, but it was not what closed the everyday Orion.

### Short answer (console events, debug builds only)

It is **not** Rust behaviour. Rust installs no Ctrl+C handler and does not turn Ctrl+C into a panic.
Orion closes when **Windows sends it a `CTRL_C_EVENT` through a console it is attached to**. With no
handler of its own registered, the default handler calls `ExitProcess(STATUS_CONTROL_C_EXIT)`. A
process can only be attached to a console in one case: **a debug build (`cargo run`)**. The release
`.exe` has no console, so this cannot happen to it.

The common case: the Orion being tested was started with `cargo run` **inside an Orion tab** (for
example the "Test" terminal, which types the command from `.orion/run`). Pressing Ctrl+C in that tab
with nothing selected sends byte `0x03` to that tab's ConPTY. ConPTY turns it into a `CTRL_C_EVENT`
for **every process attached to that pseudoconsole**: the shell, `cargo` and the debug `orion.exe`.
The debug Orion dies on the spot.

Confidence: **high** for the debug build launched from a terminal (the mechanism is certain and
matches "only sometimes": only when Ctrl+C lands in that tab with no selection). If it ever happens
with the **release** build, it is not a console event. It would be a panic or another way of
closing, and `crash.log` would show it (see "How to tell the causes apart").

### The evidence, step by step

1. **Console or no console**: `src/main.rs:11`
   ```rust
   #![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
   ```
   - Release: GUI subsystem. The process is never attached to a console, even when launched from
     one (the shell does not wait for it and does not share its console). A `CTRL_C_EVENT` cannot
     reach it.
   - Debug: console subsystem. Orion **inherits the console of whoever started it**. If that was a
     PowerShell inside an Orion tab, Orion is attached to that tab's pseudoconsole.

2. **How the Ctrl+C reaches the pseudoconsole**: `src/app/session.rs:584-589`. egui turns
   Ctrl+C into `Event::Copy`. If there is a selection (or a marked block), Orion copies it. If not,
   on Windows it writes `0x03`:
   ```rust
   egui::Event::Copy => {
       if self.copy(ui.ctx()) || MAC { continue; }
       vec![0x03]
   }
   ```
   And `copy_selection` (`session.rs:423`) **clears the selection after copying**. Pressing Ctrl+C
   twice, a common habit when you are not sure it copied, therefore means *copy* and then
   *interrupt*. Windows Terminal behaves the same way, but there the second Ctrl+C only stops the
   command. Here it also stops the Orion under test.

3. **ConPTY delivers to everything on the console**: `portable-pty-0.9.0/src/win/psuedocon.rs`
   creates the shell with `CreateProcessW(..., EXTENDED_STARTUPINFO_PRESENT |
   CREATE_UNICODE_ENVIRONMENT, ...)` and `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`. It does not use
   `CREATE_NEW_PROCESS_GROUP` and nothing ignores Ctrl+C. Everything started from that shell (cargo,
   then `target\debug\orion.exe`) inherits that pseudoconsole. When conhost reads `0x03` in processed
   input mode, it raises `CTRL_C_EVENT` to all of them.

4. **The parent Orion is not affected**, and neither is the release build. Each tab has its own
   pseudoconsole, separate from Orion's (and the release Orion has none). Ctrl+C in a tab never
   reaches the Orion that draws the tab.

### Paths ruled out

- **`kill_tree`** (`src/orchestrator/launch.rs:185`): uses `taskkill /PID <pid> /T /F` (through
  `process::quiet`, with `CREATE_NO_WINDOW`) plus `Child::kill`. It only targets the PID of the
  check command and its descendants. Orion is its parent, not its descendant, so it is never
  included. It sends no console event.
- **Nobody calls `GenerateConsoleCtrlEvent` or `SetConsoleCtrlHandler`** (searched across `src/`).
  `portable-pty` kills with `TerminateProcess` (`win/mod.rs`), which only affects that child.
- **`process::quiet`** (`src/process.rs`): `CREATE_NO_WINDOW` gives each child its own hidden
  console. git, curl and the CLIs never share Orion's console. The few plain `Command::new` calls
  (`links.rs`'s `explorer.exe`, `update::restart`, `palette.rs`) start GUI programs or the new
  version. None of them sends events back.
- **A panic in the copy path**: `copy` → `copy_selection` / `apply_block_action(CopyOutput)`
  (`src/app/render.rs:505`) uses `.get(i)` and `Option` all the way to
  `Block::output_text` (`src/blocks.rs:215`), whose line arithmetic is on `Line(i32)`. There are no
  `unwrap`/`expect` outside tests in `session.rs` or `input.rs`. `Cargo.toml` does not set
  `panic = "abort"`.
- **The tab closing on its own**: if the shell exits, `logic` closes the tab
  (`src/app.rs:2657-2666`). With no tabs left, Orion shows Home; the window stays open. Ctrl+C in an
  agent (two Ctrl+C quit Claude Code) brings back the prompt but does not close the shell.

### macOS and Linux

- Every PTY child is started with `setsid()` + `TIOCSCTTY` (`portable-pty/src/unix.rs:257-271`).
  Ctrl+C typed into an Orion tab sends SIGINT only to that tab's foreground process group, never to
  Orion.
- The same "Test" case exists: a debug Orion started with `cargo run` from an Orion tab (or from
  Terminal.app) sits in that terminal's foreground group. Ctrl+C there sends it SIGINT. Rust leaves
  SIGINT at its default action (terminate). On a Mac this is the expected behaviour: Ctrl+C is always
  interrupt and copying is Cmd+C, so it cannot be hit by mistake.

### How to tell the causes apart

| | Console event (Ctrl+C) | Panic |
|---|---|---|
| Exit code | `0xC000013A` (`STATUS_CONTROL_C_EXIT`, -1073741510). `cargo run` prints `process didn't exit successfully ... (exit code: 0xc000013a, STATUS_CONTROL_C_EXIT)` | `101`. Panics inside a window callback may abort: `0xC0000409` |
| `%APPDATA%\orion\crash.log` | Not written (the panic hook does not run) | Written by the hook in `main.rs:48` with the message and location (it overwrites the previous one; check its date) |
| Event Viewer → Windows Logs → Application | No entry | An abort leaves "Application Error" (event 1000) for `orion.exe` |
| `cargo run` console | Ends silently or with the line above | `thread 'main' panicked at ...` |
| macOS/Linux | Exit by signal: `$?` = 130 (SIGINT) | `$?` = 101 and the panic message |

`echo $LASTEXITCODE` in the PowerShell that ran `cargo run` is enough to tell them apart.

### Can it be fixed? Yes, three ways

1. **Recommended: register a console handler that swallows Ctrl+C, in debug and on Windows only.**
   `SetConsoleCtrlHandler(Some(handler), TRUE)`, where `handler` returns `TRUE` for `CTRL_C_EVENT`
   (0) and `CTRL_BREAK_EVENT` (1) and `FALSE` for the rest. Closing the console (2) and logoff or
   shutdown (5, 6) keep working. **No dependency is needed**: a manual `unsafe extern "system"`
   declaration with `#[link(name = "kernel32")]`, like the ones already in `src/backdrop.rs:49` and
   `:241`.
   - Where: `src/main.rs`, at the start of `main()`, under
     `#[cfg(all(windows, debug_assertions))]` (a small `ignore_console_ctrl_c()` function in the same
     file). In release it would be a no-op (no console), so the `cfg` only saves code.
   - Use a **handler function, not `SetConsoleCtrlHandler(NULL, TRUE)`**. The `NULL` form sets
     "ignore Ctrl+C" as a process attribute that **child processes inherit**. Shells started from
     Orion could then stop responding to Ctrl+C. A handler routine is not inherited.
   - Effect: Ctrl+C in the "Test" tab stops `cargo` (and the shell gets its prompt back) but the
     debug Orion survives. You close it with its window. Trade-off: if the goal really was to stop
     it, it is now done from the window, or by closing the tab.
   - The `ctrlc` crate would do the same in one line, but it is a new dependency (needs asking) and
     adds nothing here.
2. **Copy UX (optional, complements 1)**: do not clear the selection in `copy_selection`
   (`src/app/session.rs:423`), so a second Ctrl+C copies again instead of interrupting. The
   selection would then disappear only on click, typing or new output. This changes a behaviour
   people know from Windows Terminal, so it is a product decision. It protects the agents too (it
   avoids a stray `^C` to Claude Code).
3. **Ruled out**: `FreeConsole()` at startup in debug (you lose the `eprintln!` output, which is
   why the console is kept in debug), and patching `portable-pty` to add `CREATE_NEW_PROCESS_GROUP`.
   It would not help: the event goes to everything attached to the console, whatever its group, and
   a new group disables Ctrl+C in the shell itself.

## Part 2: Restore tabs after an unexpected close

### What is saved today

| File | What | When |
|---|---|---|
| `config.toml` | Settings | When you change them (`config::save_settings`) |
| `window.json` | Size and maximized (not position) | Debounced in `logic` (`WINDOW_SAVE_DELAY`) and in `on_exit` (`src/app.rs:2538`) |
| `projects.json` | Saved projects (repo, agent, worktree yes/no) | On create or forget (`app/project.rs::save_saved`) |
| `orchestrate.json` | Each project's plan and preferences | On change (`Orchestrators::persist`, `app/orchestrate.rs:755`) |
| `graph.json` | Graph preferences | On change |

**Tabs are not saved anywhere.** The comments in the `Tab` struct (`src/app.rs:125-129`) say
so: `custom_title` "lasts as long as the tab (not saved to disk)", and `color` "is not saved
either". `on_exit` only flushes `window.json`. In-memory state lives in `Orion::tabs: Vec<Tab>`
(each one holds a `Content::Terminal(Split<Session>)` with one leaf, or `Graph` or `FileGraph`) and
in `Orion::view: Option<Split<u64>>`. The real splits are a tree of **tab ids** (`app/panes.rs`).

Every write already goes through `config::write_atomic` (temp file with the pid plus `rename`),
which is safe against a crash in the middle of a write.

### Options

| Option | Survives a crash | Cost | Verdict |
|---|---|---|---|
| A. Save only in `on_exit` | **No** (a panic, `0xC000013A` or a kill never reach `on_exit`) | None | Does not meet the goal |
| B. Save every N seconds | Loses up to N s | Serializes and writes even when nothing changed (wasted disk writes, wakes the app) | Works, but wasteful |
| C. **Dirty flag + debounced write on a separate thread** | Loses up to the debounce delay (~0.5–1 s) | Writes only when something changes. A file of a few KB | **Recommended** |
| D. C plus the content (scrollback) | Same | High: see below | Separate, not recommended now |

What any of them saves is **the list of tabs, not their contents**. The scrollback and the screen
are not saved. On restore each terminal starts with a new shell in its folder.

**Option D (scrollback), as a separate item**: `Term` lives on the UI thread. Turning 10,000 lines
of history per tab into text means walking the whole grid (a few ms per tab, on the window thread)
and writing ~1 MB per tab. Doing it on every change, so it survives a crash, would make the UI stutter
and wear the disk. The only reasonable version is **on clean exit only** (what Windows Terminal
does), which does not help after a crash. The panes would still restart as fresh shells: the old
processes are not brought back. Leave it for later, if anyone asks.

### Recommendation: option C, `session.json`

**Structure** (new `src/session_store.rs`, or inside `config.rs`; serde already exists):

```rust
#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
struct SessionFile {
    version: u32,              // 1; unknown versions are ignored
    active: Option<u64>,       // `key` of the active tab
    view: Option<SavedPane>,   // the split tree (Orion::view), by key
    tabs: Vec<SavedTab>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
struct SavedTab {
    key: u64,                  // the `Tab::id` at save time: only links parent/view/active
    kind: SavedKind,           // Terminal { shell: String /* ShellKind::name */, cwd: Option<PathBuf> }
                               // | Graph | FileGraph { root: PathBuf }
    repo: Option<PathBuf>,
    worktree: Option<PathBuf>,
    branch: Option<String>,
    parent: Option<u64>,       // key of the parent tab ("Test" hangs under its agent)
    custom_title: Option<String>,
    color: Option<String>,     // name of `sidebar::TabColor` (serialized as text)
    agent: Option<String>,
    agent_command: Option<String>,
    task: Option<String>,
    model: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
enum SavedPane { Leaf(u64), Split { row: bool, children: Vec<SavedPane> } }
```

- The terminal's `cwd` comes from `Session::cwd` of the focused pane (updated by OSC 9;9, see
  `session.rs:310`). If the shell does not report it (cmd, fish), use the folder it was opened in.
- `Split` has private fields: `panes.rs` needs `to_saved`/`from_saved` (or `#[derive(Serialize,
  Deserialize)]` on `Pane`/`Split` with the `u64` leaf).
- **Leave out**: `started`, `titled`, `agent_run`, `repo_check`, `agent_notified` (runtime state).

**File**: `config::data_file("session.json")`, next to `window.json`. Tests write nothing (as
today).

**When it is written**:
1. In `Orion::logic`, **at most once per second** (an `Instant` for the last check, so it does not
   run every frame while output streams), build the `SessionFile` (a `Vec` of a few dozen small
   structs: microseconds) and compare it with the last one sent (`PartialEq`). This avoids putting
   a "mark dirty" at each of the ~20 places that change tabs (open, close, rename, colour, reorder,
   split, `cd`...), several of them in `sidebar.rs`, and none can be forgotten.
2. If it changed, send it over an `mpsc::Sender<SessionFile>` to a **writer thread** started in
   `Orion::new`. That thread waits for 500 ms of quiet (`recv_timeout`; each new message replaces
   the previous one), serializes with `serde_json` and calls `config::write_atomic`. The UI never
   touches the disk.
3. In `on_exit`: one synchronous write of the final state, so a clean close never depends on the
   thread.
- Cost: one write of ~1–5 KB per burst of changes (a `cd` produces one). No `fsync`: an Orion crash
  leaves the data in the OS cache, which reaches disk anyway. Only a power cut or a system crash in
  that second could lose it (optionally `File::sync_all` in the writer, ~ms, off the UI thread).
- `ponytail:` for the comparison once per second: a change and a crash within the same ~1.5 s are
  lost.

**How it is restored** (in `Orion::new`, before the first frame; or the first frame, which already
knows `ctx`):
1. Read `session.json`. Missing, unreadable or wrong `version` → Home, as today. Read it **tab by
   tab** (`serde_json::Value` → `SavedTab`, like `parse_saved` in `project.rs`), so one bad tab
   does not discard the rest.
2. For each tab, in order:
   - Terminal: `Session::new_in(ctx, grid, find_shell(shell) → usable_shell, cwd)`.
     - **cwd missing** → its `worktree`, else its `repo`, else the home folder.
     - **Worktree that no longer exists** (`!worktree.is_dir()`, or not in `git worktree list`): open
       the tab in its `repo` and drop `worktree`/`branch`, so the band does not point at a deleted
       branch and `drop_empty_worktree` does not touch anything on close. Count it for a single
       toast: "N tabs opened in their repo because their worktree no longer exists". If the repo
       does not exist either, skip the tab (counted in the same toast).
   - Graph / FileGraph: rebuild them with `Tab::graph(repo)` / `Tab::file_graph(root, repo)` if the
     folder exists (they load lazily when active).
   - Copy `custom_title`, `color`, `agent`, `agent_command`, `task`, `model`, `repo`.
3. Map old `key` → new `Tab::id`, and with it rebuild `parent`, `view` (dropping leaves that did not
   open, which `Split` already does when a tab closes) and `active`.

**Agents that were running**: **they are not relaunched automatically**. Each run spends tokens and
money, may repeat changes on the branch, and may pause on a permission prompt that nobody sees. The
tab comes back with its shell in the worktree, its name, colour and band (agent, task, model), and
the band shows an action "Relaunch the agent" that types `agent_command` (the same thing `launch_agent`
does). Later, a provider with a resume flag (`claude --continue`, `codex resume`) could offer
"Resume the conversation" in `agents::PROVIDERS`. The **orchestrator** finds its tabs by `worktree`
(`app/orchestrate.rs:1590-1600`), so the restored tabs reconnect to the plan in `orchestrate.json`.
Since `agent_run` is not restored, those subtasks are not seen as "running" until relaunched.
`orchestrate.rs` should show this as "interrupted", not as running forever. That touches the
orchestrator: a separate subtask, after the work on "More worktree terminals" is merged.

**When it restores**: always (closed with tabs → they come back), like a browser. Add an option in
`config.toml` (`restore_tabs = true`) for anyone who does not want it. Closing every tab before
quitting leaves an empty session.

**Crash-loop guard**: if restoring itself crashes Orion (a tab that makes something panic), the next
start must not repeat it. Before restoring, rename `session.json` → `session.restoring.json`. After
a few seconds of normal frames, delete it (the writer will already have written a new
`session.json`). If `session.restoring.json` is found at startup, the previous restore did not
survive: open Home with a toast "The previous session was not restored because Orion closed while
opening it".

**Files to touch** (outside this research task):
- New: `src/session_store.rs` (structs, read/write, writer thread) plus its tests at the end (round
  trip, one bad tab does not discard the rest, missing worktree).
- `src/app.rs`: fields `session_tx`, `session_last`, `session_checked`; snapshot in `logic`; write
  in `on_exit`; restore in `new`. **Today this file belongs to "More worktree terminals"**: do it
  after that merge.
- `src/app/panes.rs`: conversion to and from `SavedPane`.
- `src/app/sidebar.rs`: `TabColor` to and from text (also busy right now).
- `src/config.rs`: `restore_tabs` and its line in `docs/configuration.md`.
- `src/app/agentbar.rs` + `src/i18n/*`: the "Relaunch the agent" action and the toasts.

## Summary

- **Ctrl+C in the release build**: a panic in `links::split_location` (`src/links.rs:100`) when
  Ctrl is held over a word that is only digits. A one-line fix (`[_, .., line]`) plus a test.
- **Ctrl+C in a debug build started inside a tab**: not Rust. It is the default Windows `CTRL_C_EVENT` handler (`ExitProcess`). It can
  only reach the **debug** Orion (console subsystem, `main.rs:11`) started with `cargo run` inside an
  Orion tab. Ctrl+C with no selection (often the second Ctrl+C, because copying clears the
  selection) sends `0x03` to the ConPTY, which interrupts everything on that pseudoconsole,
  including the Orion under test. The release build cannot receive it. If it ever closes, it is a
  panic: check `crash.log` and the exit code (`0xC000013A` = Ctrl+C, `101` = panic). **Fixable**
  with a `SetConsoleCtrlHandler` handler that ignores Ctrl+C and Ctrl+Break, in `main.rs`, under
  `cfg(all(windows, debug_assertions))`, with no new dependency. Optionally, keep the selection after
  copying.
- **Tabs**: nothing is saved today. Recommended: `session.json` with the list of tabs (no contents),
  compared once per second in `logic` and written by a thread after 500 ms of quiet, with
  `write_atomic`. Restore on startup. Missing worktrees fall back to their repo. Agents are not
  relaunched: a "Relaunch" action is offered. A guard stops a bad restore from repeating.
