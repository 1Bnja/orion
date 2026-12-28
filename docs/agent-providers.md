# Agents and executors

`src/agents.rs::PROVIDERS` is a slice of `Provider` blocks. Each block has a `logo`, `name`,
`binary`, `command`, `about`, `executor`, `use_for` and `install`:

- `binary` is what Orion looks for to detect the CLI.
- `command` is what is typed into a new tab from the palette and the new-tab menu.
- `executor` is only defined when there is a verified way to send the initial prompt and keep an
  interactive session; `Aider`, `Kimi CLI` and `Ollama` have `None`.
- `use_for` is the sentence sent to the planner describing what the CLI is useful for.
- `install` is an official installation URL or command shown in Settings → Agents; Orion does not
  install agents automatically.

## Provider catalog (`PROVIDERS`)

| Provider | `binary` | Palette `command` | `executor` template | `install` |
| --- | --- | --- | --- | --- |
| Claude Code | `claude` | `claude` | `claude {prompt}` | `https://code.claude.com/docs/en/setup` |
| Gemini CLI | `gemini` | `gemini` | `gemini --prompt-interactive {prompt}` | `https://geminicli.com/docs/get-started/installation/` |
| Antigravity CLI | `agy` | `agy` | `agy -i {prompt}` | `https://antigravity.google/docs/cli/reference/` |
| Codex | `codex` | `codex` | `codex {prompt}` | `https://github.com/openai/codex#installation-and-setup` |
| OpenCode | `opencode` | `opencode` | `opencode --prompt {prompt}` | `https://opencode.ai/docs/` |
| Aider | `aider` | `aider` | None (`--message` exits after answering) | `https://aider.chat/docs/install.html` |
| Qwen Code | `qwen` | `qwen` | `qwen --prompt-interactive {prompt}` | `https://github.com/QwenLM/qwen-code#installation` |
| Copilot | `copilot` | `copilot` | `copilot -i {prompt}` | `https://github.com/github/copilot-cli#installation` |
| Cursor Agent | `cursor-agent` | `cursor-agent` | `cursor-agent {prompt}` | `https://cursor.com/docs/cli/installation` |
| Goose | `goose` | `goose session` | `goose run --interactive --text {prompt}` | `https://github.com/aaif-goose/goose#install` |
| Kimi CLI | `kimi` | `kimi` | None (`--prompt` exits after answering) | `https://moonshotai.github.io/kimi-cli/en/` |
| Ollama | `ollama` | `ollama launch` | None (`ollama launch` opens the integration picker) | `https://ollama.com/download` |

The `about` and `use_for` strings are in the `Provider` blocks in `src/agents.rs`; the command
values are tested to contain `{prompt}` and to start with the provider's `binary`.

## Detection: what counts as installed

`agents::locate(binary)` and `agents::installed()` search the `PATH` plus the usual installer
folders:

- `~/.local/bin`, `~/.npm-global/bin`, `~/.bun/bin` and `~/.claude/local`;
- on Windows `%APPDATA%\npm` and `%LOCALAPPDATA%\agy\bin` when `agy.exe` exists there;
- `/opt/homebrew/bin` and `/usr/local/bin`.

On Windows the executable names tried are `.exe`, `.cmd` and `.bat`; on other systems the bare name
is used. A `.cmd`/`.bat` npm shim whose first quoted `%dp0%\…` target does not exist is classified as
`Located::Broken { missing }` instead of `Ready` (the optional `IF EXIST` lines for bundled
`node.exe` are ignored). `agents::installed()` returns only the `Ready` providers, `agents::broken()`
returns the broken ones with the missing path, and Settings → Agents shows both. The search is
cached and refreshed in the background every 5 seconds, so a newly installed CLI appears without
restarting Orion; the first search runs immediately and later checks never block the window.

The presence of the binary does **not** check credentials, models or the CLI's own configuration.
`agents::provider_for` resolves a command to a provider by its program name (including npm package
aliases `claude-code` → `claude`, `gemini-cli` → `gemini`, `opencode-ai` → `opencode`,
`aider-chat` → `aider`, and `npx`/`bunx`/`uvx` prefixes); the same detection is used by the palette,
Settings → Agents and the orchestrator.

