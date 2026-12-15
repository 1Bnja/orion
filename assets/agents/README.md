Agent logos. The ones for Claude Code, Codex, Gemini CLI, OpenCode, Aider and the generic
terminal are drawn for Orion (MIT, like the rest of the repo): simple shapes that only evoke each
tool, none of them the official artwork. The rest are each brand's own logo (see below). Names and
brands belong to their owners.

`src/logo.rs` embeds each SVG at compile time with `include_str!("../assets/agents/<file>.svg")`:

| `Logo` variant | File |
|---|---|
| `Claude` | `claude-code.svg` |
| `Gemini` | `gemini.svg` |
| `Codex` | `codex.svg` |
| `OpenCode` | `opencode.svg` |
| `Aider` | `aider.svg` |
| `Qwen` | `qwen.svg` |
| `Copilot` | `copilot.svg` |
| `Cursor` | `cursor.svg` |
| `Goose` | `goose.svg` |
| `Kimi` | `kimi.svg` |
| `Ollama` | `ollama.svg` |
| `Antigravity` | `antigravity.svg` |
| `Generic` | `generic.svg` |

Each SVG is white on a 24×24 viewBox, so Orion can tint it with the theme color. Orion rasterizes
them itself (`src/logo.rs::Logo::coverage`), sampling each pixel 4×4 times and tinting the result
when it draws. The reader only reads the first `d="…"` path: it expects a single `<path>` with
space-separated absolute `M`, `L` and `Z` commands, numbers in 0–24, and nonzero fill (a hole goes
in the opposite direction). A test checks every SVG has at least three points per contour, stays
inside the 24×24 box, leaves the top-left corner empty and produces a distinct image per logo.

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

## `scripts/logo-svg.py`

The script uses only the Python standard library. It reads one SVG and writes the format above:

- flattens curves (`C`, `S`, `Q`, `T`) and arcs (`A`) into 10 straight segments per curve (or more
  for large arcs), supports relative commands (`m`, `l`, `h`, `v`, `c`, `s`, `q`, `t`, `a`, `z`) and
  `H`/`V` shortcuts;
- converts the `evenodd` fill rule to `nonzero` by orienting each contour according to how many
  other contours contain it (outer contours clockwise, holes counterclockwise in screen
  coordinates), so holes stay empty;
- fits and centers the drawing in the 24×24 viewBox with a 1-unit margin, without deforming it;
- removes points closer than 0.02 units to the previous point from the flattened curves;
- writes one `<path fill="#fff" d="…">` with absolute `M`, `L` and `Z` commands.

`--paths 0` (or a comma-separated list like `--paths 0,2`) selects which `<path>` elements of the
original SVG to keep, by zero-based index; this is how the drawing is separated from the text in a
logo that includes the name. The resulting SVG is centered and formatted as
`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="#fff" d="…"/></svg>`.
