# Configuration reference

Most settings can be changed from the Settings window (`Ctrl+,`, or `Cmd+,` on macOS) or by
editing `config.toml` directly. The Settings window has sections for Appearance, Colors, Font,
Terminal, Agents, Assistant, Usage and Advanced. Changes to `config.toml` apply as soon as the file
is saved, with no restart needed, except `renderer`, which applies on restart (`grid` applies at
once); a `backdrop` may also ask for a restart when the active graphics engine cannot show it.
`[[executor]]` blocks and `[[price]]` entries are edited in the file.

| Platform | Location |
|---|---|
| Windows | `%APPDATA%\orion\config.toml` |
| macOS | `~/Library/Application Support/orion/config.toml` |
| Linux | `~/.config/orion/config.toml` (or `$XDG_CONFIG_HOME/orion/config.toml`) |

> [!WARNING]
> Saving from the Settings window rewrites `config.toml` from scratch, so comments you added by
> hand are not preserved.

Orion also stores these files next to `config.toml`:

- `projects.json` stores the projects saved from **New project** (`Ctrl+Shift+O`, or
  `Cmd+Shift+O` on macOS). It is a JSON array of objects with `dir`, `agent` and `worktree`; the
  most recent project is first and saving the same repository again replaces its entry.
- `window.json` stores the window size and maximized state. The position is intentionally not saved,
  so the window never opens off-screen on multi-monitor setups.