## Planners

`orchestrator::catalog::all_planners()` is built once per Orion session with `OnceLock`, using the
Codex and OpenCode model lists read at that moment. A new Codex or OpenCode model only appears in
the planner picker after restarting Orion. The window shows only planners whose `binary` is
`Located::Ready`; for OpenCode per-model planners, the id must also be in `favorite_models`.

| Planner group | Id / choices | Command and behavior | Schema |
| --- | --- | --- | --- |
| Claude Code | `claude-opus`, `claude-sonnet`, `claude-haiku`, `claude-fable` (latest of each family) | `claude -p --model <alias> --output-format json --json-schema <schema> --tools Read,Glob,Grep --strict-mcp-config --disable-slash-commands --no-session-persistence`; prompt on stdin; plan read from `structured_output` | Enforced by `--json-schema` |
| Codex | `codex` (configured model) and one `codex-<slug>` per visible model in the cache | `codex exec --sandbox read-only -` (generic) or `codex exec -m <model> --sandbox read-only -`; prompt on stdin; plan parsed from text | In the instructions |
| OpenCode | `opencode` (configured model) and one `opencode-<slug>` per favorite model | `opencode run --agent plan` (generic) or `opencode run -m <model> --agent plan`; prompt on stdin; `plan` agent is read-only; plan parsed from text | In the instructions |
| Gemini CLI | `gemini` | `gemini --approval-mode plan -p Responde`; prompt on stdin; uses the account/model configured in Gemini | In the instructions |
| Qwen Code | `qwen` | Same arguments as Gemini (`qwen` is a fork of Gemini CLI) | In the instructions |
| Antigravity CLI | `antigravity` (configured model) and one `antigravity-<slug>` per model from `agy models` | `agy --mode plan --sandbox --settings '{"permissions":{"allow":["command(*)"]}}' [--model <model>] --output-format json --json-schema <schema>`; prompt on stdin; plan read from `structured_output` (falling back to `response`) | Enforced by `--json-schema` |

Claude and Antigravity make the CLI enforce the schema and return it in `structured_output`;
Gemini, Codex, Qwen and OpenCode receive the schema in the instructions and Orion parses the plan
from text. All of them use the account configured in their own CLI.

## Executors

The base catalog is always the three Claude executors from `orchestrator::catalog::CLAUDE`, with
commands `claude --model <alias> {prompt}`, where the alias is the family (`opus`, `sonnet`, `haiku`):

- `claude-opus` — design, architecture and difficult problems
- `claude-sonnet` — functions, fixes and tests
- `claude-haiku` — simple changes: renaming, formatting and documentation

(Claude Code's *planner* list also offers `claude-fable`, but it is not one of the three
built-in executors.)

Claude Code resolves each alias to the latest model of its family, so a new model is used without
updating Orion. The version shown ("Opus 5.6") comes from the newest `*-cc.json` in
`~/.claude/cache/model-catalog/` (or under `$CLAUDE_CONFIG_DIR`), an internal file of Claude Code:
without it Orion shows just "Opus", and what runs does not change. To pin an older version, add an
`[[executor]]` with `command = "claude --model claude-opus-5-5 {prompt}"`.

The versioned ids used up to Orion 1.4 (`claude-opus-5-5`, `claude-sonnet-5-5`, `claude-haiku-5-5`,
`claude-fable-5-2`) are converted when the settings and the saved planner and team are read, unless
one of your `[[executor]]` or `[[agent]]` executors has that id. Subtasks of a plan that was already
launched keep the model they were planned with.

When `auto_executors = true` (the default, also when reading an older config), the catalog adds the
providers that have an `executor` template, with id `agents::slug(name)`:

- `gemini-cli`, `antigravity-cli`, `qwen-code`, `copilot`, `cursor-agent` and `goose` use their
  `executor` template as written.
