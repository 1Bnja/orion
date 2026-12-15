Agent logos. The ones for Claude Code, Codex, Gemini CLI, OpenCode, Aider and the generic
terminal are drawn for Orion (MIT, like the rest of the repo): simple shapes that only evoke each
tool, none of them the official artwork. The rest are each brand's own logo (see below). Names and
brands belong to their owners.

Each SVG is white on a 24×24 viewBox, so Orion can tint it with the theme color. Orion rasterizes
them itself (`src/logo.rs`), which only reads a single `<path>` with space-separated absolute
`M`, `L` and `Z` commands (nonzero fill: a hole goes in the opposite direction).

## Brand logos

Ollama, Qwen Code, Copilot, Cursor Agent, Goose, Kimi CLI and Antigravity CLI use their brand's logo, not a drawing
of ours. They are trademarks of their owners, are not covered by the repo's MIT license, and Orion
shows them only so that you can recognize which agent is running in each tab.

| Logo | Source |
|---|---|
| `ollama.svg` | [LobeHub Icons](https://lobehub.com/icons/ollama) (`@lobehub/icons-static-svg` 1.106.0) |
| `cursor.svg` | [LobeHub Icons](https://lobehub.com/icons/cursor) (`@lobehub/icons-static-svg` 1.106.0) |
| `kimi.svg` | [LobeHub Icons](https://lobehub.com/icons/kimi) (`@lobehub/icons-static-svg` 1.106.0) |
| `antigravity.svg` | [LobeHub Icons](https://lobehub.com/icons/antigravity) (`@lobehub/icons-static-svg` 1.106.0) |
| `qwen.svg` | [UXWing](https://uxwing.com/qwen-ai-icon/) |
| `copilot.svg` | [UXWing](https://uxwing.com/github-copilot-icon/) |
| `goose.svg` | [devicons.io](https://devicons.io/icons/goose/) (only the goose, without the text) |

They come with curves, arcs and the "evenodd" rule, which Orion does not read. They were converted
to its format with `python3 scripts/logo-svg.py ORIGINAL.svg assets/agents/NAME.svg` (`--paths 0`
to keep only the drawing, as in the Goose one). To add another, do the same.
