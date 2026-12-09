# Agents and executors

`src/agents.rs::PROVIDERS` is a slice: adding a CLI requires a `Provider` block.
`binary` is used to detect it and `command` opens its session from the palette.
`install` holds an official installation URL; Orion does not install agents automatically.
`executor` is only defined if there is a verified way to send the initial prompt and keep an
interactive session. `use_for` describes its usefulness to the planner.

The catalog includes the providers with a template and filters out the binaries that are
available before planning, with the same detection of broken installations as the palette. The
presence of the binary does not check credentials, models or the CLI's own configuration. Any of
these installed CLIs can be used for planning; the window shows only the ones it finds: Claude Code
(`claude -p` with `--json-schema`), Gemini CLI (`gemini --approval-mode plan -p`), Codex
(`codex exec --sandbox read-only -`), Qwen Code (like Gemini) and Antigravity (`agy --mode plan -p`
with `--json-schema`, the prompt as an argument). Gemini, Codex and Qwen receive the schema in the
instructions and use the account configured in their own CLI.

## Codex models

Codex stores the list of models its server provides in `~/.codex/models_cache.json` (or in
`$CODEX_HOME`). `cli_models::codex_models` reads it without network access, keeps the ones with
`visibility = "list"` sorted by `priority`, and discards names that could not be written in an
unquoted shell. Without that cache, Codex is offered only with its configured model.

- **Planner:** besides "Codex" (the model in its `config.toml`), there is one per model, with id
  `codex-<model>` and `codex exec -m <model> --sandbox read-only -`. The list is built once when
  Orion opens; a new model appears after restarting.
- **Executors:** with the list, Codex joins the team with one executor per model
  (`codex-<model>`, `codex -m <model> {prompt}`) instead of the generic `codex`. In Settings →
  Agents, the Codex card has a switch per model, saved in `disabled_executors`; turning off `codex`
  leaves all of them out.

Claude Code does not appear as a detected agent either: its models (Opus, Sonnet and Haiku) are
already in the catalog, and a "Claude Code" with the default model would show up twice in the team.

## Command references

Reviewed on 26 November 2026. These are documentary checks: Orion's tests do not run real queries
against these services.

| CLI | Executor template | Official documentation |
| --- | --- | --- |
| Claude Code | `claude {prompt}` | [CLI reference](https://code.claude.com/docs/en/cli-reference) |
| Gemini CLI | `gemini --prompt-interactive {prompt}` | [Configuration](https://geminicli.com/docs/reference/configuration/) |
| Antigravity CLI | `agy -i {prompt}` | [CLI reference](https://antigravity.google/docs/cli/reference/) |
| Codex | `codex {prompt}` | [CLI reference](https://developers.openai.com/codex/cli/reference) |
| OpenCode | `opencode --prompt {prompt}` | [CLI reference V1, TUI](https://opencode.ai/v1/docs/cli/) |
| Qwen Code | `qwen --prompt-interactive {prompt}` | [CLI arguments](https://github.com/QwenLM/qwen-code/blob/main/docs/users/configuration/settings.md) |
| Copilot | `copilot -i {prompt}` | [CLI reference](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference) |
| Cursor Agent | `cursor-agent {prompt}` | [Interactive session with initial prompt](https://cursor.com/docs/cli/overview), [installation](https://cursor.com/docs/cli/installation) |
| Goose | `goose run --interactive --text {prompt}` | [Running tasks and interactive continuation](https://github.com/aaif-goose/goose/blob/main/documentation/docs/guides/running-tasks.md) |
| Aider | No executor: `--message` exits after answering | [Options](https://aider.chat/docs/config/options.html) |
| Kimi CLI | No executor: `--prompt` exits after answering | [CLI reference](https://moonshotai.github.io/kimi-cli/en/reference/kimi-command.html) |
| Ollama | No executor: `ollama launch` opens the integration picker | [CLI reference](https://docs.ollama.com/cli) |

Ollama does not fix a model for the user. DeepSeek can be used through the configuration of
OpenCode, Aider or other clients; no `deepseek` binary is assumed.

## Resuming sessions

Each provider has two optional templates, `launch_with_id` and `resume` (`[[agent]]` takes the same
keys). `launch_with_id` starts the agent with a session id that Orion chooses, so the id is known
later. `resume` with `{id}` resumes that exact session; without `{id}`, it resumes the most recent
session in the folder; if it is missing, the agent cannot be resumed and starts from scratch.

| CLI | Launch with id | Resume |
| --- | --- | --- |
| Claude Code | `claude --session-id {id}` | exact session: `claude --resume {id}` |
| Gemini CLI | `gemini --session-id {id}` | most recent: `gemini --resume latest` (takes no id) |
| Antigravity CLI | not supported | most recent: `agy --continue` |
| Codex | not supported | most recent: `codex resume --last` |
| OpenCode | not supported | most recent: `opencode --continue` |
| Aider | not supported | restores the repo's chat history: `aider --restore-chat-history` |
| Qwen Code | not supported | most recent: `qwen --continue` |
| Copilot | not supported | most recent: `copilot --continue` |
| Cursor Agent | not supported | most recent: `cursor-agent --continue` |
| Goose | not supported | most recent used: `goose session --resume` |
| Kimi CLI | not supported | not resumable |
| Ollama | not supported | not resumable |

Claude Code is the only CLI where Orion can resume an exact session: it is the only one whose
launch id is confirmed and that takes the id back on resume. The templates for CLIs that are not
installed on the machine where they were written come from their documentation, not from `--help`;
the `ponytail:` comments in [`src/agents.rs`](../src/agents.rs) say which ones.

## Configuration and precedence

`auto_executors = true` is the default, also when reading an older config. With `false`, the
automatic providers are skipped; the three Claude models, the profiles and the explicit
`[[executor]]` blocks remain.

### OpenCode models (and Ollama via OpenCode)

Orion reads OpenCode's models with `opencode models` (one `provider/model` line each; Ollama models
appear there when the `ollama` provider is configured) and, instead of the generic `opencode`
executor, offers one per model: `opencode -m <provider/model> --prompt {prompt}`, with id
`opencode-<model>`. The `-m` sets the model and wins over whichever one OpenCode has selected. In
Settings → Agents each model can be turned off separately; turning off `opencode` turns off all of
them. If `opencode models` fails or lists nothing, the generic executor remains.

The same models can **plan**: Orion runs `opencode run -m <model> --agent plan` (the `plan` agent is
read-only) with the prompt on stdin, and reads the plan from the text as it does with Gemini or Qwen
(it does not enforce the schema). An Ollama model without tool-calling may fail when reading the repo.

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
palette; `executor` receives the subtask's prompt. The orchestrator always creates one worktree per
subtask, regardless of the profile's `worktree`. To enter the catalog, a profile needs both
`use_for` and `executor`.

The implicit id is `agents::slug(name)`: lowercase, Unicode letters and digits, separators
converted to a hyphen, with no leading or trailing hyphens. If no letters or digits remain, it uses
`agent`. An explicit `id` is kept as written.

For a given id, the winner is, in this order: **Claude < providers < profiles < executors**.
Within each layer the last definition wins. Replacements keep their position in the catalog and
never produce duplicate ids. `[[executor]]` keeps its `id`, `use_for` and `command` fields and its
previous behavior.

`orchestrator::catalog_with_sources(&settings)` returns each executor together with
`ExecutorSource::{Claude, Detected, Profile, Executor}`. The source reflects the winning definition;
`Detected` is the origin of the provider, and it does not guarantee that the CLI is installed.
`catalog` returns the same entries without that metadata.
