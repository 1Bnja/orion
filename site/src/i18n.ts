// Los textos de la landing en cada idioma. El inglés es el principal (va en /), el español en /es/.
// Los que llevan <code> o <kbd> son HTML y se pintan con set:html: son nuestros, no del usuario.
// Para sumar un idioma: otra entrada acá, una página en src/pages/<código>/ y el código en
// astro.config.mjs.

export const languages = { en: "English", es: "Español" } as const;
export type Lang = keyof typeof languages;

export const t = {
  en: {
    title: "Orion — a terminal for working with coding agents",
    description:
      "A simple, fast and quiet terminal for Windows, macOS and Linux. Every command in its own block, and several coding agents working in parallel, each on its own branch.",
    ogDescription: "A terminal for working with coding agents.",
    logoAlt: "Orion's icon: a winking cat face",
    navAgents: "Agents",
    navDownload: "Download",
    idAgents: "agents",
    idDownload: "download",
    h1: "A terminal for working with coding agents.",
    lead: "Simple, fast and quiet. Use your usual shell; Orion puts every command in its own block and lets several coding agents work in parallel, each on its own branch.",
    download: "Download Orion",
    downloadFor: "Download for",
    viewCode: "View the code",
    meta: "Windows, macOS and Linux · MIT",
    termPath: "~/projects/api",
    askAssistant: "Ask the assistant",
    blocksH: "Every command, in its own block.",
    blocksP:
      "The command, its output, how long it took and how it ended, in plain sight. Errors stand out in red; copy a block with one click and jump between them with <kbd>Ctrl</kbd>+<kbd>↑</kbd>. <kbd>Ctrl</kbd>+click opens links in your browser and paths like <code>src/app.rs:42</code> in your editor, at that line.",
    facts: [
      "<strong>Native.</strong> Written in Rust, drawn on the GPU: DirectX 12 on Windows, Metal on macOS.",
      "<strong>Your shell.</strong> PowerShell, cmd, WSL, zsh, bash or fish.",
      "<strong>Nothing to install.</strong> A single binary that updates itself.",
    ],
    agentsH: "Several agents, no collisions.",
    agentsP: [
      "Describe a task and the orchestrator splits it into subtasks, picks a model for each one and opens one agent per subtask, each in its own <code>git worktree</code> and branch. Review the plan before launching it and follow what each agent is doing while it works.",
      "Works with Claude Code, Codex, Gemini CLI, OpenCode, Aider or any CLI you add. When an agent finishes or asks for permission, its tab lets you know.",
    ],
    plan: "Plan · 3 subtasks",
    tasks: ["Export endpoint", "Exporter tests", "Document the API"],
    cards: [
      ["Git graph", "Branches and commits as a graph, with fetch, pull, push, stashes and commits by hunk without leaving the terminal."],
      ["Review changes", "What each agent did on its branch, and from there merge it or throw it away."],
      ["Assistant", "When a command fails, <kbd>⌘I</kbd> asks a local Ollama model, or any compatible API, why."],
      ["Usage", "Tokens and cost per agent, with daily budgets. Read from disk, without calling any API."],
      ["A shared map", "<code>AGENTS.md</code>: the repo's structure and the house rules, which every agent reads first."],
      ["Looks like your system", "Mica or acrylic on Windows 11, vibrancy on macOS, seven themes and any font."],
    ],
    downloadH: "Download",
    latest: "The latest version.",
    free: "Free and open source.",
    platforms: { windows: "Windows 11 · x64 · portable", macos: "macOS 11+ · Apple Silicon and Intel", linux: "x86_64 · X11 and Wayland" },
    checksums: "Every file comes with its SHA256. Install steps and older versions on",
    footer: "Orion is named after a cat.",
  },
  es: {
    title: "Orion — una terminal para trabajar con agentes",
    description:
      "Una terminal simple, rápida y tranquila para Windows, macOS y Linux. Cada comando en su bloque, y varios agentes de código trabajando en paralelo, cada uno en su rama.",
    ogDescription: "Una terminal para trabajar con agentes.",
    logoAlt: "El ícono de Orion: la cara de un gato que guiña",
    navAgents: "Agentes",
    navDownload: "Descargar",
    idAgents: "agentes",
    idDownload: "descargar",
    h1: "Una terminal para trabajar con agentes.",
    lead: "Simple, rápida y tranquila. Usas tu shell de siempre; Orion ordena cada comando en su bloque y deja que varios agentes de código trabajen en paralelo, cada uno en su rama.",
    download: "Descargar Orion",
    downloadFor: "Descargar para",
    viewCode: "Ver el código",
    meta: "Windows, macOS y Linux · MIT",
    termPath: "~/proyectos/api",
    askAssistant: "Preguntar al asistente",
    blocksH: "Cada comando, en su bloque.",
    blocksP:
      "El comando, su salida, cuánto tardó y cómo terminó, a la vista. Un error resalta en rojo; copias un bloque con un clic y saltas entre ellos con <kbd>Ctrl</kbd>+<kbd>↑</kbd>. <kbd>Ctrl</kbd>+clic abre links en el navegador y rutas como <code>src/app.rs:42</code> en tu editor, en esa línea.",
    facts: [
      "<strong>Nativa.</strong> Escrita en Rust, dibujada con la GPU: DirectX 12 en Windows, Metal en macOS.",
      "<strong>Tu shell.</strong> PowerShell, cmd, WSL, zsh, bash o fish.",
      "<strong>Sin instalar nada.</strong> Un solo binario, y se actualiza sola.",
    ],
    agentsH: "Varios agentes, sin pisarse.",
    agentsP: [
      "Describe una tarea y el orquestador la divide en subtareas, elige un modelo para cada una y abre un agente por subtarea, cada uno en su <code>git worktree</code> y su rama. Revisas el plan antes de lanzarlo y ves en qué anda cada agente mientras trabaja.",
      "Funciona con Claude Code, Codex, Gemini CLI, OpenCode, Aider o cualquier CLI que agregues. Cuando un agente termina o pide permiso, su pestaña te avisa.",
    ],
    plan: "Plan · 3 subtareas",
    tasks: ["Endpoint de exportación", "Tests del exportador", "Documentar la API"],
    cards: [
      ["Grafo de git", "Ramas y commits en un grafo, con fetch, pull, push, stashes y commits por hunk sin salir de la terminal."],
      ["Ver cambios", "Lo que hizo cada agente en su rama, y desde ahí fusionarlo o descartarlo."],
      ["Asistente", "Cuando un comando falla, <kbd>⌘I</kbd> pregunta por qué a un modelo local con Ollama o a cualquier API compatible."],
      ["Consumo", "Tokens y costo de cada agente, con topes diarios. Se leen del disco, sin llamar a ninguna API."],
      ["Un mapa compartido", "<code>AGENTS.md</code>: la estructura del repo y las reglas de la casa, que todos los agentes leen primero."],
      ["Se ve como tu sistema", "Mica o acrílico en Windows 11, vibrancy en macOS, siete temas y cualquier fuente."],
    ],
    downloadH: "Descargar",
    latest: "La última versión.",
    free: "Gratis y de código abierto.",
    platforms: { windows: "Windows 11 · x64 · portable", macos: "macOS 11+ · Apple Silicon e Intel", linux: "x86_64 · X11 y Wayland" },
    checksums: "Cada archivo trae su SHA256. Instrucciones y versiones anteriores en",
    footer: "Orion se llama así por un gato.",
  },
} satisfies Record<Lang, unknown>;
