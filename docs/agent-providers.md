# Agentes y ejecutores

`src/agents.rs::PROVIDERS` es un slice: agregar un CLI requiere un bloque `Provider`.
`binary` sirve para detectarlo y `command` abre su sesión desde la paleta.
`install` contiene una URL oficial de instalación; Orion no instala agentes automáticamente.
`executor` solo se define si existe una forma verificada de enviar el prompt inicial y
mantener una sesión interactiva. `use_for` describe su utilidad al planificador.

El catálogo incluye los providers con plantilla y filtra los binarios disponibles antes
de planificar, con la misma detección de instalaciones rotas que la paleta. La presencia
del binario no comprueba credenciales, modelos ni la configuración propia del CLI.
Para planificar sirve cualquiera de estos CLIs instalados; la ventana muestra solo los que encuentra:
Claude Code (`claude -p` con `--json-schema`), Gemini CLI (`gemini --approval-mode plan -p`),
Codex (`codex exec --sandbox read-only -`), Qwen Code (como Gemini) y Antigravity
(`agy --mode plan -p` con `--json-schema`, el prompt como argumento). Gemini, Codex y Qwen reciben
el esquema en las instrucciones y usan la cuenta configurada en su propio CLI.

## Modelos de Codex

Codex guarda la lista de modelos que le da su servidor en `~/.codex/models_cache.json`
(o en `$CODEX_HOME`). `cli_models::codex_models` la lee sin red, se queda con los de
`visibility = "list"` ordenados por `priority` y descarta los nombres que no se podrían poner
en una shell sin comillas. Sin esa caché, Codex se ofrece solo con su modelo configurado.

- **Planificador:** además de «Codex» (el modelo de su `config.toml`), hay uno por modelo, con
  id `codex-<modelo>` y `codex exec -m <modelo> --sandbox read-only -`. La lista se arma una
  vez al abrir Orion; un modelo nuevo aparece al reiniciar.
- **Ejecutores:** con la lista, Codex entra al equipo con un ejecutor por modelo
  (`codex-<modelo>`, `codex -m <modelo> {prompt}`) en vez del genérico `codex`. En
  Configuración → Agentes, la tarjeta de Codex tiene un interruptor por modelo, que se guarda en
  `disabled_executors`; apagar `codex` los deja fuera a todos.

Claude Code tampoco entra como agente detectado: sus modelos (Opus, Sonnet y Haiku) ya están en
el catálogo, y un «Claude Code» con el modelo por defecto aparecería repetido en el equipo.

## Referencias de los comandos

Revisadas el 26 de noviembre de 2026. Son comprobaciones documentales: los tests de Orion
no ejecutan consultas reales a estos servicios.

| CLI | Plantilla del ejecutor | Documentación oficial |
| --- | --- | --- |
| Claude Code | `claude {prompt}` | [Referencia CLI](https://code.claude.com/docs/en/cli-reference) |
| Gemini CLI | `gemini --prompt-interactive {prompt}` | [Configuración](https://geminicli.com/docs/reference/configuration/) |
| Antigravity CLI | `agy -i {prompt}` | [Referencia CLI](https://antigravity.google/docs/cli/reference/) |
| Codex | `codex {prompt}` | [Referencia CLI](https://developers.openai.com/codex/cli/reference) |
| OpenCode | `opencode --prompt {prompt}` | [Referencia CLI V1, TUI](https://opencode.ai/v1/docs/cli/) |
| Qwen Code | `qwen --prompt-interactive {prompt}` | [Argumentos CLI](https://github.com/QwenLM/qwen-code/blob/main/docs/users/configuration/settings.md) |
| Copilot | `copilot -i {prompt}` | [Referencia CLI](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference) |
| Cursor Agent | `cursor-agent {prompt}` | [Sesión interactiva con prompt inicial](https://cursor.com/docs/cli/overview), [instalación](https://cursor.com/docs/cli/installation) |
| Goose | `goose run --interactive --text {prompt}` | [Tareas y continuación interactiva](https://github.com/aaif-goose/goose/blob/main/documentation/docs/guides/running-tasks.md) |
| Aider | Sin ejecutor: `--message` termina después de responder | [Opciones](https://aider.chat/docs/config/options.html) |
| Kimi CLI | Sin ejecutor: `--prompt` termina después de responder | [Referencia CLI](https://moonshotai.github.io/kimi-cli/en/reference/kimi-command.html) |
| Ollama | Sin ejecutor: `ollama launch` abre el selector de integraciones | [Referencia CLI](https://docs.ollama.com/cli) |

Ollama no fija un modelo para el usuario. DeepSeek puede usarse mediante la configuración
de OpenCode, Aider u otros clientes; no se presupone un binario `deepseek`.

## Configuración y precedencia

`auto_executors = true` es el valor predeterminado, también al leer un config anterior.
Con `false` se omiten los providers automáticos; siguen los tres modelos de Claude,
los perfiles y los bloques `[[executor]]` explícitos.

### Modelos de OpenCode (y de Ollama vía OpenCode)

Orion lee los modelos de OpenCode con `opencode models` (una línea `provider/modelo`; los de
Ollama aparecen ahí cuando el provider `ollama` está configurado) y, en vez del ejecutor
genérico `opencode`, ofrece uno por modelo: `opencode -m <provider/modelo> --prompt {prompt}`,
con id `opencode-<modelo>`. El `-m` fija el modelo y gana sobre el que OpenCode tenga
seleccionado. En Configuración → Agentes cada modelo se apaga por separado; apagar `opencode`
los apaga todos. Si `opencode models` falla o no lista nada, queda el genérico.

Los mismos modelos pueden **planificar**: Orion corre `opencode run -m <modelo> --agent plan`
(el agente `plan` es de solo lectura) con el prompt por stdin, y lee el plan del texto como con
Gemini o Qwen (no hace cumplir el esquema). Un modelo de Ollama sin tool-calling puede fallar al
leer el repo.

Un solo perfil puede servir para abrir una pestaña y ejecutar subtareas:

```toml
[[agent]]
name = "OpenCode DeepSeek"
command = "opencode -m deepseek/deepseek-v4-pro"
worktree = true
use_for = "programar con el modelo DeepSeek configurado en OpenCode"
executor = "opencode -m deepseek/deepseek-v4-pro --prompt {prompt}"
# id = "deepseek" # opcional; por defecto: opencode-deepseek
```

El modelo del ejemplo debe existir en la configuración del cliente. `command` se usa
en la paleta; `executor` recibe el prompt de la subtarea. El orquestador crea siempre
un worktree por subtarea, independientemente de `worktree` del perfil.
Para entrar al catálogo, un perfil necesita tanto `use_for` como `executor`.

El id implícito es `agents::slug(name)`: minúsculas, letras y números Unicode,
separadores convertidos a un guion, sin guiones iniciales o finales. Si no quedan
letras ni números, usa `agent`. Un `id` explícito se conserva tal cual.

Para un mismo id gana, en este orden: **Claude < providers < perfiles < executors**.
Dentro de cada capa gana la última definición. Los reemplazos mantienen su posición
en el catálogo y nunca producen ids duplicados. `[[executor]]` conserva sus campos
`id`, `use_for` y `command` y su comportamiento anterior.

`orchestrator::catalog_with_sources(&settings)` devuelve cada ejecutor junto con
`ExecutorSource::{Claude, Detected, Profile, Executor}`. La procedencia refleja la
definición ganadora; `Detected` es el origen del provider, y no garantiza que esté
instalado. `catalog` devuelve las mismas entradas sin esa metadata.
