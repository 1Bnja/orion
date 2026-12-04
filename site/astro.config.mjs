// La landing de Orion. Se publica en GitHub Pages (https://1bnja.github.io/orion/), por eso el
// `base`: con dominio propio, `site` pasa a ser ese dominio y `base` se borra.
import { defineConfig } from "astro/config";

export default defineConfig({
  site: "https://1bnja.github.io",
  base: "/orion",
});