- `codex`: without a model list it is the generic `codex {prompt}`; with models from
  `~/.codex/models_cache.json` it becomes one executor per model, id `codex-<slug>` and command
  `codex -m <model> {prompt}`. Turning off `codex` in `disabled_executors` removes all of them;
  each model can also be disabled by its own id.
- `opencode`: without favorites it is the generic `opencode --prompt {prompt}`; with favorite
  models it becomes one executor per favorite, id `opencode-<slug>` and command
  `opencode -m <provider/model> --prompt {prompt}`. Turning off `opencode` removes all of them;
  each favorite model can also be disabled by its own id.

Claude Code is not added as a detected executor: its models (Opus, Sonnet and Haiku) are already in
the catalog, and a "Claude Code" with the default model would show up twice in the team. Aider, Kimi
CLI and Ollama have no executor template and are not added by `auto_executors`.

Then come `[[agent]]` profiles that have both `use_for` and `executor` (source `Profile`) and
explicit `[[executor]]` blocks (source `Executor`). A profile without both fields is only a palette
entry. The orchestrator always creates one worktree per subtask, regardless of the profile's
`worktree` field. `command` is used in the palette; `executor` receives the subtask's prompt.

The implicit profile id is `agents::slug(name)`: lowercase; Latin accents are folded to ASCII
(`á` → `a`, `ñ` → `n`, `ß` → `ss`), other non-ASCII characters become separators, ASCII letters and
digits are kept, runs of separators become one hyphen, and leading/trailing hyphens are removed. If
no letters or digits remain it uses `agent`. An explicit `id` is kept as written. For example,
`"Gemini CLI"` → `gemini-cli`, `"Agregar pie de página"` → `agregar-pie-de-pagina` and `"日本語"` →
`agent`.

For a given id, the winner is, in this order: **Claude < providers < profiles < executors**.
Within each layer the last definition wins. Replacements keep their position in the catalog and
never produce duplicate ids. `[[executor]]` keeps its `id`, `use_for` and `command` fields and its
previous behavior.

`orchestrator::catalog_with_sources(&settings)` returns each executor together with
`ExecutorSource::{Claude, Detected, Profile, Executor}`. The source reflects the winning
definition; `Detected` is the origin of the provider, and it does not guarantee that the CLI is
installed. `orchestrator::catalog(settings)` returns the same entries without that metadata.
`catalog::installed(catalog)` filters them to those whose program (the first word of `command`,
split on whitespace) is `Located::Ready`; `catalog::problem` and `catalog::unavailable` explain why a
missing one is not offered (not found or broken installation).

## Codex models

Codex stores the list of models its server provides in `models_cache.json` inside `~/.codex` (on
Windows `%USERPROFILE%\.codex`) or inside `$CODEX_HOME`. `cli_models::codex_models` reads it without
network access (cached for 30 seconds and refreshed on the next read) and keeps the entries with
`visibility = "list"` whose `slug` contains only ASCII letters, digits and `-._` (so it can be
written in a command without quoting). Entries are sorted by `priority`, with missing priority last;
the display `name` is `display_name` when non-empty, otherwise `slug`, and `about` is the trimmed
`description`. Without that cache, Codex is offered only with its configured model.

- **Planner:** besides "Codex" (the model in its `config.toml`), there is one per model, with id
  `codex-<slug>` and `codex exec -m <slug> --sandbox read-only -`. The planner list is built once
  when Orion opens; a new model appears after restarting.
- **Executors:** with the list, Codex joins the team with one executor per model instead of the
  generic `codex`, with id `codex-<slug>` and command `codex -m <slug> {prompt}`. In Settings →
  Agents, the Codex card has a switch per model, saved in `disabled_executors`; turning off `codex`
  leaves all of them out. The `-m` sets the model and wins over whichever one Codex has selected.

The generated id uses `cli_models::codex_executor_id`: split the slug on every non-ASCII-alphanumeric
character, join the non-empty parts with `-`, lowercase, and prefix `codex-`. Thus `gpt-6.2-sol`
becomes `codex-gpt-6-2-sol`.

## OpenCode models (and Ollama via OpenCode)

