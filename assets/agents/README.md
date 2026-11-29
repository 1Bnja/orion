Agent logos. The ones for Claude Code, Codex, Gemini CLI, OpenCode, Aider and the generic
terminal are drawn for Orion (MIT, like the rest of the repo): simple shapes that only evoke each
tool, none of them the official artwork. The rest are each brand's own logo (see below). Names and
brands belong to their owners.

Each SVG is white on a 24×24 viewBox, so Orion can tint it with the theme color. Orion rasterizes
them itself (`src/logo.rs`), which only reads a single `<path>` with space-separated absolute
`M`, `L` and `Z` commands (nonzero fill: a hole goes in the opposite direction).

## Logos de cada marca

Ollama, Qwen Code, Copilot, Cursor Agent, Goose y Kimi CLI usan el logo de su marca, no un dibujo
nuestro. Son marcas de sus dueños, no entran en la licencia MIT del repo y Orion los muestra solo
para que se reconozca qué agente corre en cada pestaña.

| Logo | De dónde salió |
|---|---|
| `ollama.svg` | [LobeHub Icons](https://lobehub.com/icons/ollama) (`@lobehub/icons-static-svg` 1.106.0) |
| `cursor.svg` | [LobeHub Icons](https://lobehub.com/icons/cursor) (`@lobehub/icons-static-svg` 1.106.0) |
| `kimi.svg` | [LobeHub Icons](https://lobehub.com/icons/kimi) (`@lobehub/icons-static-svg` 1.106.0) |
| `qwen.svg` | [UXWing](https://uxwing.com/qwen-ai-icon/) |
| `copilot.svg` | [UXWing](https://uxwing.com/github-copilot-icon/) |
| `goose.svg` | [devicons.io](https://devicons.io/icons/goose/) (solo el ganso, sin el texto) |

Vienen con curvas, arcos y la regla "evenodd", que Orion no lee: se pasaron a su formato con
`python3 scripts/logo-svg.py ORIGINAL.svg assets/agents/NOMBRE.svg` (`--paths 0` para quedarse
solo con el dibujo, como en el de Goose). Para agregar otro, lo mismo.
