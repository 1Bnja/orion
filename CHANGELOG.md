# Changelog

All notable changes to Orion are documented in this file. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The release workflow uses the section for each tag as the GitHub Release notes.

## [Unreleased]

## [1.6.0] - 2026-12-27

**If you are on 1.4.0 or older, download this version by hand once** from
[orioncat.app](https://orioncat.app): those versions can no longer update themselves from GitHub.

### Added

- **Antigravity models in the orchestrator:** each model of your Antigravity CLI can be the planner
  or receive subtasks, as with Codex. Without a list, the model configured in the CLI is used.
- **More languages in the file map:** Godot, C#, Java, Kotlin, Dart, HTML, Astro and other text
  files now appear with their links. Images, binaries and lockfiles stay out.
- **Smoother navigation:** project folders and the sections of the Git graph and Settings unfold and
  fold back, with an arrow that turns; the highlight of the active tab slides to the new one; tabs,
  Settings sections and notices fade in; menus grow from where you clicked, and buttons and rows
  light up gradually. Everything takes 200 ms or less and responds from the first frame. With
  "Reduce motion" on macOS, or animation effects off on Windows, nothing is animated.

### Changed

- **New menus everywhere:** right-click menus and the «+» ones share one design: an icon per
  action, shortcuts aligned on the right, full-width rows, clear groups, and what deletes or
  discards something in red. A project now shows the same menu from its «+» and with a right
  click; a tab's color is picked right in its menu, which can also close the tab.
- **A folded project lights up with the same box it has when open:** unfolding it only extends the
  box downward.
- **Showing or hiding the sidebar no longer stutters:** the terminal used to change size on every
  frame of the slide; now it does it once, at the end.
- **Double-clicking a remote branch in the Git graph also pulls it**, so you land on its latest
  commit. It only fast-forwards: if your local branch has diverged, or the pull fails, the switch
  still happens, your commits stay as they were and Orion shows why.
- **The Antigravity planner can look through the repository:** it runs in Antigravity's sandbox with
  permission to use commands, which it needs to list and search files.

### Fixed

- **Long tasks with the Antigravity planner:** the task no longer travels as a command argument,
  which had a length limit and quoting problems on Windows, and a plan that arrives as text is
  read too.

## [1.5.0] - 2026-12-23

**If you are on 1.4.0 or older, download this version by hand once** from
[orioncat.app](https://orioncat.app): Orion can no longer update itself from GitHub.

### Added

- **Images in the orchestrator task:** paste an image into the task (`Ctrl+V`). It is saved as a
  PNG and shown as a pill that can be removed with its X; hovering its name shows a thumbnail and
  the path. The planner receives the absolute paths as attachments and can put them in the prompts
  of the subtasks that need them.
- **Double-click to switch branches anywhere in the Git graph:** on a commit's row, a branch, a
  remote branch (it creates the local one, or uses the one you have) or a tag. If the commit has
  several branches it asks which one; without a branch it asks first, because HEAD is left
  detached. If the branch is open in an agent's worktree, Orion takes you to its tab, and if the
  switch would overwrite uncommitted changes it offers to stash them first.
- **Send a file from the file map to the orchestrator**, with its dependencies as the focus of the
  task, or copy that context to paste it in a model.
- **`orion graph` in the terminal:** what a file depends on and what depends on it, the shortest
  path between two files and a summary of the project, without scanning the repository.
  `orion graph --help` lists the commands.

### Changed

- **Downloads and updates come from `downloads.orioncat.app`** instead of GitHub Releases.
- **New Claude models are used without updating Orion.** The orchestrator asks Claude Code for the
  latest Opus, Sonnet, Haiku and Fable instead of a fixed version, and shows which version that is.
  Saved choices are converted; to pin an older version, add an `[[executor]]`. The usage panel also
  knows the prices of Opus 5.6 and Sonnet 5.6.
- **The orchestrator tab was redesigned.** The task is written in a centered box whose «+»
  attaches an image, a project file or folder, a document or a link; the team and the planner are
  chosen from its bar, in menus grouped by provider with each one's logo, and the last plans of the
  project are listed below.
- **The plan and its tracking are one vertical board:** a card per subtask with its columns aligned,
  the round on the left and the dependencies in a single line. Possible clashes read as sentences,
  and «Encadenar» puts in order every subtask that touches the same file. While the agents work, a
  notice on top shows the first subtask that needs you.
- **The orchestrator opens without a pause the first time:** OpenCode's models are looked up in the
  background when Orion starts.
- **The file map opens from a cache** and only reads again the files that changed. The nodes you pin
  stay in place the next time.
- **The orchestrator is a tab of its project**, beside the Git graph, instead of a floating window.
  Closing it keeps the plan while Orion stays open, and its row in the sidebar shows its progress
  (`3/5 finished`, or `Finished`).
- **A terminal opened in an agent's worktree sits indented under its agent**, next to a guide line
  that links it to the worktree.
- **`AGENTS.md` and its project map were brought up to date** with the current repository
  structure, including tab restoration, the GPU grid modules and frame stats.
- **Each project in the sidebar is a box.** Its header (arrow, folder, name, «Active» on the
  project of the current tab, and the «+» under the mouse) folds and unfolds it. Inside, one line
  per row: Git graph and Orchestrator always (a click opens them), then «Agents» and «Terminals».
  Each agent shows its state on the right of its name and, below it in a small quiet line, its
  subtask, which shimmers while the agent works. The other projects, open or saved, are listed
  below, folded, and unfold the same way.
- **Agent state as a colored dot** (Settings → Appearance, or `status_dots = true`): for those who
  already know what each color means, a dot that pulses while the agent works replaces the text.
- **«Working» is purple in every theme**: before it used the accent, which in the monochrome themes
  (Orion, Vercel) is the color of the text and did not stand out.
- **Antigravity CLI has its own logo** instead of the generic terminal.

## [1.4.0] - 2026-12-13

### Added

- **The terminal grid draws on the GPU** (Settings → Advanced → «Terminal grid», or `grid` in
  `config.toml`). Before, every repaint rebuilt the whole screen on the CPU, even when a single
  character changed (a spinner, the cursor): at 1440p that was 7.2 ms per frame for a full-screen
  TUI, more than the 6.9 ms a frame has at 144 Hz, and 3.3 ms with a still screen. Now each cell is
  one instance on the graphics card, with its own glyph atlas, and only the rows that changed are
  uploaded: about 1.5 ms for that TUI and almost nothing for a still screen. In the real app, with
  a full-screen TUI at 60 fps, Orion's CPU per frame drops from about 3.6 ms to 1 ms on an Apple
  M5. `Automático` uses it when the engine is wgpu and the card is real hardware, and falls back to
  the previous path otherwise or if the GPU fails. `ORION_FRAME_STATS=1` prints frames and their
  CPU cost every 5 seconds.

### Changed

- **macOS draws with Metal by default**, also with a translucent backdrop (it used OpenGL).
- On machines with two GPUs Orion asks for the dedicated one, also with OpenGL on Windows.
- The terminal grid only rebuilds the rows that changed, which halves the CPU of a still screen.
- **Each orchestrator subtask goes in `.orion/task.md`** inside its worktree, instead of travelling
  as a shell argument: line breaks, quotes, `!` and `%` survive, and the ~8000-character limit of
  `.cmd` shims is gone. The file has fixed sections (task, files, what is already done, how to
  verify) and asks the agent to run `.orion/check` before committing. «Pedir cambios» uses it too.
- **A simpler project `+` menu:** «Agente ▸» (the available agents, in the repo folder),
  «Terminal» and «Grafo de dependencias». Next to the project name only the git and orchestrator
  icons remain. Agents in a new branch are still in the command palette and «Nuevo proyecto…».

### Fixed

- **OpenCode models show the name OpenCode gives them** («DeepSeek V4.1 Flash 1017»), next to the
  id that goes in `-m` (`deepseek/deepseek-flash`), and the favorites search finds them by either.

## [1.3.0] - 2026-12-10

### Added

- **Tabs come back when Orion reopens**, also after a crash: each terminal opens again in its
  folder, with its name and colour. A tab that had an agent asks whether to resume the
  conversation (Claude Code, which Orion now launches with its own session id) or start from
  scratch, and warns that the first message after resuming sends the whole conversation again.
- **Favorite OpenCode models:** search and star them in Settings → Agents, and the orchestrator
  can plan with them and assign them subtasks. They have their own «OpenCode» group in the team.

### Changed

- The orchestrator offers only your favorite OpenCode models instead of every model OpenCode
  lists. With no favorites there is a single «OpenCode», with whatever model it has selected.
- Less work per frame with agents running: their activity is now computed once.

### Fixed

- On Windows, Orion now reads the models of an OpenCode installed with npm, which it never
  listed.
- Holding `Ctrl` (for example for `Ctrl+C`) with the mouse over a number in the terminal closed
  Orion.

## [1.2.0] - 2026-12-07

### Added

- **Paste images into agent tabs:** when the clipboard holds an image, `Ctrl+V` (or «Paste») saves it
  as a PNG in a temp folder and types its path, which Claude Code and Codex attach.
- **File map:** drag a node to pin it in place.
- A folder icon next to each project name in the sidebar.

### Changed

- «Test» on an orchestrator subtask opens its terminal as a child tab under the agent's tab instead of
  a split, so the agent's view is no longer squeezed. A second «Test» reuses it.

## [1.1.0] - 2026-12-07

### Added

- **Tabs:** right-click any tab in the sidebar to rename it inline or give it a soft color tint.
  «Restore name» goes back to the automatic title. Names and colors last as long as the tab.
- **`.orion/setup`:** a command that prepares every new worktree (for example `npm install` or
  `cargo fetch`) before the agent starts. If it fails, the agent still starts and the error is
  written to `.orion/setup.log`.
- **«Test» button** on orchestrator subtasks: opens a terminal in the subtask's worktree and types the
  command from `.orion/run`.
- **«Finish» button** in the agent bar: marks a running subtask as done and opens the orchestrator to
  review it.

### Changed

- Notifications at the bottom now sit above every window, are larger, stay for 5 seconds and can be
  closed with their X.
- Orchestrator cards are cleaner (executor, time and usage on one line, actions on their own row),
  and the orchestrator window is wider.
- The project documentation, `AGENTS.md` and the generated project map text are now in English.

### Fixed

- The window can be resized from all four edges and corners, not only the top (Windows and Linux).
- «Clean» on a plan no longer freezes the window: shells, worktrees and branches are removed in the
  background while a spinner shows progress.
- The project map no longer adds an extra blank line after its block in files with CRLF line endings.
## [1.0.0] - 2026-12-06

First stable release. This section summarizes everything since 0.1.0. Each earlier version has a
one-line entry below.

### Added

- **Orchestrator:** describe a task and a planner (Claude Code, Gemini CLI, Codex, Qwen Code or
  Antigravity) splits it into subtasks, chooses an executor for each one and runs them in rounds as
  their dependencies finish. The plan is editable (prompts, dependencies, executor per subtask), and
  each agent shows its elapsed time and latest activity.
- **Orchestrator review:** "Review changes" opens a full view of a finished subtask, with its commits,
  the files it touched and the colored diff of each one, so you can approve it, discard it or ask for
  changes from there. Each round can be set to "Auto-approve": its subtasks are approved without
  waiting for you as soon as the agent has committed and finished replying (no need to close it),
  and it passes `.orion/check`. A subtask that fails stays up for review and only holds back the
  subtasks that depend on it.
- **OpenCode models:** each model listed by `opencode models` is its own executor, and OpenCode can
  plan in read-only mode. Settings → Agents has a switch per model, like Codex.
- **Shared context:** `.orion/instructions.md` holds rules added to every subtask, and `AGENTS.md`
  holds an up-to-date file map that every agent reads.
- **Agents and worktrees:** installed CLIs are detected automatically. Agent profiles can open in
  their own git worktree and branch. Review, merge or discard an agent's branch from its tab, clean
  up finished worktrees, and copy git-ignored files listed in `.worktreeinclude` into new worktrees.
- **Git graph (Grafo):** branches and commits with refs, commit details, hunk-level staging, commits,
  fetch, pull, push, branches, stashes, merges and pull request badges.
- **File map:** an interactive graph of the files in a folder and the links between them.
- **Usage and cost:** tokens and estimated cost per subtask, plan and day, read from the session files
  Claude Code and Codex keep locally. Daily budgets warn at 80% and 100%.
- **Terminal assistant** (`Ctrl+Shift+I`): explains a failed command and types a suggested fix for you
  to review. Works with Ollama or any OpenAI-compatible API. Disabled by default.
- **Terminal:** command blocks that show status and duration, shell integration for PowerShell and
  zsh, history suggestions, tabs grouped by repository in a sidebar, split panes, a command palette
  (`Ctrl+Shift+P`), `Ctrl+click` on links and file paths, and a window size that is remembered.
- **Platforms:** Windows 11 (Mica and acrylic backdrops), macOS (native vibrancy, menu bar, universal
  build) and Linux (x86_64). Built-in updater on all three.
- **Interface:** English, Spanish, Portuguese, French and German; seven built-in themes; adjustable UI
  scale; a new home screen.
- **Crash log:** panics are written to `crash.log` in the configuration folder.
- **Release pipeline:** a tag builds, tests and packages all three platforms, with SHA-256 checksums.
- **Landing page** at [orioncat.app](https://orioncat.app).

### Changed

- The orchestrator is built around a planner and per-subtask executor selection. Executors and CLI
  agents share one catalog, and executors can be added in `config.toml`.
- Settings is a sectioned window with search. Agents and local Ollama models are managed from it.
- The window chrome, navigation and default theme (Orion) were refreshed.
- The README was rewritten in English around the app, and the configuration reference lives in
  `docs/configuration.md`.

### Fixed

- Text stays readable on colored backgrounds (minimum contrast), and the terminal no longer gets clipped.
- Closing the last tab no longer panics.
- The Settings window no longer shakes on Windows 11, and the Grafo tab no longer scrolls horizontally on Windows.
- The orchestrator notices when an agent finishes, even after a full-screen app, and retries subtasks
  blocked by a missing commit.
- Worktree cleanup no longer freezes the window, and it removes branches that are already merged.
- The Graph's «Delete merged branches» no longer removes worktrees open in a tab or branches of a plan that is still running.
- «Clean worktrees» no longer removes a worktree while the orchestrator or a new tab is still creating it.
- The Graph's «Delete branch» no longer removes a worktree open in a tab, and only removes it when the branch can be deleted.
- The orchestrator's «Discard» forces the removal and no longer fails when the branch is already gone.
- Closing Orion or a tab while an agent is running now asks for confirmation.
- Switching themes no longer carries over colors edited in the previous theme: edits are saved as a
  custom theme («<theme> personalizado») and the chosen theme is applied clean.

## [0.11.0] - 2026-11-25

Grafo tab with the repository's branch and commit tree, refreshed chrome and settings, and an opaque Settings window on Windows 11.

## [0.10.0] - 2026-11-24

Sectioned Settings window with color overrides, orchestrator executors from `config.toml`, rounds for dependent subtasks, review and merge of agent branches, and worktrees inside `.orion/worktrees`.

## [0.9.0] - 2026-11-22

Projects with several agents at once, a project picker, a grouped sidebar with saved projects, and worktree cleanup.

## [0.8.0] - 2026-11-20

Vercel theme, which becomes the new default, and a fix for a panic when closing the last tab.

## [0.7.1] - 2026-11-20

New icon: a geometric cat that winks at the prompt.

## [0.7.0] - 2026-11-20

Native vibrancy backdrop on macOS.

## [0.6.0] - 2026-11-20

Orchestrator that splits a task across several agents.

## [0.5.0] - 2026-11-19

macOS support: build, release and updater, zsh shell integration, Cmd shortcuts, native menu bar and Orion's own title bar. Panics are written to a crash log.

## [0.4.0] - 2026-11-19

Agent profiles that can open in their own git worktree, `Ctrl+click` on links and `file:line` paths, and dropped files pasted as quoted paths.

## [0.3.1] - 2026-11-19

Fixes for a crash when choosing a bitmap `.fon` font and for block labels covering long commands.

## [0.3.0] - 2026-11-18

Programs can copy to the clipboard (OSC 52), `Shift+Enter` inserts a new line, and tabs and panes ask for attention when an agent needs it.

## [0.2.0] - 2026-11-18

Built-in updater, and Mica and acrylic backdrops on Windows 11.

## [0.1.1] - 2026-11-18

Fix for tab completion moving focus, and a rewritten README.

## [0.1.0] - 2026-11-18

First release: a terminal for Windows built on ConPTY, with a real grid, ANSI and truecolor, command
blocks with status and duration, tabs, splits, a command palette, themes and PowerShell integration.