Orion reads OpenCode's models with `opencode models --verbose`, falling back to `opencode models`
if `--verbose` fails. Output is one `provider/model` line per model, optionally followed by an
indented JSON object whose `name` is used as the display name (if the JSON is absent or has no
`name`, the slug itself is shown). A line is accepted only if it has a non-empty provider and model
and the slug uses only ASCII letters, digits and `-._/:`; empty lines, invalid lines and duplicates
are ignored. Ollama models appear there when the `ollama` provider is configured in OpenCode. The
list is cached for 30 seconds (failures are cached too); the first call runs synchronously and later
refreshes run in a background thread.

Instead of the generic `opencode` executor, Orion offers one per **favorite** model:
`opencode -m <provider/model> --prompt {prompt}`, with id `opencode-<slug>` (the same split/join/
lowercase rule with the `opencode-` prefix, so `deepseek/deepseek-v4-pro` becomes
`opencode-deepseek-deepseek-v4-pro`). The `-m` sets the model and wins over whichever one OpenCode
has selected. OpenCode lists well over a hundred models, so favorites are picked in Settings →
Agents: all favorites are always shown, and typing a search shows up to 15 further matching models
(searching both display name and slug); stars are saved as `favorite_models` ids. Turning off
`opencode` turns off all of them. With no favorites, or if `opencode models` fails or lists nothing,
the generic executor remains.

Favorite models can also **plan**: Orion runs `opencode run -m <model> --agent plan` (the `plan`
agent is read-only) with the prompt on stdin, and reads the plan from the text as it does with
Gemini or Qwen (it does not enforce the schema). The generic `opencode` planner (configured model)
is always offered when OpenCode is installed; favorite models add one planner each. An Ollama model
without tool-calling may fail when reading the repo.

A single profile can serve both to open a tab and to run subtasks:

```toml
[[agent]]
name = "OpenCode DeepSeek"
command = "opencode -m deepseek/deepseek-v4-pro"
worktree = true
use_for = "coding with the DeepSeek model configured in OpenCode"
executor = "opencode -m deepseek/deepseek-v4-pro --prompt {prompt}"
# id = "deepseek" # optional; default: opencode-deepseek
```

The model in the example must exist in the client's configuration. `command` is used in the
palette; `executor` receives the subtask's prompt. To enter the catalog, a profile needs both
`use_for` and `executor`.

## Local Ollama models

`local_models::ollama_models` runs `ollama list`, keeps the first column of each non-empty line
after the header, and caches the result (and failures) for 30 seconds. It does not check the
model's capabilities; it respects whatever server is configured in Ollama, so listing does not
guarantee the model runs locally.

Settings → Agents has a **Local Ollama models** section when that list is non-empty, with one
**Add as executor** button per model. `local_models::executors_for` builds the explicit
`[[executor]]` entry only when OpenCode is installed and the model name is non-empty and contains
only ASCII letters, digits and `-._/:`. The id is `ollama-<slug>` (lowercase, non-alphanumeric runs
joined with hyphens, keeping no tag punctuation; `qwen2.5-coder:7b` → `ollama-qwen2-5-coder-7b`) and
the command is:

```toml
[[executor]]
id = "ollama-<slug>"
use_for = "local, gratis, sin red; tareas simples (con modelo descargado y servidor local)"
command = "opencode -m ollama/<model> --prompt {prompt}"
```

Aider is deliberately not used (`have_aider` is reserved and ignored): `--message` and
`--message-file` disable its chat mode, and `--load` requires a command file that this API does not
create. The Ollama provider itself has no executor because `ollama launch` only opens its
integration picker. Ollama does not fix a model for the user; DeepSeek can be used through the
configuration of OpenCode, Aider or other clients. No `deepseek` binary is assumed.

## Configuration and precedence

`auto_executors = true` is the default, also when reading an older config. With `false`, the
automatic providers are skipped; the three Claude models, the profiles and the explicit
`[[executor]]` blocks remain. `disabled_executors` filters only the detected provider layer by id
(including per-model ids), and `favorite_models` selects the OpenCode model ids that enter the
catalog and the planner picker.
