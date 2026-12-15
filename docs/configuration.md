# Configuration reference

Every setting can be changed from the Settings window (`Ctrl+,`, or `Cmd+,` on macOS) or by
editing `config.toml` directly. Changes apply as soon as the file is saved, with no restart needed,
except `renderer`, which applies on restart (`grid` applies at once).

| Platform | Location |
|---|---|
| Windows | `%APPDATA%\orion\config.toml` |
| macOS | `~/Library/Application Support/orion/config.toml` |
| Linux | `~/.config/orion/config.toml` (or `$XDG_CONFIG_HOME/orion/config.toml`) |

> [!WARNING]
> Saving from the Settings window rewrites `config.toml` from scratch, so comments you added by
> hand are not preserved.

Orion also stores these files next to `config.toml`:

- `projects.json` stores the projects saved from **New project** (`Ctrl+Shift+O`).
- `window.json` stores the window size and maximized state. The position is intentionally not saved,
  so the window never opens off-screen on multi-monitor setups.
- `session.json` stores the open terminals (folder, repo, worktree, name, colour and agent), so they
  come back when Orion reopens, even after a crash. Their contents are not saved: each one starts a
  new shell in its folder. A tab that had an agent asks whether to resume the conversation (Claude
  Code) or start from scratch. Delete the file to open Orion without them.

## General

```toml
language = "en"         # en, es, pt, fr, de; omit it to follow the system language
theme = "Orion"         # Orion, Vercel, Tokyo Night, Catppuccin Mocha, Dracula, Gruvbox, Catppuccin Latte
shell = "PowerShell"    # the shell used for new tabs
backdrop = "Mica"       # the names the file takes: Ninguno (none), Mica or Acrílico (acrylic)
check_updates = true    # check GitHub Releases for a new version on launch
status_dots = false     # sidebar: each agent's state as a colored dot instead of its text
ui_scale = 1.0          # size of the whole interface, text included; 1.0 = the system scale
renderer = "Automático" # Automático (auto), DirectX 12, Vulkan, Metal or OpenGL (those available); on restart
grid = "Automático"     # what draws the terminal grid: Automático (auto), GPU or egui; applies at once

[font]
family = "Cascadia Mono"  # an installed font, or the path to a .ttf / .otf file
size = 14.0
line_height = 1.2         # 1.0 = tight, 1.5 = very spaced out
```

`[colors]` changes single colors (`fg`, `bg`, `selection`, `accent`, `ansi0`…`ansi15`, …) on top
of `theme`; **Settings → Colors** writes it. They are edits to the current theme: picking another
theme in Settings or the palette first saves them as your own theme (`[[custom_theme]]`, named
"<theme> custom") and switches to the new one clean. A hand-written `theme` + `[colors]` still
applies those colors on top of that theme.

`Ctrl+=`, `Ctrl+-` and `Ctrl+0` zoom the whole interface (`Cmd` on macOS); the result is saved as
`ui_scale`.

`Ctrl+click` on a file path opens it in your editor (`code`, if installed) or in the default
application.

`renderer = "Automático"` draws with the system's native API through wgpu: DirectX 12 on Windows
(then Vulkan), Metal on macOS, also with a `backdrop`. OpenGL is the last fallback, tried only if
the others fail to start. On machines with two GPUs Orion asks for the dedicated one (in wgpu, and
on Windows through the NVIDIA Optimus and AMD PowerXpress exports, so it also applies with
OpenGL). Settings → Advanced shows the engine and the card in use, for example
"Metal · Apple M5 (integrated)". To try another engine without editing the file, start Orion with
`ORION_RENDERER=opengl` (or `metal`, `dx12`, `vulkan`); `WGPU_POWER_PREF=low` makes wgpu pick the
integrated GPU instead.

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

Installed CLIs such as Claude Code, Codex, Gemini CLI, OpenCode and Aider are detected
automatically and need no profile. Add one only to pass options (a model, a flag), to enable
`worktree`, or to use it in the orchestrator. A profile with the same `command` as a detected agent
replaces it in the menu.

### Worktrees

Worktrees live in `.orion/worktrees/` inside the repository, which Orion git-ignores on its own.
Files that git ignores, such as `.env`, are not present in a new worktree. To copy them over, list
them in a `.worktreeinclude` file at the repository root: one relative path per line, files or
folders. Absolute paths and `..` are skipped.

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
not allowed).

Once launched, Orion opens one agent per subtask, each in its own worktree and branch. Subtasks
are grouped into rounds by their dependencies, and each card shows the agent's elapsed time and
latest line of activity.

Planning requires at least one supported CLI installed and signed in: Claude Code, Gemini CLI,
Codex, Qwen Code, Antigravity or OpenCode (with at least one model listed by `opencode models`).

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
  template (Codex, OpenCode, Gemini CLI and others) as executors. With `false`, only the Claude
  models, your profiles and your `[[executor]]` blocks are offered.
- `disabled_executors` is a list of the ids of detected CLIs to leave out, for example
  `["codex"]`. Settings → Agents writes it.
- `simple_executor` and `complex_executor` are the executors the orchestrator preselects for simple
  and complex subtasks (defaults: `claude-haiku-5-5` and `claude-opus-5-5`). An empty value lets the
  planner choose.

### Executors: `[[executor]]`

The three Claude models (`claude-opus-5-5`, `claude-sonnet-5-5` and `claude-haiku-5-5`) are always
available as executors. Add other agents like this:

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

To test a command, replace `{prompt}` with a short text and run it in a regular Orion tab: it
should open the agent with that text already submitted.

See [`agent-providers.md`](agent-providers.md) for the list of supported CLIs and the source of
each command template.

## Project map: `AGENTS.md`

Palette → **Update the project map** writes an up-to-date file map into `AGENTS.md` at the repository
root. It lists every file tracked by git, with the first line of its header comment. Only the section between Orion's markers is rewritten; everything you wrote
outside them is preserved. If the repository has no map yet, Orion creates one with the structure
filled in and a section for your conventions.

The orchestrator's planner reads this file before splitting a task, and each subtask starts by
reading it. CLIs that look for their own file (such as `CLAUDE.md` or `GEMINI.md`) get a one-line pointer
to it, only if that CLI is installed. Nothing is committed automatically.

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
`claude`, `codex` or `total`, and each limit accepts `tokens`, `usd` or both. Orion warns at 80%
and 100% of its local estimate. Models without a price count only toward token limits.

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
enabled = true
provider = "ollama"     # "ollama", or "openai" for any compatible API (DeepSeek, OpenAI, LM Studio)
base_url = ""           # empty with Ollama = http://localhost:11434
model = "llama3.1:8b"
api_key_env = ""        # the NAME of the environment variable holding the key, e.g. "DEEPSEEK_API_KEY"
auto_suggest = false    # true = ask on every failed command, without waiting for the shortcut
```

The API key is never stored in `config.toml`: Orion reads it from the environment variable you
name in `api_key_env`.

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
