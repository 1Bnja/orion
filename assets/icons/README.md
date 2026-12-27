Tabler Icons (https://tabler.io/icons), MIT License.

Outline icons, stored as white 48×48 PNGs so Orion can tint them with the theme color.
`src/app/chrome.rs` embeds the PNGs with `include_bytes!` in `Icon::png` and loads them as textures
tinted with the current theme color. Some PNGs keep their source SVG next to them for reference.

`sitemap`, `robot` and `sparkles` are Tabler's; `graph-nodes` is drawn for Orion with the same rules
(24×24, stroke width 2, rounded ends). They were converted to PNG with `resvg` at 48×48, in white.

`rows-2` is `columns-2` turned 90°, and `clipboard` is redrawn from Tabler's path.