- `session.json` stores the open terminals (shell, folder, repo, worktree, branch, parent tab,
  title, colour, agent, the agent's command, task and model), so they come back when Orion reopens,
  even after a crash. Their contents are not saved: each one starts a new shell in its folder. A
  tab that had an agent asks whether to resume the conversation (Claude Code, when the conversation
  was saved), start from scratch or leave the tab as a plain terminal. Delete the file to open
  Orion without them.

## Files and how Orion reads and writes them

The structures in `src/config.rs` and `src/app/project.rs` define the files:

- **`config.toml`** is parsed into `Settings` with `serde(default)`, so omitted keys take their
  defaults. `config::parse_settings` validates names and values: unknown languages, themes, shells,
  backdrops, renderers and grids are errors; `font.size` is clamped to `6.0..=72.0`,
  `font.line_height` to `1.0..=3.0`, `ui_scale` to `0.5..=3.0` and `assistant.max_output_lines` to
  `5..=400`; colors and saved themes must be `#RRGGBB`; and each `[[daily_limit]]` needs a unique
  tool, at least one of `tokens` or `usd`, and positive values. `config::load_settings` creates the
  file with defaults on first run; if it cannot be parsed, Orion opens with defaults, reports the
  error (line and message) and does not overwrite the file until it is fixed. `config::reload_settings`
  re-reads it when Windows reports a newer modification time (polled about once a second) and keeps
  the previous settings if the new text is invalid. `config::save_settings` regenerates the whole
  file with `config::config_text` and writes it with `config::write_atomic` (a temporary
  `<name>.<pid>.tmp` beside the target, then a rename), so a crash mid-save cannot truncate it.
- **`projects.json`** is a JSON array of `Saved { dir, agent, worktree }`:
  `app::project::load_saved` returns an empty list if the file is missing or unreadable and skips
  individual entries it cannot parse; `app::project::save_saved` writes pretty JSON atomically and
  silently keeps the previous state if the write fails. `Saved::upsert` keys entries by normalized
  path, so `C:\repo` and `c:\repo\` are the same project. Defaults: empty array.
- **`window.json`** is a `WindowState { size: [f32; 2], maximized: bool }`: defaults are
  `size = [1280.0, 800.0]` and `maximized = false`. `config::load_window` returns the defaults when
  the file is missing or unparseable and raises the size to the minimum window size `[720.0, 480.0]`;
  `config::save_window` writes pretty JSON atomically and ignores write errors. While maximized,
  `WindowState::resized` keeps the last non-maximized size. `size` is in logical pixels before the
  `ui_scale` zoom.
- **`session.json`** is written by `app::restore`'s background saver (with `write_atomic`, after half
  a second without changes) with `version`, `active` and `tabs` (`shell`, `cwd`, `repo`, `worktree`,
  `branch`, `parent`, `title`, `color`, `agent`, `agent_command`, `task`, `model`). Splits and the
  Graph/Map tabs are not saved; the orchestrator's plan is stored separately in `orchestrate.json`.
  Before restoring, `session.json` is moved to `session.restoring.json`; if Orion crashes while
  restoring, the next launch starts empty and moves that guard to `session.failed.json`. Entries
  with a missing folder are skipped with a notice.

## General

```toml
language = "en"         # en, es, pt, fr, de; omit it to follow the system language
theme = "Orion"         # Orion, Vercel, Tokyo Night, Catppuccin Mocha, Dracula, Gruvbox, Catppuccin Latte, or a custom theme name
shell = "PowerShell"    # the shell used for new tabs; defaults to the first shell of the platform: PowerShell on Windows, zsh on macOS/Linux
backdrop = "Ninguno"    # Ninguno (none), Mica or Acrílico (acrylic); Windows 11 and macOS
check_updates = true    # check GitHub Releases for a new version on launch (release builds)
status_dots = false     # sidebar: each agent's state as a colored dot instead of its text
ui_scale = 1.0          # size of the whole interface, text included; 1.0 = the system scale
renderer = "Automático" # Automático (auto), DirectX 12, Vulkan, Metal or OpenGL (those available); on restart
grid = "Automático"     # what draws the terminal grid: Automático (auto), GPU or egui; applies at once
auto_executors = true   # orchestrator: offer installed known CLIs as executors
disabled_executors = [] # orchestrator: ids of detected executors to leave out
favorite_models = []    # orchestrator: OpenCode executor ids to offer; empty = generic opencode
simple_executor = "claude-haiku"  # preselected executor for simple subtasks; empty = planner chooses
complex_executor = "claude-opus"  # preselected executor for complex subtasks; empty = planner chooses

[font]
family = "Cascadia Mono"  # an installed font, or the path to a .ttf / .otf file; platform default: Cascadia Mono on Windows, SF Mono or Menlo on macOS, first common monospace on Linux
size = 14.0
line_height = 1.2         # 1.0 = tight, 1.5 = very spaced out; valid range when read is 1.0 to 3.0
```

`shell` accepts only the names Orion knows: on Windows `PowerShell`, `Windows PowerShell`, `cmd`
and `WSL`; on macOS and Linux `zsh`, `bash`, `fish` and `PowerShell`. The Settings window lists only
the shells installed on the machine; if the configured one is missing, Orion falls back to the first
installed shell.

`[colors]` changes single colors (`fg`, `bg`, `selection`, `sidebar`, `accent`, `line`, `hover`,
`ansi0`…`ansi15`) on top of `theme`; **Settings → Colors** writes it. They are edits to the current
theme: picking another theme in Settings or the palette first saves them as your own theme
(`[[custom_theme]]`, named "<theme> personalizado" translated to the current UI language, usually
"<theme> custom") and switches to the new one clean. A hand-written `theme` + `[colors]` still
applies those colors on top of that theme. An invalid value is rejected with the offending key.

The Settings window can also save the current resolved theme under a name (**Save as theme**) and
remove a saved one (**Delete theme**).

### Saved themes: `[[custom_theme]]`

**Settings → Appearance → Save as theme** stores a complete snapshot of the current resolved theme.
Each block has:

| Key | Description |
|---|---|
| `name` | Theme name, shown in the theme picker. Required and non-empty. |
| `fg`, `bg`, `selection` | Required `#RRGGBB` colors. |
| `mono` | Optional, `false` by default. |
| `cursor`, `sidebar`, `accent`, `line`, `hover` | Optional `#RRGGBB` colors. |
| `ansi0`…`ansi15` | Required `#RRGGBB` colors for the 16 ANSI slots. |

`Ctrl+=`, `Ctrl+-` and `Ctrl+0` zoom the whole interface (`Cmd` on macOS); the result is saved as
`ui_scale`.

`Ctrl+click` on a file path opens it in your editor (`code -g path:line:col` when VS Code's `code`
command is installed) or in the default application; URLs open in the browser (`Cmd+click` on macOS).

`renderer = "Automático"` draws with the system's native API through wgpu: DirectX 12 on Windows
(then Vulkan, then OpenGL), Metal on macOS (then OpenGL), also with a `backdrop`. OpenGL is the last
fallback, tried only if the others fail to start. On machines with two GPUs Orion asks for the
dedicated one (in wgpu, and on Windows through the NVIDIA Optimus and AMD PowerXpress exports, so it
also applies with OpenGL). Settings → Advanced shows the engine and the card in use, for example
"Metal · Apple M5 (integrated)". To try another engine without editing the file, start Orion with
`ORION_RENDERER=opengl` (or `metal`, `dx12`, `vulkan`); `WGPU_POWER_PREF=low` makes wgpu pick the
integrated GPU instead. With Vulkan, translucent backdrops are not shown.

`grid` chooses what draws the terminal text. `GPU` uploads one instance per cell to the graphics
card and only re-uploads the rows that changed, with its own glyph atlas; the CPU barely works
when the screen repaints. `egui` is the previous path: the whole screen is rebuilt as shapes and
tessellated on the CPU every frame, even when a single character changed. `Automático` uses the GPU when the engine is wgpu and the adapter is a real card,
and egui otherwise (OpenGL, or a software adapter such as WARP or lavapipe). Both read the same
snapshot of the grid and look the same, and if the GPU fails Orion switches back to egui on the next
frame. The change applies at once, so the two can be compared in the same window; Settings →
Advanced shows which one is in use. `ORION_GRID=gpu` (or `egui`, `auto`) overrides the file for one
run, and `ORION_FRAME_STATS=1` prints, every 5 seconds, how many frames Orion drew and their CPU
cost, with the grid on the GPU or on egui.

## Agent profiles: `[[agent]]`

A profile adds an entry to the command palette and to the new tab menu. Orion opens a tab and
types `command` into your shell.

```toml
[[agent]]
name = "Claude Sonnet"
command = "claude --model claude-sonnet-5-5"
worktree = true
```

| Key | Description |
|---|---|
| `name` | How the agent appears in menus and on its tab. Required. |
| `command` | What is typed into the shell to launch it. Anything you can run in a terminal works. Required. |
| `worktree` | Optional, `false` by default. When `true`, Orion first creates a git worktree in `.orion/worktrees/` on a new branch (`orion/<name>-1`, `orion/<name>-2`, and so on) so several agents can work in parallel. |
| `id` | Optional, for the orchestrator only. The id the profile has in the catalog; by default it comes from `name` (`"My agent"` → `my-agent`). |
| `use_for` | For the orchestrator. A sentence telling the planner when to choose this profile. Needs `executor`. |
| `executor` | For the orchestrator. The interactive command with `{prompt}`, which runs each subtask. Needs `use_for`. |

Installed CLIs from `PROVIDERS` (Claude Code, Gemini CLI, Antigravity CLI, Codex, OpenCode, Aider,
Qwen Code, Copilot, Cursor Agent, Goose, Kimi CLI and Ollama) are detected automatically and need no
profile; see [`agent-providers.md`](agent-providers.md). Add one only to pass options (a model, a
flag), to enable `worktree`, or to use it in the orchestrator. A profile with the same `command` as
a detected agent replaces it in the menu.

### Worktrees

Worktrees live in `.orion/worktrees/` inside the repository, which Orion git-ignores on its own.
Files that git ignores, such as `.env`, are not present in a new worktree. To copy them over, list
them in a `.worktreeinclude` file at the repository root: one relative path per line, files or
folders. Blank lines and lines starting with `#` are skipped, as are absolute paths and paths with
`..`.

Then, in each new worktree, Orion runs the command in `.orion/setup` at the repository root, once,
after the `.worktreeinclude` files are copied. Use it to prepare the worktree: install dependencies,
copy a `.env` that needs some logic, fetch packages. It runs as a shell command in the worktree
(`cmd /C` on Windows, `sh -c` elsewhere) and is stopped after 30 minutes. If it fails, the worktree
is kept as it is and the output is saved in `.orion/setup.log` inside the worktree. Orion does not
show an error message for it.

Worktrees are never deleted automatically. Palette → **Clean up Orion worktrees** removes those
no tab is using, skipping any with uncommitted changes. A branch is deleted only once its work is
already in the current branch (squash merges included).

## Orchestrator

Palette → **Orchestrate a task with agents**. Describe a task and the planner splits it into
independent subtasks, each assigned to the most cost-effective executor that fits it. You can
review and edit the plan before launching: rename subtasks, change their prompts, add or remove
them, switch their executor, and edit dependencies by clicking two nodes in the graph (cycles are
not allowed). Images pasted into the task are saved as PNG files and passed to the planner as
absolute paths, so a subtask prompt that needs one has to name its path.

Once launched, Orion opens one agent per subtask, each in its own worktree and branch. Subtasks
are grouped into rounds by their dependencies, and each card shows the agent's elapsed time and
latest line of activity.

Planning requires at least one supported CLI installed and signed in: Claude Code, Gemini CLI,
Codex, Qwen Code, Antigravity CLI or OpenCode. Claude Code offers four planner models
(the latest Opus, Sonnet, Haiku and Fable), Codex offers the
configured model and one per model in its cache, and OpenCode offers its configured model plus one
per favorite model. See [`agent-providers.md`](agent-providers.md) for the exact commands and
detection rules.

### Shared instructions

Rules that apply to every subtask ("run the tests", "commit on your branch") go once in
`.orion/instructions.md` at the repository root. Orion appends that text to each subtask's task.
Commit the file to share those rules with your team.

Each agent gets its task in `.orion/task.md` inside its worktree, and its tab only asks it to read
that file. The file keeps the task's line breaks and quotes, and has no length limit. It also tells
the agent which files to start from, what its dependencies already did, and the `.orion/check`
command to run before committing. Git ignores it, so it never ends up in a commit.

### Test and check commands

Two optional files at the repository root add commands to the subtask flow:

- `.orion/run` is the command that the **Test** button types into a terminal opened in the
  subtask's worktree, such as `npm run dev` or `cargo run`. If the worktree has no `.orion/run`, Orion
  uses the repository's. If the subtask already has an agent tab, the terminal opens beside it.
- `.orion/check` runs in the subtask's worktree when its agent finishes, before its changes go to
  review. The subtask shows "checking" while it runs (stopped after 30 minutes). If the command fails,
  the subtask is flagged, and its output goes back to the agent when you ask it for changes.

### Choosing executors

- `auto_executors` (default `true`) offers the installed CLIs that have a verified interactive
  template (Codex, OpenCode, Gemini CLI, Antigravity CLI, Qwen Code, Copilot, Cursor Agent and
  Goose) as executors. With `false`, only the Claude models, your profiles and your `[[executor]]`
  blocks are offered.
- `disabled_executors` is a list of ids to leave out of the detected layer, for example
  `["codex"]`. Turning off a CLI id turns off all of its per-model executors too; each Codex model
  and OpenCode model can also be disabled by its own id. It does not affect `[[agent]]` profiles or
  `[[executor]]` blocks. Settings → Agents writes it.
- `favorite_models` lists the OpenCode executor ids to offer (for example
  `["opencode-deepseek-deepseek-v4-pro"]`). When set, OpenCode enters the executor catalog once per
  favorite model with `-m` pinned to that model instead of the generic `opencode`; they can also be
  chosen as planners. With an empty list, or if `opencode models` fails or lists nothing, the
  generic executor remains. Settings → Agents writes it.
- `simple_executor` and `complex_executor` are the executors the orchestrator preselects for simple
  and complex subtasks (defaults: `claude-haiku` and `claude-opus`). An empty value lets the
  planner choose.

### Executors: `[[executor]]`

The three Claude models (`claude-opus`, `claude-sonnet` and `claude-haiku`) are always available as
executors, each in its latest version. To pin an older one, add an executor whose command is
`claude --model claude-opus-5-5 {prompt}`. Add other agents like this:

```toml
# OpenCode with DeepSeek (list your models with `opencode models`)
[[executor]]
id = "deepseek-pro"
use_for = "regular coding: a function, a fix, tests; cheap"
command = "opencode -m deepseek/deepseek-v4-pro --prompt {prompt}"

# Junie (JetBrains)
[[executor]]
id = "junie"
use_for = "changes that touch several files and need to understand the project"
command = "junie --model=mix.normal --prompt={prompt}"
```

| Key | Description |
|---|---|
| `id` | The name shown in the plan. Using the same `id` as a Claude model replaces that model. |
| `use_for` | A sentence telling the planner when to choose this executor. The clearer, the better. |
| `command` | What is typed into the shell. `{prompt}` is replaced by the subtask's prompt. |

Requirements and behavior:

- `{prompt}` is inserted as a single quoted line: line breaks are flattened, double quotes become
  single quotes, and `!` and `%` are removed. If `command` has no `{prompt}`, the prompt is
  appended at the end.
- Only executors whose program (the first word of `command`) is installed are offered to the
  planner. The plan window explains which ones are missing and why.
- The command must open the agent in **interactive** mode with the prompt already submitted.
  Programs that run a task and exit will not work, because the next round starts when you close
  the agent.
- The agent must finish by **committing** on its branch. Subtasks that depend on it stay blocked
  until it does.
- Precedence for a repeated `id` is Claude < detected providers < profiles < `[[executor]]`; the
  last definition wins without moving the entry or duplicating ids.

To test a command, replace `{prompt}` with a short text and run it in a regular Orion tab: it
should open the agent with that text already submitted.

See [`agent-providers.md`](agent-providers.md) for the list of supported CLIs and the source of
each command template.

## Project map: `AGENTS.md`

Palette → **Update the project map** writes an up-to-date file map into `AGENTS.md` at the repository
root (or into `CLAUDE.md` if that is the map the repository already has). It lists the tracked code
and documentation files with the first line of their header comment, grouped by folder, skipping
`.orion/` and capping the list at 300 files with a note for the rest. Only the section between
Orion's markers (`<!-- orion:mapa -->` and `<!-- /orion:mapa -->`) is rewritten; everything you wrote
outside them is preserved. If the repository has no map yet, Orion creates one with the structure
filled in and a section for your conventions.

The orchestrator's planner reads this file before splitting a task, and each subtask starts by
reading it. CLIs that look for their own file (`CLAUDE.md` for Claude Code, `GEMINI.md` for Gemini
CLI and `QWEN.md` for Qwen Code) get a one-line pointer to it, only if that CLI is installed and the
pointer does not already exist. Nothing is committed automatically.

## Usage and cost

Orion reads the session files Claude Code and Codex keep on disk, without any API calls, and
shows tokens and estimated cost per subtask, per plan and per day (click **Today** in the
sidebar). Other CLIs show no data.

Claude prices are built in. Add or override prices with `[[price]]`, in USD per million tokens.
Codex models need one to show a cost.

```toml
[[price]]
model = "gpt-5-codex"
input = 1.0
output = 8.0
cache_read = 0.1        # optional; defaults to input
cache_write = 1.25      # optional; defaults to input
cache_write_1h = 2.0    # optional; defaults to cache_write
```

### Daily budgets

Set daily limits under **Settings → Usage** or in the file. `tool` is
`claude`, `codex` or `total` (omitted means `total`), and each limit accepts `tokens`, `usd` or
both. There can be only one limit per tool; values must be positive and at least one of `tokens`
or `usd` is required. Orion warns at 80% and 100% of its local estimate and the agents can keep
working. Models without a price count only toward token limits.

```toml
[[daily_limit]]
tool = "total"
tokens = 1000000
usd = 5.0
```

## Terminal assistant: `[assistant]`

When a command fails, `Ctrl+Shift+I` (`Cmd+I` on macOS) asks a language model why and how to fix
it. `→` on an empty line types the suggested fix; it is never run automatically. Also available
under **Settings → Assistant**.

```toml
[assistant]
enabled = false
provider = "ollama"     # "ollama", or "openai" for any compatible API (DeepSeek, OpenAI, Groq, LM Studio, vLLM)
base_url = ""           # empty with Ollama = http://localhost:11434; required with openai
model = ""
api_key_env = ""        # the NAME of the environment variable holding the key, e.g. "DEEPSEEK_API_KEY"
auto_suggest = false    # true = ask on every failed command, without waiting for the shortcut
max_output_lines = 60   # lines from the end of the command output sent to the model (5 to 400)
```

The Settings window offers presets for Ollama (local), DeepSeek and an OpenAI-compatible endpoint,
which fill the provider, URL, model and environment variable name. The API key is never stored in
`config.toml`: Orion reads it from the environment variable you name in `api_key_env` (on macOS it
also asks the login shell for variables exported in your shell profile). With a remote provider,
the failed command, your folder and the last `max_output_lines` lines of output leave your machine;
Orion redacts obvious secrets (`API_KEY=…`, tokens, `Authorization`) but not all of them.

## Letting an agent set it up

Any coding agent can edit the file for you. Paste something like this, with your agent's name and
command:

```text
Edit my Orion config.toml (Windows: %APPDATA%\orion\config.toml; macOS:
~/Library/Application Support/orion/config.toml; Linux: ~/.config/orion/config.toml).
Keep every existing entry and add:
- an [[agent]] with name = "<name>" and command = "<command>"
- an [[executor]] with id = "<id>", use_for = "<when to use it>" and command = "<command with {prompt}>"
The command must open the agent in interactive mode with the initial prompt.
Then check that the file is still valid TOML.
```
