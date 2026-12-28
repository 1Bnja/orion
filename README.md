<p align="center">
  <img src="assets/orion.png" width="112" alt="Orion">
</p>

<h1 align="center">Orion</h1>

<p align="center">
  The open-source (MIT) agentic terminal for coding with every AI provider you already use.
</p>

<p align="center">
  <a href="https://github.com/1Bnja/orion/releases/latest"><img src="https://img.shields.io/github/v/release/1Bnja/orion?label=release" alt="Latest release"></a>
  <a href="https://github.com/1Bnja/orion/actions/workflows/ci.yml"><img src="https://github.com/1Bnja/orion/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT License"></a>
</p>

<p align="center">
  <a href="https://orioncat.app"><b>orioncat.app</b></a> |
  <a href="#installation">Download</a> |
  <a href="docs/configuration.md">Configuration</a> |
  <a href="CHANGELOG.md">Changelog</a> |
  <a href="https://github.com/1Bnja/orion/issues">Issues</a> |
  <a href="#contributing">Contributing</a>
</p>

<p align="center">
  <img src="docs/screenshots/home.webp" width="860" alt="Orion home screen on macOS">
</p>

## Why Orion

Coding agents are moving to the command line: Claude Code, Codex, Gemini CLI, GitHub Copilot CLI,
Cursor Agent, OpenCode and more. Each one is good at different things, and each comes with its own
subscription. Orion is the terminal that brings them together.

- It uses the subscriptions you already have. Orion drives the official CLIs you are signed in
  to, so there are no API keys or extra accounts, and every request goes through your own plan.
- It orchestrates the work for you. Describe a task once and Orion plans it, splits it into
  subtasks and hands each one to the agent and model best suited for it.
- It runs agents in parallel without conflicts. Every agent works in its own `git worktree` and
  branch, so several can change the same repository at once.

Under the hood it is a fast, native terminal written in Rust for Windows, macOS and Linux. It
ships as a single binary with no server and no telemetry.

## How it works

1. Open the project's orchestrator tab (beside the Git graph) and describe what you want done.
   You can paste images or use `+` to attach an image, a project file or folder, a document or a
   link.
2. A planner agent splits the work into subtasks on a vertical board with rounds and dependencies,
   chooses an executor for each one, and warns when subtasks touch the same files so you can
   serialize them (**Chain**). You can edit any of it before launching.
3. Orion opens one tab per subtask, each in its own worktree and branch, runs them in rounds as
   their dependencies complete, and surfaces a notice for the first subtask that needs you.
4. You review what each agent changed on its branch, merge it or discard it, and Orion cleans up
   the worktrees afterwards.

## Features

### Orchestrator

- Plans with any supported CLI you have installed: Claude Code, Codex, Gemini CLI, Qwen Code,
  Antigravity or OpenCode. See [agents and executors](docs/agent-providers.md) for the full list
  and what each one can do.
- Asks Claude Code for the latest Opus, Sonnet, Haiku and Fable without updating Orion (or pin an
  older version with `[[executor]]`), and assigns each subtask the most cost-effective executor.
- A vertical board for planning and tracking: rename subtasks, rewrite prompts, add or remove
  them, edit dependencies, spot file clashes and click **Chain** to run conflicting subtasks in
  order.
- Attach context from `+` (images, project files or folders, documents, links) or paste
  screenshots from the clipboard.
- Live progress for every agent: its round, elapsed time, latest line of activity, and a top
  notice showing the first subtask that needs you.
- Team-wide rules (such as "run the tests" or "commit on your branch") written once in
  `.orion/instructions.md` and added to every subtask.
- A **Test** button on each subtask opens a terminal in its worktree and types the command from
  `.orion/run`. An optional `.orion/check` runs before a subtask goes to review.

### Any agent, any provider

- Installed CLIs are **detected automatically**: Claude Code, Gemini CLI, Antigravity CLI, Codex,
  OpenCode, Aider, Qwen Code, GitHub Copilot CLI, Cursor Agent, Goose, Kimi CLI and Ollama.
- Mix providers in a single plan: Claude for the hard parts, a cheaper model for tests, a local
  [Ollama](https://ollama.com) model for the rest.
- Add any other CLI as an agent or executor with a few lines of `config.toml`
  ([configuration reference](docs/configuration.md), [agents and executors](docs/agent-providers.md)).

### Worktree workflow

- Every agent can run in a dedicated `git worktree` and branch, created in `.orion/worktrees/`.
- Git-ignored files such as `.env` are copied into new worktrees when listed in
  `.worktreeinclude`.
- `.orion/setup` runs once in each new worktree to prepare it, such as installing dependencies. If
  it fails, its output is saved in `.orion/setup.log`.
- A review window shows what an agent changed on its branch, ready to merge or discard.
- Worktrees are never deleted behind your back. Cleanup skips anything with uncommitted changes
  and only removes branches that are already merged.

### Shared context, cost and attention

- Orion keeps an `AGENTS.md` at the repository root with an up-to-date file map, so every agent
  starts from the same context regardless of its CLI. It only rewrites the section between its own
  markers and never commits for you.
- Tokens and estimated cost are shown per subtask, per plan and per day, read locally from the
  session files Claude Code and Codex keep on disk. Optional daily budgets warn you at 80% and
  100%.
- A tab pulses when its agent finishes or asks for permission, even while you are looking at
  another one. Agent state can also be shown as a colored dot that pulses while it works
  (Settings → Appearance, or `status_dots = true`).

### Git, built in

- A branch and commit graph with search, ref labels and commit details. Double-click anywhere in
  the graph (commits, local or remote branches, tags) to switch branches;
  a remote branch is also pulled (fast-forward only).
- Fetch, pull, push, branches, stashes, merges and pull requests from the same view.
- Stage changes by file or by hunk before committing.
- An interactive map of the files in a folder and the links between them, with the option to send a
  file and its dependencies straight to the orchestrator.

From the terminal, `orion graph` queries the cached dependency graph (`query`, `summary`, `path`,
`refresh`, `list`, `clear`) without rescanning the repo:

```sh
orion graph query src/app.rs
```

### A terminal worth using on its own

- Every command and its output form a block labeled with its result and duration, such as
  `✓ 120 ms`. Failed commands stand out in red. Copy, collapse, and jump between blocks with
  `Ctrl+↑` / `Ctrl+↓`.
- Each project in the sidebar is a box with its git graph and orchestrator, its agents and its
  terminals; other open and saved projects stay folded below. Split panes and a command palette
  (`Ctrl+Shift+P`) cover the rest. Right-click a tab to rename it or tint its row with one of
  seven colors.
- The terminal grid is drawn on the GPU by default (`grid = "Automático"`), falling back to the
  egui renderer when the GPU is unavailable.
- Suggestions from your history appear as you type, and `→` accepts them.

### Terminal assistant (optional)

When a command fails, press `Ctrl+Shift+I` (`Cmd+I` on macOS) to ask a language model what went
wrong and how to fix it. It works with a local [Ollama](https://ollama.com) model or any
OpenAI-compatible API. The suggested fix is typed onto the command line for you to review and is
never run automatically. The assistant is disabled by default.

### Everything else

- **Languages:** English, Spanish, Portuguese, French and German, following your system language
  by default.
- **Themes:** seven built-in dark and light themes, including Tokyo Night, Catppuccin, Dracula
  and Gruvbox.
- **Native translucency:** Mica or acrylic on Windows 11 and vibrancy on macOS.
- **Motion:** smooth UI transitions that respect "Reduce motion" on macOS and disabled animation
  effects on Windows.
- **Fonts:** any installed font, or drop a `.ttf` / `.otf` file onto the window.
- **Shells:** PowerShell, Windows PowerShell, cmd and WSL on Windows; zsh, bash, fish and
  PowerShell on macOS and Linux.
- **A complete terminal:** 24-bit color, mouse support, full-screen apps, `Ctrl+click` on links and
  `file:line` paths, multi-line input with `Shift+Enter`, and pasted images saved as PNGs whose
  path is typed for you.
- **Tabs come back** when Orion reopens, even after a crash; a tab that had an agent asks whether
  to resume the conversation (Claude Code) or start from scratch.
- **Automatic updates** on Windows, macOS and Linux.

## Installation

Download the latest build for your platform from [orioncat.app](https://orioncat.app) (or from
[GitHub Releases](https://github.com/1Bnja/orion/releases/latest)). Updates are served from
`downloads.orioncat.app`.

> If you are on 1.4.0 or older, download 1.5.0 or later manually once: older versions can no
> longer update themselves from GitHub.

### Windows

1. Download `orion-<version>-windows-x64.zip`.
2. Extract it anywhere and run `orion.exe`.

Orion is portable: nothing is installed and nothing else is required. To uninstall, delete the
folder and, optionally, your settings in `%APPDATA%\orion`.

### macOS

Requires macOS 11 or later. A single universal build runs on both Apple Silicon and Intel.

1. Download `orion-<version>-macos.zip`.
2. Extract it and move `Orion.app` to **Applications** (required for automatic updates).
3. Open it once with **right-click → Open** and confirm.

Orion is not yet signed with an Apple Developer certificate, so macOS asks for confirmation the
first time. On macOS 15 or later, try to open the app, then go to **System Settings → Privacy &
Security** and click **Open Anyway**. Alternatively, run:

```sh
xattr -dr com.apple.quarantine /Applications/Orion.app
```

To uninstall, move `Orion.app` to the Trash and, optionally, delete
`~/Library/Application Support/orion`.

### Linux

Requires x86_64 and a recent distribution (the build targets a current Ubuntu release) running X11
or Wayland.

```sh
tar -xzf orion-*-linux-x64.tar.gz
cd orion-*-linux-x64
install -Dm755 orion ~/.local/bin/orion
install -Dm644 orion.desktop ~/.local/share/applications/orion.desktop
install -Dm644 orion.png ~/.local/share/icons/hicolor/256x256/apps/orion.png
```

Make sure `~/.local/bin` is on your `PATH`. Orion updates itself on Linux too. To uninstall, remove
those three files and, optionally, `~/.config/orion`.

### Build from source

Requires a recent stable [Rust toolchain](https://rustup.rs).

```sh
git clone https://github.com/1Bnja/orion.git
cd orion
cargo run --release
```

## Keyboard shortcuts

On macOS, use `Cmd` wherever the table says `Ctrl`, except for `Ctrl+C` (interrupt) and `Ctrl+Tab`
(switch tabs).

| Shortcut | Action |
|---|---|
| `Ctrl+Shift+P` | Command palette |
| `Ctrl+,` | Settings |
| `Ctrl+B` | Show or hide the sidebar |
| `Ctrl+Shift+T` | New tab |
| `Ctrl+Shift+O` | New project: open a repository with one or more agents |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Alt+1` to `Alt+9` | Go to tab by position (`Cmd+1` to `Cmd+9` on macOS) |
| `Ctrl+Shift+D` / `Ctrl+Shift+E` | Split right / down |
| `Ctrl+Alt+Arrow` | Move focus to the neighboring pane (`Cmd+Option+Arrow` on macOS) |
| `Ctrl+Shift+W` | Remove the pane from the view (its tab stays open) |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom the interface in / out / back to the default size |
| `Ctrl+↑` / `Ctrl+↓` | Previous / next command block |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copy / paste (`Cmd+C` / `Cmd+V` on macOS) |
| `Ctrl+Shift+I` | Ask the assistant about the last failed command (`Cmd+I` on macOS) |
| `→` | Accept the suggestion; on an empty line, insert the assistant's fix |
| `Shift+Enter` | New line without running the command |
| `Ctrl+click` | Open the link or file path under the cursor |

## Configuration

Everything can be changed from the Settings window (`Ctrl+,`) or by editing `config.toml`.
Changes apply as soon as the file is saved.

| Platform | Location |
|---|---|
| Windows | `%APPDATA%\orion\config.toml` |
| macOS | `~/Library/Application Support/orion/config.toml` |
| Linux | `~/.config/orion/config.toml` (or `$XDG_CONFIG_HOME/orion/config.toml`) |

```toml
theme = "Orion"
shell = "PowerShell"

[font]
family = "Cascadia Mono"
size = 14.0
```

See the **[configuration reference](docs/configuration.md)** for every option, including agent
profiles, orchestrator executors, the terminal assistant and usage budgets. The supported CLIs and
their executor templates are listed in [agents and executors](docs/agent-providers.md).

### Shell support

Command blocks and folder-aware tab titles require shell integration, which Orion currently
provides for **PowerShell**, **zsh** and **bash**. Other shells work as a regular terminal.

## Privacy

Orion has no accounts and collects no telemetry. It only connects to the network to:

- check `downloads.orioncat.app` for updates (disable with `check_updates = false`), and
- reach the language model you configure for the terminal assistant, if you enable it.

The agents you launch talk to their own providers exactly as they would in any other terminal:
Orion never sees, stores or proxies your credentials. Usage and cost figures are computed locally
from files already on your disk.

## Contributing

Issues and pull requests are welcome — target the `develop` branch (`main` only accepts PRs from
`develop`). Before opening a pull request, make sure the same checks that run in CI pass on your
machine:

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

To work on the landing page (outside the Rust CI):

```sh
cd site
npm ci
npm run dev
```

[`AGENTS.md`](AGENTS.md) describes the project structure and conventions. Every source file starts
with a header comment explaining what it does and why.

## License

Orion is released under the [MIT License](LICENSE).
