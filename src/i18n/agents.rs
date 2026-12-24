//! Traducciones de la zona `agents`. Cómo se usa: ver `i18n`.

pub(crate) static TABLE: &[(&str, [&str; 4])] = &[
    (
        "esperando",
        ["waiting", "aguardando", "en attente", "wartet"],
    ),
    (
        "trabajando",
        ["working", "trabalhando", "en cours", "läuft"],
    ),
    (
        "por revisar",
        ["to review", "para revisar", "à relire", "zu prüfen"],
    ),
    (
        "bloqueada: {why}",
        [
            "blocked: {why}",
            "bloqueada: {why}",
            "bloquée : {why}",
            "blockiert: {why}",
        ],
    ),
    (
        "comprobando",
        ["checking", "verificando", "en vérification", "wird geprüft"],
    ),
    (
        "no pasó la comprobación:\n{output}",
        [
            "failed the check:\n{output}",
            "não passou na verificação:\n{output}",
            "n'a pas réussi la vérification :\n{output}",
            "hat die Prüfung nicht bestanden:\n{output}",
        ],
    ),
    ("lista", ["done", "pronta", "prête", "fertig"]),
    ("en pausa", ["paused", "pausado", "en pause", "pausiert"]),
    (
        "en curso",
        ["in progress", "em andamento", "en cours", "läuft"],
    ),
    (
        "planificando",
        ["planning", "planejando", "en planification", "wird geplant"],
    ),
    ("falló", ["failed", "falhou", "échoué", "fehlgeschlagen"]),
    (
        "{n} integradas en {branch}, que quedó activa. Falta correr la comprobación, hacer push y abrir el PR; después, «Limpiar».",
        [
            "{n} integrated into {branch}, which is now active. Still to do: run the check, push and open the PR; then «Clean».",
            "{n} integradas em {branch}, que ficou ativa. Falta rodar a verificação, fazer push e abrir o PR; depois, «Limpar».",
            "{n} intégrées dans {branch}, qui est maintenant active. Reste à lancer la vérification, pousser et ouvrir la PR ; ensuite, «Nettoyer».",
            "{n} in {branch} integriert, das jetzt aktiv ist. Als Nächstes die Prüfung laufen lassen, pushen und den PR öffnen; danach «Aufräumen».",
        ],
    ),
    (
        "No pude integrar: {e}",
        [
            "Couldn't integrate: {e}",
            "Não consegui integrar: {e}",
            "Impossible d'intégrer : {e}",
            "Konnte nicht integrieren: {e}",
        ],
    ),
    (
        "{n} proyecto(s) de orchestrate.json son de otra versión de Orion: se conservan sin abrirlos",
        [
            "{n} project(s) in orchestrate.json come from another version of Orion: they are kept without being opened",
            "{n} projeto(s) do orchestrate.json são de outra versão do Orion: são mantidos sem abrir",
            "{n} projet(s) de orchestrate.json viennent d'une autre version d'Orion : ils sont conservés sans être ouverts",
            "{n} Projekt(e) in orchestrate.json stammen von einer anderen Orion-Version: sie bleiben ungeöffnet erhalten",
        ],
    ),
    (
        "No pude leer orchestrate.json: quedó una copia en {copia}",
        [
            "Couldn't read orchestrate.json: a copy was kept in {copia}",
            "Não consegui ler o orchestrate.json: ficou uma cópia em {copia}",
            "Impossible de lire orchestrate.json : une copie a été gardée dans {copia}",
            "orchestrate.json konnte nicht gelesen werden: eine Kopie liegt in {copia}",
        ],
    ),
    (
        "No pude leer orchestrate.json: los planes guardados se perdieron",
        [
            "Couldn't read orchestrate.json: the saved plans were lost",
            "Não consegui ler o orchestrate.json: os planos salvos se perderam",
            "Impossible de lire orchestrate.json : les plans enregistrés ont été perdus",
            "orchestrate.json konnte nicht gelesen werden: die gespeicherten Pläne sind verloren",
        ],
    ),
    (
        "«{title}» ya hizo commit en su rama",
        [
            "«{title}» already committed on its branch",
            "«{title}» já fez commit no seu branch",
            "«{title}» a déjà fait un commit sur sa branche",
            "«{title}» hat auf seinem Branch bereits committet",
        ],
    ),
    (
        "«{title}» no pasó la comprobación",
        [
            "«{title}» failed the check",
            "«{title}» não passou na verificação",
            "«{title}» n'a pas réussi la vérification",
            "«{title}» hat die Prüfung nicht bestanden",
        ],
    ),
    (
        "se perdió la comprobación; reintenta",
        [
            "the check was lost; try again",
            "a verificação se perdeu; tente de novo",
            "la vérification a été perdue ; réessayez",
            "die Prüfung ging verloren; erneut versuchen",
        ],
    ),
    (
        "abre el orquestador desde una pestaña de PowerShell o zsh dentro del repo",
        [
            "open the orchestrator from a PowerShell or zsh tab inside the repo",
            "abra o orquestrador a partir de uma aba de PowerShell ou zsh dentro do repositório",
            "ouvrez l'orchestrateur depuis un onglet PowerShell ou zsh dans le dépôt",
            "öffne den Orchestrator aus einem PowerShell- oder zsh-Tab im Repo",
        ],
    ),
    (
        "Orquestar: {e}",
        [
            "Orchestrate: {e}",
            "Orquestrar: {e}",
            "Orchestrer : {e}",
            "Orchestrieren: {e}",
        ],
    ),
    (
        "Integrando las ramas del plan…",
        [
            "Integrating the plan's branches…",
            "Integrando os branches do plano…",
            "Intégration des branches du plan…",
            "Die Branches des Plans werden integriert…",
        ],
    ),
    (
        "No pude descartar «{branch}»: {e}",
        [
            "Couldn't discard «{branch}»: {e}",
            "Não consegui descartar «{branch}»: {e}",
            "Impossible d'abandonner «{branch}» : {e}",
            "«{branch}» konnte nicht verworfen werden: {e}",
        ],
    ),
    (
        "la descartaste en la revisión",
        [
            "you discarded it during review",
            "você a descartou na revisão",
            "vous l'avez abandonnée à la relecture",
            "du hast sie bei der Prüfung verworfen",
        ],
    ),
    (
        "No pude abrir una pestaña para su agente",
        [
            "Couldn't open a tab for its agent",
            "Não consegui abrir uma aba para o agente",
            "Impossible d'ouvrir un onglet pour son agent",
            "Konnte keinen Tab für seinen Agenten öffnen",
        ],
    ),
    (
        "no pude abrir su pestaña",
        [
            "couldn't open its tab",
            "não consegui abrir a aba",
            "impossible d'ouvrir son onglet",
            "konnte den Tab nicht öffnen",
        ],
    ),
    (
        "«{title}» arrancó con un conflicto para resolver en {files}",
        [
            "«{title}» started with a conflict to resolve in {files}",
            "«{title}» começou com um conflito para resolver em {files}",
            "«{title}» a démarré avec un conflit à résoudre dans {files}",
            "«{title}» startete mit einem Konflikt zum Lösen in {files}",
        ],
    ),
    (
        "«{title}» quedó bloqueada: {why}",
        [
            "«{title}» is blocked: {why}",
            "«{title}» ficou bloqueada: {why}",
            "«{title}» est bloquée : {why}",
            "«{title}» ist blockiert: {why}",
        ],
    ),
    (
        "«{title}» no arrancó: {why}",
        [
            "«{title}» didn't start: {why}",
            "«{title}» não começou: {why}",
            "«{title}» n'a pas démarré : {why}",
            "«{title}» wurde nicht gestartet: {why}",
        ],
    ),
    (
        "se cortó la preparación de su worktree",
        [
            "its worktree setup was interrupted",
            "a preparação do seu worktree foi interrompida",
            "la préparation de son worktree a été interrompue",
            "die Vorbereitung ihres Worktrees wurde unterbrochen",
        ],
    ),
    (
        "«{one}» arrancó en su rama",
        [
            "«{one}» started on its branch",
            "«{one}» começou no seu branch",
            "«{one}» a démarré sur sa branche",
            "«{one}» ist auf seinem Branch gestartet",
        ],
    ),
    (
        "{n} agentes arrancaron, cada uno en su rama",
        [
            "{n} agents started, each on its own branch",
            "{n} agentes começaram, cada um no seu branch",
            "{n} agents ont démarré, chacun sur sa propre branche",
            "{n} Agenten gestartet, jeder auf seinem eigenen Branch",
        ],
    ),
    (
        "; {n} esperan a otras subtareas (las ves en Orquestar)",
        [
            "; {n} wait for other subtasks (see them in Orchestrate)",
            "; {n} aguardam outras subtarefas (veja-as em Orquestrar)",
            "; {n} attendent d'autres sous-tâches (voir dans Orchestrer)",
            "; {n} warten auf andere Teilaufgaben (siehe unter Orchestrieren)",
        ],
    ),
    (
        "Agentes de tu config.toml: {n}.",
        [
            "Agents from your config.toml: {n}.",
            "Agentes do seu config.toml: {n}.",
            "Agents de votre config.toml : {n}.",
            "Agenten aus deiner config.toml: {n}.",
        ],
    ),
    (
        " No disponibles: {lista}.",
        [
            " Not available: {lista}.",
            " Indisponíveis: {lista}.",
            " Non disponibles : {lista}.",
            " Nicht verfügbar: {lista}.",
        ],
    ),
    (
        "después de {lista}",
        [
            "after {lista}",
            "depois de {lista}",
            "après {lista}",
            "nach {lista}",
        ],
    ),
    (
        "Nueva función",
        [
            "New feature",
            "Nova função",
            "Nouvelle fonction",
            "Neue Funktion",
        ],
    ),
    (
        "Añade la siguiente función, con sus tests:\n",
        [
            "Add the following feature, with its tests:\n",
            "Adicione a seguinte funcionalidade, com seus testes:\n",
            "Ajoutez la fonctionnalité suivante, avec ses tests :\n",
            "Füge die folgende Funktion mit ihren Tests hinzu:\n",
        ],
    ),
    (
        "Arreglar un error",
        [
            "Fix a bug",
            "Corrigir um erro",
            "Corriger une erreur",
            "Einen Fehler beheben",
        ],
    ),
    (
        "Encuentra la causa de este error, arréglalo y añade un test que lo cubra:\n",
        [
            "Find the cause of this bug, fix it and add a test that covers it:\n",
            "Encontre a causa deste erro, corrija-o e adicione um teste que o cubra:\n",
            "Trouvez la cause de cette erreur, corrigez-la et ajoutez un test qui la couvre :\n",
            "Finde die Ursache dieses Fehlers, behebe ihn und füge einen Test hinzu, der ihn abdeckt:\n",
        ],
    ),
    (
        "Revisar y probar",
        [
            "Review and test",
            "Revisar e testar",
            "Relire et tester",
            "Prüfen und testen",
        ],
    ),
    (
        "Revisa el código en busca de errores y casos sin test, y corrige lo que encuentres en: ",
        [
            "Review the code for bugs and untested cases, and fix what you find in: ",
            "Revise o código em busca de erros e casos sem teste, e corrija o que encontrar em: ",
            "Relisez le code à la recherche d'erreurs et de cas non testés, et corrigez ce que vous trouvez dans : ",
            "Prüfe den Code auf Fehler und ungetestete Fälle und behebe, was du in folgendem findest: ",
        ],
    ),
    (
        "Documentar",
        ["Document", "Documentar", "Documenter", "Dokumentieren"],
    ),
    (
        "Documenta lo que falta, sin cambiar el comportamiento, en: ",
        [
            "Document what is missing, without changing the behavior, in: ",
            "Documente o que falta, sem mudar o comportamento, em: ",
            "Documentez ce qui manque, sans changer le comportement, dans : ",
            "Dokumentiere, was fehlt, ohne das Verhalten zu ändern, in: ",
        ],
    ),
    (
        "Orquestador",
        [
            "Orchestrator",
            "Orquestrador",
            "Orchestrateur",
            "Orchestrator",
        ],
    ),
    (
        "Cerrar la pestaña. El plan se conserva mientras Orion siga abierto.",
        [
            "Close the tab. The plan is kept while Orion stays open.",
            "Fechar a aba. O plano é mantido enquanto o Orion estiver aberto.",
            "Fermer l'onglet. Le plan est conservé tant qu'Orion reste ouvert.",
            "Tab schließen. Der Plan bleibt erhalten, solange Orion geöffnet ist.",
        ],
    ),
    ("Tarea", ["Task", "Tarefa", "Tâche", "Aufgabe"]),
    ("Plan", ["Plan", "Plano", "Plan", "Plan"]),
    (
        "Seguimiento",
        ["Tracking", "Acompanhamento", "Suivi", "Verlauf"],
    ),
    (
        "¿Qué quieres lograr?",
        [
            "What do you want to achieve?",
            "O que você quer alcançar?",
            "Que voulez-vous accomplir ?",
            "Was möchtest du erreichen?",
        ],
    ),
    (
        "La tarea se divide en partes, tú apruebas el plan y cada agente trabaja en su propia pestaña y rama.",
        [
            "The task is split into parts: you approve the plan and each agent works in its own tab and branch.",
            "A tarefa se divide em partes: você aprova o plano e cada agente trabalha na sua própria aba e branch.",
            "La tâche est découpée en parties : vous approuvez le plan et chaque agent travaille dans son propre onglet et sa propre branche.",
            "Die Aufgabe wird in Teile zerlegt: du genehmigst den Plan, und jeder Agent arbeitet in seinem eigenen Tab und Branch.",
        ],
    ),
    (
        "Describe el resultado que esperas. Cuanto más concreto (archivos, comportamiento, cómo probarlo), mejor será el plan.",
        [
            "Describe the result you expect. The more concrete it is (files, behavior, how to test it), the better the plan.",
            "Descreva o resultado que você espera. Quanto mais concreto (arquivos, comportamento, como testá-lo), melhor será o plano.",
            "Décrivez le résultat attendu. Plus il est concret (fichiers, comportement, comment le tester), meilleur sera le plan.",
            "Beschreibe das erwartete Ergebnis. Je konkreter (Dateien, Verhalten, wie man es testet), desto besser wird der Plan.",
        ],
    ),
    (
        "Empezar con:",
        [
            "Start with:",
            "Começar com:",
            "Commencer avec :",
            "Beginnen mit:",
        ],
    ),
    (
        "Planificador",
        ["Planner", "Planejador", "Planificateur", "Planer"],
    ),
    (
        "analiza el repo y arma el plan, sin cambiar código",
        [
            "analyzes the repo and builds the plan, without changing code",
            "analisa o repositório e monta o plano, sem mudar código",
            "analyse le dépôt et établit le plan, sans modifier le code",
            "analysiert das Repo und erstellt den Plan, ohne Code zu ändern",
        ],
    ),
    ("Modelo", ["Model", "Modelo", "Modèle", "Modell"]),
    (
        "Predeterminado",
        ["Default", "Padrão", "Par défaut", "Standard"],
    ),
    ("Otros", ["Others", "Outros", "Autres", "Weitere"]),
    (
        "Tus agentes",
        ["Your agents", "Seus agentes", "Vos agents", "Deine Agenten"],
    ),
    (
        "No encuentro ningún planificador: instala Claude Code, Gemini CLI, Codex, Qwen Code o Antigravity CLI.",
        [
            "No planner found: install Claude Code, Gemini CLI, Codex, Qwen Code or Antigravity CLI.",
            "Não encontro nenhum planejador: instale Claude Code, Gemini CLI, Codex, Qwen Code ou Antigravity CLI.",
            "Aucun planificateur trouvé : installez Claude Code, Gemini CLI, Codex, Qwen Code ou Antigravity CLI.",
            "Kein Planer gefunden: installiere Claude Code, Gemini CLI, Codex, Qwen Code oder Antigravity CLI.",
        ],
    ),
    ("Equipo", ["Team", "Equipe", "Équipe", "Team"]),
    (
        "quiénes pueden recibir subtareas",
        [
            "who can receive subtasks",
            "quem pode receber subtarefas",
            "qui peut recevoir des sous-tâches",
            "wer Teilaufgaben übernehmen kann",
        ],
    ),
    (
        "Debe quedar al menos un agente activo.",
        [
            "At least one agent must stay active.",
            "Deve ficar pelo menos um agente ativo.",
            "Il doit rester au moins un agent actif.",
            "Mindestens ein Agent muss aktiv bleiben.",
        ],
    ),
    (
        "No hay ningún agente instalado: agrégalos en Configuración → Agentes.",
        [
            "No agent is installed: add them in Settings → Agents.",
            "Nenhum agente instalado: adicione-os em Configurações → Agentes.",
            "Aucun agent installé : ajoutez-les dans Paramètres → Agents.",
            "Kein Agent installiert: füge sie unter Einstellungen → Agenten hinzu.",
        ],
    ),
    (
        "Añadir otro agente",
        [
            "Add another agent",
            "Adicionar outro agente",
            "Ajouter un autre agent",
            "Weiteren Agenten hinzufügen",
        ],
    ),
    (
        "Abre Configuración → Agentes para sumar agentes al equipo (OpenCode, Codex, Gemini…).",
        [
            "Opens Settings → Agents to add agents to the team (OpenCode, Codex, Gemini…).",
            "Abre Configurações → Agentes para somar agentes à equipe (OpenCode, Codex, Gemini…).",
            "Ouvre Paramètres → Agents pour ajouter des agents à l'équipe (OpenCode, Codex, Gemini…).",
            "Öffnet Einstellungen → Agenten, um Agenten zum Team hinzuzufügen (OpenCode, Codex, Gemini…).",
        ],
    ),
    (
        "Escribe la tarea para continuar",
        [
            "Write the task to continue",
            "Escreva a tarefa para continuar",
            "Écrivez la tâche pour continuer",
            "Schreib die Aufgabe, um fortzufahren",
        ],
    ),
    (
        "No hay ningún agente disponible en el equipo",
        [
            "No agent available in the team",
            "Nenhum agente disponível na equipe",
            "Aucun agent disponible dans l'équipe",
            "Kein Agent im Team verfügbar",
        ],
    ),
    (
        "No hay ningún planificador instalado",
        [
            "No planner installed",
            "Nenhum planejador instalado",
            "Aucun planificateur installé",
            "Kein Planer installiert",
        ],
    ),
    (
        "{planner} está analizando el repo",
        [
            "{planner} is analyzing the repo",
            "{planner} está analisando o repositório",
            "{planner} analyse le dépôt",
            "{planner} analysiert das Repo",
        ],
    ),
    (
        "{min}:{seg} · Suele tardar un par de minutos. Puedes cerrar esta pestaña; seguirá en curso.",
        [
            "{min}:{seg} · It usually takes a couple of minutes. You can close this tab; it will keep running.",
            "{min}:{seg} · Costuma levar alguns minutos. Pode fechar esta aba; continuará em andamento.",
            "{min}:{seg} · Cela prend en général quelques minutes. Vous pouvez fermer cet onglet ; le plan continuera.",
            "{min}:{seg} · Das dauert meist ein paar Minuten. Du kannst diesen Tab schließen; es läuft weiter.",
        ],
    ),
    (
        "Necesita atención",
        [
            "Needs attention",
            "Precisa de atenção",
            "Attention requise",
            "Braucht Aufmerksamkeit",
        ],
    ),
    (
        "En espera",
        ["Waiting", "Em espera", "En attente", "Wartet"],
    ),
    (
        "Trabajando",
        ["Working", "Trabalhando", "En cours", "Läuft"],
    ),
    (
        "Comprobando",
        [
            "Checking",
            "Verificando",
            "Vérification en cours",
            "Wird geprüft",
        ],
    ),
    (
        "Por revisar",
        ["To review", "Para revisar", "À relire", "Zu prüfen"],
    ),
    ("Lista", ["Done", "Pronta", "Prête", "Fertig"]),
    (
        "Cambiar el agente de esta subtarea",
        [
            "Change this subtask's agent",
            "Trocar o agente desta subtarefa",
            "Changer l'agent de cette sous-tâche",
            "Den Agenten dieser Teilaufgabe ändern",
        ],
    ),
    (
        "Clic para cancelar",
        [
            "Click to cancel",
            "Clique para cancelar",
            "Cliquez pour annuler",
            "Klicken zum Abbrechen",
        ],
    ),
    (
        "Clic aquí y luego en otro círculo para poner o quitar una dependencia",
        [
            "Click here, then on another circle, to add or remove a dependency",
            "Clique aqui e depois em outro círculo para criar ou remover uma dependência",
            "Cliquez ici puis sur un autre cercle pour ajouter ou retirer une dépendance",
            "Hier klicken, dann auf einen anderen Kreis, um eine Abhängigkeit hinzuzufügen oder zu entfernen",
        ],
    ),
    (
        "No se puede: se formaría un ciclo",
        [
            "Not allowed: it would form a cycle",
            "Não é possível: formaria um ciclo",
            "Impossible : cela formerait un cycle",
            "Nicht möglich: es würde ein Zyklus entstehen",
        ],
    ),
    (
        "Quitar la dependencia entre #{a} y #{b}",
        [
            "Remove the dependency between #{a} and #{b}",
            "Remover a dependência entre #{a} e #{b}",
            "Retirer la dépendance entre #{a} et #{b}",
            "Abhängigkeit zwischen #{a} und #{b} entfernen",
        ],
    ),
    (
        "Que #{a} vaya después de #{b}",
        [
            "Make #{a} go after #{b}",
            "Fazer #{a} ir depois de #{b}",
            "Faire passer #{a} après #{b}",
            "#{a} nach #{b} ausführen",
        ],
    ),
    (
        "Título (da nombre a la rama)",
        [
            "Title (names the branch)",
            "Título (dá nome ao branch)",
            "Titre (donne son nom à la branche)",
            "Titel (benennt den Branch)",
        ],
    ),
    (
        "Qué tiene que hacer el agente, que no ve las otras subtareas",
        [
            "What the agent has to do; it doesn't see the other subtasks",
            "O que o agente deve fazer; ele não vê as outras subtarefas",
            "Ce que l'agent doit faire ; il ne voit pas les autres sous-tâches",
            "Was der Agent tun soll; er sieht die anderen Teilaufgaben nicht",
        ],
    ),
    (
        "Empieza después de (sin marcar ninguna, empieza al lanzar):",
        [
            "Starts after (if none is checked, it starts on launch):",
            "Começa depois de (sem marcar nenhuma, começa ao lançar):",
            "Commence après (si aucune n'est cochée, elle démarre au lancement) :",
            "Startet nach (ohne Auswahl startet sie beim Start):",
        ],
    ),
    (
        "Quitar subtarea",
        [
            "Remove subtask",
            "Remover subtarefa",
            "Retirer la sous-tâche",
            "Teilaufgabe entfernen",
        ],
    ),
    (
        "Quitar esta imagen",
        [
            "Remove this image",
            "Remover esta imagem",
            "Retirer cette image",
            "Dieses Bild entfernen",
        ],
    ),
    (
        "subtarea",
        ["subtask", "subtarefa", "sous-tâche", "Teilaufgabe"],
    ),
    (
        "subtareas",
        ["subtasks", "subtarefas", "sous-tâches", "Teilaufgaben"],
    ),
    ("ronda", ["round", "rodada", "tour", "Runde"]),
    ("rondas", ["rounds", "rodadas", "tours", "Runden"]),
    (
        "{subtareas} en {rondas}",
        [
            "{subtareas} in {rondas}",
            "{subtareas} em {rondas}",
            "{subtareas} en {rondas}",
            "{subtareas} in {rondas}",
        ],
    ),
    (
        "Cada subtarea abre una pestaña con su propia rama. Antes de lanzar puedes editarlas; haz clic en un círculo y luego en otro para poner o quitar una dependencia.",
        [
            "Each subtask opens a tab with its own branch. You can edit them before launching; click one circle and then another to add or remove a dependency.",
            "Cada subtarefa abre uma aba com o seu próprio branch. Antes de lançar, você pode editá-las; clique em um círculo e depois em outro para criar ou remover uma dependência.",
            "Chaque sous-tâche ouvre un onglet avec sa propre branche. Vous pouvez les modifier avant le lancement ; cliquez sur un cercle puis sur un autre pour ajouter ou retirer une dépendance.",
            "Jede Teilaufgabe öffnet einen Tab mit eigenem Branch. Vor dem Start kannst du sie bearbeiten; klicke auf einen Kreis und dann auf einen anderen, um eine Abhängigkeit hinzuzufügen oder zu entfernen.",
        ],
    ),
    (
        "Elige otro círculo para unirlo con #{a} (Esc cancela).",
        [
            "Pick another circle to link it with #{a} (Esc cancels).",
            "Escolha outro círculo para uni-lo a #{a} (Esc cancela).",
            "Choisissez un autre cercle pour le relier à #{a} (Échap annule).",
            "Wähle einen anderen Kreis, um ihn mit #{a} zu verbinden (Esc bricht ab).",
        ],
    ),
    ("Encadenar", ["Chain", "Encadear", "Enchaîner", "Verketten"]),
    (
        "Ronda {n}",
        ["Round {n}", "Rodada {n}", "Tour {n}", "Runde {n}"],
    ),
    (
        "empieza al lanzar",
        [
            "starts on launch",
            "começa ao lançar",
            "démarre au lancement",
            "startet beim Start",
        ],
    ),
    (
        "Agregar subtarea",
        [
            "Add subtask",
            "Adicionar subtarefa",
            "Ajouter une sous-tâche",
            "Teilaufgabe hinzufügen",
        ],
    ),
    (
        "Un plan admite hasta {n} subtareas",
        [
            "A plan allows up to {n} subtasks",
            "Um plano aceita até {n} subtarefas",
            "Un plan accepte jusqu'à {n} sous-tâches",
            "Ein Plan unterstützt bis zu {n} Teilaufgaben",
        ],
    ),
    (
        "Instrucciones comunes",
        [
            "Shared instructions",
            "Instruções comuns",
            "Instructions communes",
            "Gemeinsame Anweisungen",
        ],
    ),
    (
        "Van al final de cada prompt. Se editan en {archivo}.",
        [
            "They go at the end of each prompt. Edit them in {archivo}.",
            "Vão ao final de cada prompt. Edite-as em {archivo}.",
            "Elles sont ajoutées à la fin de chaque prompt. Modifiez-les dans {archivo}.",
            "Sie werden ans Ende jedes Prompts gehängt. Bearbeite sie in {archivo}.",
        ],
    ),
    (
        "No se pudo crear el plan",
        [
            "Couldn't create the plan",
            "Não foi possível criar o plano",
            "Impossible de créer le plan",
            "Der Plan konnte nicht erstellt werden",
        ],
    ),
    (
        "Tu texto se conserva. Puedes reintentar o editarlo.",
        [
            "Your text is kept. You can retry or edit it.",
            "Seu texto foi mantido. Você pode tentar de novo ou editá-lo.",
            "Votre texte est conservé. Vous pouvez réessayer ou le modifier.",
            "Dein Text bleibt erhalten. Du kannst es erneut versuchen oder ihn bearbeiten.",
        ],
    ),
    (
        "trabajando, {tiempo}",
        [
            "working, {tiempo}",
            "trabalhando, {tiempo}",
            "en cours, {tiempo}",
            "läuft, {tiempo}",
        ],
    ),
    (
        "en espera",
        ["waiting", "em espera", "en attente", "wartet"],
    ),
    (
        "bloqueada",
        ["blocked", "bloqueada", "bloquée", "blockiert"],
    ),
    (
        "necesita atención",
        [
            "needs attention",
            "precisa de atenção",
            "attention requise",
            "braucht Aufmerksamkeit",
        ],
    ),
    (
        "Por arrancar",
        [
            "Not started yet",
            "Ainda não iniciada",
            "Pas encore démarrée",
            "Noch nicht gestartet",
        ],
    ),
    (
        "Espera a {ultima}",
        [
            "Waiting for {ultima}",
            "Aguarda {ultima}",
            "Attend {ultima}",
            "Wartet auf {ultima}",
        ],
    ),
    (
        "Espera a {lista} y {ultima}",
        [
            "Waiting for {lista} and {ultima}",
            "Aguarda {lista} e {ultima}",
            "Attend {lista} et {ultima}",
            "Wartet auf {lista} und {ultima}",
        ],
    ),
    (
        "Tiene cambios sin commitear: no entran en lo que se aprueba",
        [
            "It has uncommitted changes: they are not part of what gets approved",
            "Tem alterações sem commit: elas não entram no que for aprovado",
            "Il a des modifications non commitées : elles ne font pas partie de ce qui est approuvé",
            "Es gibt uncommittete Änderungen: sie gehören nicht zum Genehmigten",
        ],
    ),
    ("Aprobar", ["Approve", "Aprovar", "Approuver", "Genehmigen"]),
    (
        "Da por buena su rama: las subtareas que dependen de ella arrancan",
        [
            "Approve its branch: the subtasks that depend on it start",
            "Aprove o branch: as subtarefas que dependem dele começam",
            "Approuve sa branche : les sous-tâches qui en dépendent démarrent",
            "Genehmigt den Branch: die Teilaufgaben, die davon abhängen, starten",
        ],
    ),
    (
        "Borra su rama y su worktree y la marca bloqueada",
        [
            "Deletes its branch and worktree and marks it as blocked",
            "Apaga o branch e o worktree e a marca como bloqueada",
            "Supprime sa branche et son worktree et la marque comme bloquée",
            "Löscht ihren Branch und Worktree und markiert sie als blockiert",
        ],
    ),
    (
        "Algo más que deba cambiar (opcional)…",
        [
            "Anything else to change (optional)…",
            "Algo mais a mudar (opcional)…",
            "Autre chose à changer (facultatif)…",
            "Noch etwas zu ändern (optional)…",
        ],
    ),
    (
        "Qué debería cambiar…",
        [
            "What should change…",
            "O que deveria mudar…",
            "Ce qui devrait changer…",
            "Was sich ändern sollte…",
        ],
    ),
    (
        "Pedir cambios",
        [
            "Request changes",
            "Pedir alterações",
            "Demander des modifications",
            "Änderungen anfordern",
        ],
    ),
    (
        "Vuelve a lanzar su agente con lo que escribiste",
        [
            "Relaunches its agent with what you wrote",
            "Reinicia o agente com o que você escreveu",
            "Relance son agent avec ce que vous avez écrit",
            "Startet den Agenten mit deinem Text neu",
        ],
    ),
    (
        "calculando…",
        [
            "calculating…",
            "calculando…",
            "calcul en cours…",
            "wird berechnet…",
        ],
    ),
    (
        "Consumo del plan: {consumo}",
        [
            "Plan usage: {consumo}",
            "Consumo do plano: {consumo}",
            "Consommation du plan : {consumo}",
            "Verbrauch des Plans: {consumo}",
        ],
    ),
    (
        "Consumo: {consumo}",
        [
            "Usage: {consumo}",
            "Consumo: {consumo}",
            "Consommation : {consumo}",
            "Verbrauch: {consumo}",
        ],
    ),
    (
        " · subtareas sin datos: {n}",
        [
            " · subtasks without data: {n}",
            " · subtarefas sem dados: {n}",
            " · sous-tâches sans données : {n}",
            " · Teilaufgaben ohne Daten: {n}",
        ],
    ),
    (
        "Plan recuperado, en pausa. Revisa los commits y pulsa Reanudar.",
        [
            "Recovered plan, paused. Review the commits and press Resume.",
            "Plano recuperado, em pausa. Revise os commits e clique em Retomar.",
            "Plan récupéré, en pause. Vérifiez les commits et cliquez sur Reprendre.",
            "Wiederhergestellter Plan, pausiert. Prüfe die Commits und drücke Fortsetzen.",
        ],
    ),
    (
        "{hechas} de {total} subtareas listas",
        [
            "{hechas} of {total} subtasks done",
            "{hechas} de {total} subtarefas prontas",
            "{hechas} sur {total} sous-tâches prêtes",
            "{hechas} von {total} Teilaufgaben fertig",
        ],
    ),
    (
        "Cuando un agente acabe, revisa su trabajo, confirma que hizo commit y escribe /exit. Las que dependen de él empiezan solas.",
        [
            "When an agent finishes, review its work, confirm it committed and type /exit. The ones that depend on it start on their own.",
            "Quando um agente terminar, revise o trabalho, confirme que fez commit e digite /exit. As que dependem dele começam sozinhas.",
            "Quand un agent a fini, vérifiez son travail, confirmez qu'il a fait un commit et tapez /exit. Celles qui en dépendent démarrent seules.",
            "Wenn ein Agent fertig ist, prüfe seine Arbeit, bestätige den Commit und tippe /exit. Die abhängigen starten dann von selbst.",
        ],
    ),
    (
        "Al final, «Integrar» fusiona las ramas en una feat/… nueva: no toca tu rama principal.",
        [
            "At the end, «Integrate» merges the branches into a new feat/…: it doesn't touch your main branch.",
            "No final, «Integrar» funde os branches em um novo feat/…: não mexe no seu branch principal.",
            "À la fin, «Intégrer» fusionne les branches dans une nouvelle feat/… : elle ne touche pas à votre branche principale.",
            "Am Ende führt «Integrieren» die Branches in einem neuen feat/… zusammen: dein Hauptbranch bleibt unberührt.",
        ],
    ),
    (
        "a continuación",
        ["next", "a seguir", "ensuite", "als Nächstes"],
    ),
    (
        "terminada",
        ["finished", "concluída", "terminée", "abgeschlossen"],
    ),
    (
        "Ya hizo commit",
        [
            "Already committed",
            "Já fez commit",
            "Déjà commité",
            "Bereits committet",
        ],
    ),
    (
        "Intenta arrancarla de nuevo cuando estén listas las que necesita",
        [
            "Tries to start it again once the ones it needs are ready",
            "Tenta iniciá-la de novo quando estiverem prontas as que ela precisa",
            "Retente de la démarrer quand celles dont elle a besoin seront prêtes",
            "Versucht, sie erneut zu starten, sobald die nötigen fertig sind",
        ],
    ),
    (
        "Vuelve a correr la comprobación y, si pasa, a revisión",
        [
            "Runs the check again and, if it passes, goes to review",
            "Roda a verificação de novo e, se passar, vai para a revisão",
            "Relance la vérification et, si elle réussit, passe à la relecture",
            "Führt die Prüfung erneut aus und geht bei Erfolg zur Prüfung",
        ],
    ),
    (
        "Revisar commits",
        [
            "Review commits",
            "Revisar commits",
            "Relire les commits",
            "Commits prüfen",
        ],
    ),
    (
        "No vuelve a ejecutar el agente: mira si su rama tiene commits y, si los tiene, la pasa a comprobación y revisión",
        [
            "Doesn't run the agent again: it checks whether its branch has commits and, if so, moves it to check and review",
            "Não executa o agente de novo: verifica se o branch tem commits e, se tiver, o leva à verificação e à revisão",
            "N'exécute pas l'agent à nouveau : vérifie si sa branche a des commits et, si oui, la fait passer à la vérification et à la relecture",
            "Führt den Agenten nicht erneut aus: prüft, ob sein Branch Commits hat, und schickt ihn dann zur Prüfung und Kontrolle",
        ],
    ),
    (
        "Marcar terminada",
        [
            "Mark as finished",
            "Marcar como concluída",
            "Marquer comme terminée",
            "Als beendet markieren",
        ],
    ),
    (
        "Úsalo si Orion no detectó que el agente cerró (cmd, WSL). Se comprueban sus commits.",
        [
            "Use it if Orion didn't detect that the agent closed (cmd, WSL). Its commits are checked.",
            "Use se o Orion não detectou que o agente fechou (cmd, WSL). Seus commits são verificados.",
            "Utilisez-le si Orion n'a pas détecté la fermeture de l'agent (cmd, WSL). Ses commits sont vérifiés.",
            "Nutze das, wenn Orion nicht erkannt hat, dass der Agent beendet wurde (cmd, WSL). Seine Commits werden geprüft.",
        ],
    ),
    (
        "Ver pestaña",
        ["View tab", "Ver aba", "Voir l'onglet", "Tab anzeigen"],
    ),
    ("Reanudar", ["Resume", "Retomar", "Reprendre", "Fortsetzen"]),
    (
        "Integrar",
        ["Integrate", "Integrar", "Intégrer", "Integrieren"],
    ),
    (
        "Crea feat/<plan> desde la rama actual y fusiona las ramas del plan en orden de rondas. Con un conflicto se detiene.",
        [
            "Creates feat/<plan> from the current branch and merges the plan's branches in round order. It stops on a conflict.",
            "Cria feat/<plan> a partir do branch atual e funde os branches do plano na ordem das rodadas. Com um conflito, para.",
            "Crée feat/<plan> depuis la branche actuelle et fusionne les branches du plan dans l'ordre des tours. En cas de conflit, elle s'arrête.",
            "Erstellt feat/<plan> vom aktuellen Branch und führt die Branches des Plans in Rundenreihenfolge zusammen. Bei einem Konflikt wird angehalten.",
        ],
    ),
    ("Limpiar", ["Clean", "Limpar", "Nettoyer", "Aufräumen"]),
    (
        "Cierra las pestañas del plan, borra sus worktrees y las ramas ya integradas. Antes pide confirmación.",
        [
            "Closes the plan's tabs, deletes its worktrees and the already integrated branches. It asks for confirmation first.",
            "Fecha as abas do plano, apaga seus worktrees e os branches já integrados. Antes pede confirmação.",
            "Ferme les onglets du plan, supprime ses worktrees et les branches déjà intégrées. Demande d'abord confirmation.",
            "Schließt die Tabs des Plans, löscht seine Worktrees und die bereits integrierten Branches. Vorher wird um Bestätigung gebeten.",
        ],
    ),
    (
        "Dejar de seguir",
        [
            "Stop following",
            "Deixar de acompanhar",
            "Arrêter le suivi",
            "Nicht mehr verfolgen",
        ],
    ),
    (
        "No lanza las subtareas pendientes. Las pestañas y ramas se conservan. No se puede deshacer.",
        [
            "Doesn't launch the pending subtasks. Tabs and branches are kept. This can't be undone.",
            "Não lança as subtarefas pendentes. As abas e os branches são mantidos. Não tem como desfazer.",
            "Ne lance pas les sous-tâches en attente. Les onglets et branches sont conservés. Impossible à annuler.",
            "Startet die ausstehenden Teilaufgaben nicht. Tabs und Branches bleiben erhalten. Nicht rückgängig zu machen.",
        ],
    ),
    (
        "Crear plan",
        [
            "Create plan",
            "Criar plano",
            "Créer le plan",
            "Plan erstellen",
        ],
    ),
    (
        "Descarta este plan y tus cambios",
        [
            "Discards this plan and your changes",
            "Descarta este plano e suas alterações",
            "Abandonne ce plan et vos modifications",
            "Verwirft diesen Plan und deine Änderungen",
        ],
    ),
    (
        "Lanzar 1 agente",
        [
            "Launch 1 agent",
            "Iniciar 1 agente",
            "Lancer 1 agent",
            "1 Agent starten",
        ],
    ),
    (
        "Lanzar {n} agentes",
        [
            "Launch {n} agents",
            "Iniciar {n} agentes",
            "Lancer {n} agents",
            "{n} Agenten starten",
        ],
    ),
    (
        "Editar la tarea",
        [
            "Edit the task",
            "Editar a tarefa",
            "Modifier la tâche",
            "Aufgabe bearbeiten",
        ],
    ),
    (
        "Limpiar plan",
        [
            "Clean plan",
            "Limpar plano",
            "Nettoyer le plan",
            "Plan aufräumen",
        ],
    ),
    (
        "{accion} {tabs} y {borrado} {wt}",
        [
            "{accion} {tabs} and {borrado} {wt}",
            "{accion} {tabs} e {borrado} {wt}",
            "{accion} {tabs} et {borrado} {wt}",
            "{accion} {tabs} und {borrado} {wt}",
        ],
    ),
    ("Se cierra", ["Closes", "Fecha", "Ferme", "Schließt"]),
    ("Se cierran", ["Close", "Fecham", "Ferment", "Schließen"]),
    ("se borra", ["deletes", "apaga", "supprime", "löscht"]),
    ("se borran", ["delete", "apagam", "suppriment", "löschen"]),
    ("pestaña", ["tab", "aba", "onglet", "Tab"]),
    ("pestañas", ["tabs", "abas", "onglets", "Tabs"]),
    ("worktree", ["worktree", "worktree", "worktree", "Worktree"]),
    (
        "worktrees",
        ["worktrees", "worktrees", "worktrees", "Worktrees"],
    ),
    ("rama", ["branch", "branch", "branche", "Branch"]),
    ("ramas", ["branches", "branches", "branches", "Branches"]),
    (
        "{cuantas} ya {estan} en {rama} {borran}",
        [
            "{cuantas} already {estan} in {rama} {borran}",
            "{cuantas} já {estan} em {rama} {borran}",
            "{cuantas} {estan} déjà dans {rama} {borran}",
            "{cuantas} {estan} bereits in {rama} integriert {borran}",
        ],
    ),
    ("está", ["is", "está", "est", "ist"]),
    ("están", ["are", "estão", "sont", "sind"]),
    (
        "y se borra",
        [
            "and gets deleted",
            "e é apagado",
            "et sera supprimée",
            "und wird gelöscht",
        ],
    ),
    (
        "y se borran",
        [
            "and get deleted",
            "e são apagados",
            "et seront supprimées",
            "und werden gelöscht",
        ],
    ),
    (
        "{cuantas} {conservan} porque {tienen} trabajo sin fusionar",
        [
            "{cuantas} {conservan} because {tienen} unmerged work",
            "{cuantas} {conservan} porque {tienen} trabalho não mesclado",
            "{cuantas} {conservan} car {tienen} du travail non fusionné",
            "{cuantas} {conservan}: {tienen} nicht zusammengeführte Arbeit",
        ],
    ),
    (
        "se conserva",
        ["is kept", "é mantido", "est conservée", "wird behalten"],
    ),
    (
        "se conservan",
        [
            "are kept",
            "são mantidos",
            "sont conservées",
            "werden behalten",
        ],
    ),
    ("tiene", ["it has", "ele tem", "elle a", "er hat"]),
    (
        "tienen",
        ["they have", "eles têm", "elles ont", "sie haben"],
    ),
    (
        "; {cuantas} {dejan} (con su rama) porque {tienen} cambios sin commitear",
        [
            "; {cuantas} {dejan} (with its branch) because {tienen} uncommitted changes",
            "; {cuantas} {dejan} (com o seu branch) porque {tienen} alterações sem commit",
            "; {cuantas} {dejan} (avec sa branche) car {tienen} des modifications non commitées",
            "; {cuantas} {dejan} (mit ihrem Branch): {tienen} uncommittete Änderungen",
        ],
    ),
    ("se deja", ["is left", "fica", "reste", "bleibt"]),
    ("se dejan", ["are left", "ficam", "restent", "bleiben"]),
    (
        ". El plan deja de seguirse.",
        [
            ". The plan stops being followed.",
            ". O plano deixa de ser acompanhado.",
            ". Le plan n'est plus suivi.",
            ". Der Plan wird nicht mehr verfolgt.",
        ],
    ),
    (
        "Plan limpiado. Pestañas cerradas: {tabs}, worktrees borrados: {removed}, ramas borradas: {deleted}",
        [
            "Plan cleaned up. Tabs closed: {tabs}, worktrees deleted: {removed}, branches deleted: {deleted}",
            "Plano limpo. Abas fechadas: {tabs}, worktrees apagados: {removed}, branches apagados: {deleted}",
            "Plan nettoyé. Onglets fermés : {tabs}, worktrees supprimés : {removed}, branches supprimées : {deleted}",
            "Plan aufgeräumt. Geschlossene Tabs: {tabs}, gelöschte Worktrees: {removed}, gelöschte Branches: {deleted}",
        ],
    ),
    (
        ", ramas conservadas: {kept}",
        [
            ", branches kept: {kept}",
            ", branches mantidos: {kept}",
            ", branches conservées : {kept}",
            ", Branches behalten: {kept}",
        ],
    ),
    (
        " · {branch} se dejó: tiene cambios sin commitear",
        [
            " · {branch} was left: it has uncommitted changes",
            " · {branch} foi mantido: tem alterações sem commit",
            " · {branch} a été conservée : elle a des modifications non commitées",
            " · {branch} wurde belassen: es hat uncommittete Änderungen",
        ],
    ),
    (
        " · No pude borrar el worktree de {branch}: {e}",
        [
            " · Couldn't delete the worktree of {branch}: {e}",
            " · Não consegui apagar o worktree de {branch}: {e}",
            " · Impossible de supprimer le worktree de {branch} : {e}",
            " · Der Worktree von {branch} konnte nicht gelöscht werden: {e}",
        ],
    ),
    (
        "Elige un repositorio",
        [
            "Choose a repository",
            "Escolha um repositório",
            "Choisissez un dépôt",
            "Wähle ein Repository",
        ],
    ),
    (
        "Marca al menos un agente",
        [
            "Check at least one agent",
            "Marque pelo menos um agente",
            "Cochez au moins un agent",
            "Markiere mindestens einen Agenten",
        ],
    ),
    (
        "Para una rama nueva, la carpeta tiene que ser un repo git",
        [
            "For a new branch, the folder must be a git repo",
            "Para uma branch nova, a pasta precisa ser um repo git",
            "Pour une nouvelle branche, le dossier doit être un dépôt git",
            "Für einen neuen Branch muss der Ordner ein Git-Repo sein",
        ],
    ),
    (
        "Perfil · {comando}",
        [
            "Profile · {comando}",
            "Perfil · {comando}",
            "Profil · {comando}",
            "Profil · {comando}",
        ],
    ),
    (
        "Abrir proyecto",
        [
            "Open project",
            "Abrir projeto",
            "Ouvrir le projet",
            "Projekt öffnen",
        ],
    ),
    (
        "Abrir {n} agentes",
        [
            "Open {n} agents",
            "Abrir {n} agentes",
            "Ouvrir {n} agents",
            "{n} Agenten öffnen",
        ],
    ),
    (
        "Un repo y los agentes que trabajarán en él, cada uno en su pestaña",
        [
            "A repo and the agents that will work in it, each in its own tab",
            "Um repo e os agentes que vão trabalhar nele, cada um na sua aba",
            "Un dépôt et les agents qui y travailleront, chacun dans son onglet",
            "Ein Repo und die Agenten, die darin arbeiten, jeder in seinem eigenen Tab",
        ],
    ),
    (
        "Repositorio",
        ["Repository", "Repositório", "Dépôt", "Repository"],
    ),
    (
        "la carpeta donde trabajarán",
        [
            "the folder where they will work",
            "a pasta onde vão trabalhar",
            "le dossier où ils travailleront",
            "der Ordner, in dem sie arbeiten",
        ],
    ),
    (
        "Examinar…",
        ["Browse…", "Procurar…", "Parcourir…", "Durchsuchen…"],
    ),
    (
        "Pega la ruta del repo o usa Examinar",
        [
            "Paste the repo path or use Browse",
            "Cole o caminho do repo ou use Procurar",
            "Collez le chemin du dépôt ou utilisez Parcourir",
            "Füge den Repo-Pfad ein oder nutze Durchsuchen",
        ],
    ),
    (
        "Esa carpeta no existe.",
        [
            "That folder doesn't exist.",
            "Essa pasta não existe.",
            "Ce dossier n'existe pas.",
            "Dieser Ordner existiert nicht.",
        ],
    ),
    (
        "Repo git {repo}{rama}",
        [
            "Git repo {repo}{rama}",
            "Repo git {repo}{rama}",
            "Dépôt git {repo}{rama}",
            "Git-Repo {repo}{rama}",
        ],
    ),
    (
        " · rama {rama}",
        [
            " · branch {rama}",
            " · branch {rama}",
            " · branche {rama}",
            " · Branch {rama}",
        ],
    ),
    (
        "No es un repo git: los agentes pueden trabajar ahí, pero sin rama nueva.",
        [
            "Not a git repo: agents can work there, but without a new branch.",
            "Não é um repo git: os agentes podem trabalhar ali, mas sem branch nova.",
            "Ce n'est pas un dépôt git : les agents peuvent y travailler, mais sans nouvelle branche.",
            "Kein Git-Repo: Agenten können hier arbeiten, aber ohne neuen Branch.",
        ],
    ),
    (
        "Junto a este repo",
        [
            "Next to this repo",
            "Ao lado deste repo",
            "À côté de ce dépôt",
            "Neben diesem Repo",
        ],
    ),
    (
        "marca uno o varios; cada uno abre su pestaña",
        [
            "check one or more; each opens its own tab",
            "marque um ou vários; cada um abre sua aba",
            "cochez-en un ou plusieurs ; chacun ouvre son onglet",
            "markiere einen oder mehrere; jeder öffnet seinen eigenen Tab",
        ],
    ),
    (
        "No encuentro agentes instalados (Claude Code, Codex, Gemini…) ni perfiles [[agent]] en config.toml.",
        [
            "No installed agents found (Claude Code, Codex, Gemini…) and no [[agent]] profiles in config.toml.",
            "Não encontro agentes instalados (Claude Code, Codex, Gemini…) nem perfis [[agent]] no config.toml.",
            "Aucun agent installé trouvé (Claude Code, Codex, Gemini…) ni profil [[agent]] dans config.toml.",
            "Keine installierten Agenten gefunden (Claude Code, Codex, Gemini…) und keine [[agent]]-Profile in config.toml.",
        ],
    ),
    (
        "Con varios agentes, cada uno trabaja en su propia rama orion/… para no pisarse",
        [
            "With several agents, each works on its own orion/… branch so they don't clash",
            "Com vários agentes, cada um trabalha na sua própria branch orion/… para não se atrapalharem",
            "Avec plusieurs agents, chacun travaille sur sa propre branche orion/… pour ne pas se gêner",
            "Mit mehreren Agenten arbeitet jeder auf seinem eigenen Branch orion/…, damit sie sich nicht in die Quere kommen",
        ],
    ),
    (
        "Crea un git worktree en .orion/worktrees y una rama orion/…; tu carpeta no se toca",
        [
            "Creates a git worktree in .orion/worktrees and an orion/… branch; your folder is not touched",
            "Cria um worktree git em .orion/worktrees e uma branch orion/…; sua pasta não é alterada",
            "Crée un worktree git dans .orion/worktrees et une branche orion/… ; votre dossier n'est pas modifié",
            "Erstellt einen Git-Worktree in .orion/worktrees und einen Branch orion/…; dein Ordner bleibt unverändert",
        ],
    ),
    (
        "Trabajar en una rama nueva",
        [
            "Work on a new branch",
            "Trabalhar em uma branch nova",
            "Travailler sur une nouvelle branche",
            "Auf einem neuen Branch arbeiten",
        ],
    ),
    (
        "Los agentes marcados ya no están disponibles.",
        [
            "The selected agents are no longer available.",
            "Os agentes marcados já não estão disponíveis.",
            "Les agents cochés ne sont plus disponibles.",
            "Die markierten Agenten sind nicht mehr verfügbar.",
        ],
    ),
    (
        "La carpeta de siempre, no un worktree: lo que pase acá toca tu copia de trabajo",
        [
            "The usual folder, not a worktree: whatever happens here touches your working copy",
            "A pasta de sempre, não um worktree: o que acontecer aqui afeta a sua cópia de trabalho",
            "Le dossier habituel, pas un worktree : ce qui se passe ici touche votre copie de travail",
            "Der übliche Ordner, kein Worktree: was hier passiert, betrifft deine Arbeitskopie",
        ],
    ),
    (
        "Un worktree aparte, en su propia rama: el repo no se toca",
        [
            "A separate worktree, on its own branch: the repo isn't touched",
            "Um worktree à parte, em sua própria branch: o repo não é alterado",
            "Un worktree à part, sur sa propre branche : le dépôt n'est pas modifié",
            "Ein eigener Worktree auf einem eigenen Branch: das Repo bleibt unberührt",
        ],
    ),
    (
        "Te espera",
        [
            "Waiting for you",
            "Esperando você",
            "Attend votre réponse",
            "Wartet auf dich",
        ],
    ),
    ("Terminó", ["Finished", "Terminou", "Terminé", "Fertig"]),
    (
        "Falló (código {codigo})",
        [
            "Failed (code {codigo})",
            "Falhou (código {codigo})",
            "Échoué (code {codigo})",
            "Fehlgeschlagen (Code {codigo})",
        ],
    ),
    (
        "En marcha",
        ["Running", "Em execução", "En marche", "Läuft"],
    ),
    ("prueba", ["test", "teste", "essai", "Test"]),
    (
        "Ponle un nombre.",
        [
            "Give it a name.",
            "Dê um nome.",
            "Donnez-lui un nom.",
            "Gib ihm einen Namen.",
        ],
    ),
    (
        "Ya tienes un agente con ese nombre o id: «{nombre}».",
        [
            "You already have an agent with that name or id: «{nombre}».",
            "Você já tem um agente com esse nome ou id: «{nombre}».",
            "Vous avez déjà un agent avec ce nom ou cet id : «{nombre}».",
            "Du hast bereits einen Agenten mit diesem Namen oder dieser ID: «{nombre}».",
        ],
    ),
    (
        "Escribe el comando que abre el agente.",
        [
            "Write the command that opens the agent.",
            "Escreva o comando que abre o agente.",
            "Écrivez la commande qui ouvre l'agent.",
            "Schreib den Befehl, der den Agenten öffnet.",
        ],
    ),
    (
        "Hay un agente conocido con ese nombre: otro nombre evita confundirlos.",
        [
            "There is a known agent with that name: another name avoids confusing them.",
            "Há um agente conhecido com esse nome: outro nome evita confusões.",
            "Il existe un agent connu avec ce nom : un autre nom évite de les confondre.",
            "Es gibt einen bekannten Agenten mit diesem Namen: ein anderer Name verhindert Verwechslungen.",
        ],
    ),
    (
        "Di para qué tareas conviene: con eso elige el planificador.",
        [
            "Say which tasks it suits: the planner chooses with that.",
            "Diga para quais tarefas ele serve: o planejador escolhe com base nisso.",
            "Dites à quelles tâches il convient : le planificateur choisit à partir de cela.",
            "Sag, für welche Aufgaben er geeignet ist: danach wählt der Planer.",
        ],
    ),
    (
        "Escribe la plantilla para el orquestador.",
        [
            "Write the template for the orchestrator.",
            "Escreva o modelo para o orquestrador.",
            "Écrivez le modèle pour l'orchestrateur.",
            "Schreib die Vorlage für den Orchestrator.",
        ],
    ),
    (
        "La plantilla no tiene {prompt}: el prompt se agregará al final.",
        [
            "The template has no {prompt}: the prompt will be added at the end.",
            "O modelo não tem {prompt}: o prompt será adicionado no final.",
            "Le modèle n'a pas de {prompt} : le prompt sera ajouté à la fin.",
            "Die Vorlage hat kein {prompt}: der Prompt wird ans Ende gehängt.",
        ],
    ),
    (
        "Ya tienes un [[executor]] con el id «{id}», que taparía a este agente.",
        [
            "You already have an [[executor]] with the id «{id}», which would hide this agent.",
            "Você já tem um [[executor]] com o id «{id}», que taparia este agente.",
            "Vous avez déjà un [[executor]] avec l'id «{id}», qui masquerait cet agent.",
            "Du hast bereits einen [[executor]] mit der ID «{id}», der diesen Agenten verdecken würde.",
        ],
    ),
    (
        "Reemplazará al ejecutor «{id}» que Orion ya ofrece.",
        [
            "Will replace the executor «{id}» that Orion already offers.",
            "Vai substituir o executor «{id}» que o Orion já oferece.",
            "Remplacera l'exécuteur «{id}» que propose déjà Orion.",
            "Ersetzt den Executor «{id}», den Orion bereits anbietet.",
        ],
    ),
    (
        "Probando {name}. Para guardarlo, vuelve a Configuración → Agentes.",
        [
            "Testing {name}. To save it, go back to Settings → Agents.",
            "Testando {name}. Para salvá-lo, volte a Configurações → Agentes.",
            "Test de {name} en cours. Pour l'enregistrer, revenez à Paramètres → Agents.",
            "Teste {name}. Zum Speichern zurück zu Einstellungen → Agenten.",
        ],
    ),
    (
        "Sumar los agentes instalados",
        [
            "Add installed agents",
            "Somar os agentes instalados",
            "Ajouter les agents installés",
            "Installierte Agenten hinzufügen",
        ],
    ),
    (
        "El orquestador también reparte tareas entre los agentes que ya tienes instalados",
        [
            "The orchestrator also hands out tasks to the agents you already have installed",
            "O orquestrador também distribui tarefas entre os agentes que você já tem instalados",
            "L'orchestrateur répartit aussi des tâches entre les agents que vous avez déjà installés",
            "Der Orchestrator verteilt Aufgaben auch an die Agenten, die du bereits installiert hast",
        ],
    ),
    (
        "Subtareas simples",
        [
            "Simple subtasks",
            "Subtarefas simples",
            "Sous-tâches simples",
            "Einfache Teilaufgaben",
        ],
    ),
    (
        "Textos, tests puntuales y cambios acotados",
        [
            "Text, one-off tests and small changes",
            "Textos, testes pontuais e mudanças pequenas",
            "Textes, tests ponctuels et petites modifications",
            "Texte, einzelne Tests und kleine Änderungen",
        ],
    ),
    (
        "Subtareas complejas",
        [
            "Complex subtasks",
            "Subtarefas complexas",
            "Sous-tâches complexes",
            "Komplexe Teilaufgaben",
        ],
    ),
    (
        "Diseño, arquitectura y problemas difíciles",
        [
            "Design, architecture and hard problems",
            "Design, arquitetura e problemas difíceis",
            "Conception, architecture et problèmes difficiles",
            "Design, Architektur und schwierige Probleme",
        ],
    ),
    (
        "Lo elige el planificador",
        [
            "The planner chooses",
            "Quem escolhe é o planejador",
            "Le planificateur choisit",
            "Der Planer wählt",
        ],
    ),
    (
        "Agentes instalados",
        [
            "Installed agents",
            "Agentes instalados",
            "Agents installés",
            "Installierte Agenten",
        ],
    ),
    (
        "No encontré ningún agente instalado.",
        [
            "I didn't find any installed agent.",
            "Não encontrei nenhum agente instalado.",
            "Je n'ai trouvé aucun agent installé.",
            "Ich habe keinen installierten Agenten gefunden.",
        ],
    ),
    (
        "Otros agentes compatibles ({n})",
        [
            "Other compatible agents ({n})",
            "Outros agentes compatíveis ({n})",
            "Autres agents compatibles ({n})",
            "Weitere kompatible Agenten ({n})",
        ],
    ),
    (
        "Instalación rota: falta {ruta}",
        [
            "Broken installation: missing {ruta}",
            "Instalação quebrada: falta {ruta}",
            "Installation cassée : manque {ruta}",
            "Defekte Installation: fehlt {ruta}",
        ],
    ),
    (
        "Modelos: {modelos}",
        [
            "Models: {modelos}",
            "Modelos: {modelos}",
            "Modèles : {modelos}",
            "Modelle: {modelos}",
        ],
    ),
    (
        "Siempre en el orquestador",
        [
            "Always in the orchestrator",
            "Sempre no orquestrador",
            "Toujours dans l'orchestrateur",
            "Immer im Orchestrator",
        ],
    ),
    (
        "Solo desde la paleta",
        [
            "Only from the palette",
            "Só pela paleta",
            "Seulement depuis la palette",
            "Nur über die Palette",
        ],
    ),
    (
        "Se abre desde la paleta, pero no recibe tareas del orquestador",
        [
            "It opens from the palette, but doesn't receive orchestrator tasks",
            "Abre pela paleta, mas não recebe tarefas do orquestrador",
            "Il s'ouvre depuis la palette, mais ne reçoit pas de tâches de l'orchestrateur",
            "Er öffnet sich über die Palette, bekommt aber keine Aufgaben vom Orchestrator",
        ],
    ),
    (
        "Tu configuración ya define este ejecutor: quítalo abajo para usar el detectado",
        [
            "Your config already defines this executor: remove it below to use the detected one",
            "Sua configuração já define este executor: remova-o abaixo para usar o detectado",
            "Votre configuration définit déjà cet exécuteur : retirez-le ci-dessous pour utiliser celui détecté",
            "Deine Konfiguration definiert diesen Executor bereits: entferne ihn unten, um den erkannten zu verwenden",
        ],
    ),
    (
        "Activa primero «Sumar los agentes instalados»",
        [
            "First turn on «Add installed agents»",
            "Ative primeiro «Somar os agentes instalados»",
            "Activez d'abord «Ajouter les agents installés»",
            "Aktiviere zuerst «Installierte Agenten hinzufügen»",
        ],
    ),
    (
        "Ejecutor «{id}»",
        [
            "Executor «{id}»",
            "Executor «{id}»",
            "Exécuteur «{id}»",
            "Executor «{id}»",
        ],
    ),
    (
        "Codex todavía no guardó su lista de modelos: ábrelo una vez y vuelve. Mientras tanto, el orquestador usa el modelo de su config.toml.",
        [
            "Codex hasn't saved its model list yet: open it once and come back. Meanwhile, the orchestrator uses the model from its config.toml.",
            "O Codex ainda não salvou a lista de modelos: abra-o uma vez e volte. Enquanto isso, o orquestrador usa o modelo do seu config.toml.",
            "Codex n'a pas encore enregistré sa liste de modèles : ouvrez-le une fois et revenez. En attendant, l'orchestrateur utilise le modèle de son config.toml.",
            "Codex hat seine Modellliste noch nicht gespeichert: öffne es einmal und komm zurück. Bis dahin verwendet der Orchestrator das Modell aus seiner config.toml.",
        ],
    ),
    (
        "OpenCode no listó ningún modelo: configura un provider en él (`opencode providers`) y vuelve. Mientras tanto, el orquestador usa el modelo que tenga elegido.",
        [
            "OpenCode listed no models: set up a provider in it (`opencode providers`) and come back. Meanwhile, the orchestrator uses the model it has selected.",
            "O OpenCode não listou nenhum modelo: configure um provider nele (`opencode providers`) e volte. Enquanto isso, o orquestrador usa o modelo que ele tiver escolhido.",
            "OpenCode n'a listé aucun modèle : configurez-y un provider (`opencode providers`) et revenez. En attendant, l'orchestrateur utilise le modèle qu'il a sélectionné.",
            "OpenCode hat keine Modelle aufgelistet: richte darin einen Provider ein (`opencode providers`) und komm zurück. Bis dahin verwendet der Orchestrator das dort gewählte Modell.",
        ],
    ),
    (
        "Antigravity CLI no devolvió modelos: verifica tu sesión con `agy login`.",
        [
            "Antigravity CLI returned no models: check your session with `agy login`.",
            "O Antigravity CLI não retornou modelos: verifique sua sessão com `agy login`.",
            "Antigravity CLI n'a renvoyé aucun modèle : vérifiez votre session avec `agy login`.",
            "Antigravity CLI hat keine Modelle zurückgegeben: prüfe deine Sitzung mit `agy login`.",
        ],
    ),
    (
        "Modelos favoritos: el orquestador recibe solo estos",
        [
            "Favorite models: the orchestrator gets only these",
            "Modelos favoritos: o orquestrador recebe só estes",
            "Modèles favoris : l'orchestrateur ne reçoit que ceux-ci",
            "Lieblingsmodelle: Der Orchestrator erhält nur diese",
        ],
    ),
    (
        "Busca entre {n} modelos",
        [
            "Search {n} models",
            "Busque entre {n} modelos",
            "Cherchez parmi {n} modèles",
            "{n} Modelle durchsuchen",
        ],
    ),
    (
        "Sin favoritos, el orquestador usa el modelo que OpenCode tenga elegido.",
        [
            "With no favorites, the orchestrator uses the model OpenCode has selected.",
            "Sem favoritos, o orquestrador usa o modelo que o OpenCode tiver escolhido.",
            "Sans favoris, l'orchestrateur utilise le modèle sélectionné dans OpenCode.",
            "Ohne Favoriten verwendet der Orchestrator das in OpenCode gewählte Modell.",
        ],
    ),
    (
        "Ningún modelo coincide.",
        [
            "No model matches.",
            "Nenhum modelo corresponde.",
            "Aucun modèle ne correspond.",
            "Kein Modell passt.",
        ],
    ),
    (
        "Quitar de favoritos",
        [
            "Remove from favorites",
            "Remover dos favoritos",
            "Retirer des favoris",
            "Aus den Favoriten entfernen",
        ],
    ),
    (
        "Marcar como favorito",
        [
            "Mark as favorite",
            "Marcar como favorito",
            "Ajouter aux favoris",
            "Als Favorit markieren",
        ],
    ),
    (
        "{n} más: escribe algo más para acotar.",
        [
            "{n} more: type more to narrow it down.",
            "Mais {n}: digite algo mais para filtrar.",
            "{n} de plus : précisez la recherche.",
            "{n} weitere: Gib mehr ein, um einzugrenzen.",
        ],
    ),
    (
        "Modelos que recibe el orquestador",
        [
            "Models the orchestrator receives",
            "Modelos que o orquestrador recebe",
            "Modèles reçus par l'orchestrateur",
            "Modelle, die der Orchestrator erhält",
        ],
    ),
    (
        "Modelos locales de Ollama",
        [
            "Local Ollama models",
            "Modelos locais do Ollama",
            "Modèles locaux Ollama",
            "Lokale Ollama-Modelle",
        ],
    ),
    (
        "Tienes Aider, pero no puede recibir la tarea y seguir interactivo. Para usar estos modelos como ejecutores, instala OpenCode.",
        [
            "You have Aider, but it can't receive the task and stay interactive. To use these models as executors, install OpenCode.",
            "Você tem o Aider, mas ele não pode receber a tarefa e continuar interativo. Para usar estes modelos como executores, instale o OpenCode.",
            "Vous avez Aider, mais il ne peut pas recevoir la tâche et rester interactif. Pour utiliser ces modèles comme exécuteurs, installez OpenCode.",
            "Du hast Aider, aber es kann die Aufgabe nicht annehmen und interaktiv bleiben. Um diese Modelle als Executor zu nutzen, installiere OpenCode.",
        ],
    ),
    (
        "Para usar estos modelos como ejecutores, instala OpenCode.",
        [
            "To use these models as executors, install OpenCode.",
            "Para usar estes modelos como executores, instale o OpenCode.",
            "Pour utiliser ces modèles comme exécuteurs, installez OpenCode.",
            "Um diese Modelle als Executor zu nutzen, installiere OpenCode.",
        ],
    ),
    (
        "Usan OpenCode: configura en él el provider «ollama» y el modelo, y deja Ollama en marcha.",
        [
            "They use OpenCode: configure the «ollama» provider and the model in it, and keep Ollama running.",
            "Usam o OpenCode: configure nele o provider «ollama» e o modelo, e deixe o Ollama em execução.",
            "Ils utilisent OpenCode : configurez-y le provider «ollama» et le modèle, et laissez Ollama en marche.",
            "Sie nutzen OpenCode: konfiguriere darin den Provider «ollama» und das Modell und lass Ollama laufen.",
        ],
    ),
    (
        "Su nombre tiene caracteres que no se admiten",
        [
            "Its name has characters that aren't allowed",
            "O nome tem caracteres não aceitos",
            "Son nom contient des caractères non admis",
            "Der Name enthält nicht erlaubte Zeichen",
        ],
    ),
    (
        "Falta OpenCode",
        [
            "OpenCode is missing",
            "Falta o OpenCode",
            "OpenCode manque",
            "OpenCode fehlt",
        ],
    ),
    ("Agregado", ["Added", "Adicionado", "Ajouté", "Hinzugefügt"]),
    (
        "Agregar como ejecutor",
        [
            "Add as executor",
            "Adicionar como executor",
            "Ajouter comme exécuteur",
            "Als Executor hinzufügen",
        ],
    ),
    (
        "Agregar agente",
        [
            "Add agent",
            "Adicionar agente",
            "Ajouter un agent",
            "Agent hinzufügen",
        ],
    ),
    ("Plantilla", ["Template", "Modelo", "Modèle", "Vorlage"]),
    (
        "Parte de un agente conocido y completa los campos por ti",
        [
            "Starts from a known agent and fills in the fields for you",
            "Parte de um agente conhecido e preenche os campos por você",
            "Part d'un agent connu et remplit les champs à votre place",
            "Startet von einem bekannten Agenten und füllt die Felder für dich aus",
        ],
    ),
    (
        "Personalizado",
        [
            "Custom",
            "Personalizado",
            "Personnalisé",
            "Benutzerdefiniert",
        ],
    ),
    (
        "Como se verá en la paleta y el menú",
        [
            "How it will look in the palette and menu",
            "Como vai aparecer na paleta e no menu",
            "Son affichage dans la palette et le menu",
            "So wird er in der Palette und im Menü angezeigt",
        ],
    ),
    (
        "Mi agente",
        ["My agent", "Meu agente", "Mon agent", "Mein Agent"],
    ),
    ("Comando", ["Command", "Comando", "Commande", "Befehl"]),
    (
        "Lo que se escribe en la shell para abrirlo",
        [
            "What gets typed in the shell to open it",
            "O que é digitado no shell para abri-lo",
            "Ce qui est tapé dans le shell pour l'ouvrir",
            "Was in der Shell eingegeben wird, um ihn zu öffnen",
        ],
    ),
    (
        "Worktree propio",
        [
            "Own worktree",
            "Worktree próprio",
            "Worktree propre",
            "Eigener Worktree",
        ],
    ),
    (
        "Trabaja en su propia rama y carpeta, sin tocar la tuya",
        [
            "Works on its own branch and folder, without touching yours",
            "Trabalha na sua própria branch e pasta, sem mexer na sua",
            "Travaille sur sa propre branche et son propre dossier, sans toucher au vôtre",
            "Arbeitet auf eigenem Branch und Ordner, ohne deinen anzutasten",
        ],
    ),
    (
        "Usar en el orquestador",
        [
            "Use in the orchestrator",
            "Usar no orquestrador",
            "Utiliser dans l'orchestrateur",
            "Im Orchestrator verwenden",
        ],
    ),
    (
        "El orquestador puede darle partes de una tarea",
        [
            "The orchestrator can give it parts of a task",
            "O orquestrador pode dar a ele partes de uma tarefa",
            "L'orchestrateur peut lui confier des parties d'une tâche",
            "Der Orchestrator kann ihm Teile einer Aufgabe geben",
        ],
    ),
    (
        "Para qué sirve",
        [
            "What it's for",
            "Para que serve",
            "À quoi il sert",
            "Wofür er dient",
        ],
    ),
    (
        "Le llega al planificador (use_for)",
        [
            "The planner receives it (use_for)",
            "Chega ao planejador (use_for)",
            "Il est transmis au planificateur (use_for)",
            "Wird an den Planer übergeben (use_for)",
        ],
    ),
    (
        "programar y escribir tests",
        [
            "coding and writing tests",
            "programar e escrever testes",
            "programmer et écrire des tests",
            "programmieren und Tests schreiben",
        ],
    ),
    (
        "Plantilla con {prompt}",
        [
            "Template with {prompt}",
            "Modelo com {prompt}",
            "Modèle avec {prompt}",
            "Vorlage mit {prompt}",
        ],
    ),
    (
        "Modo interactivo; que termine con commit",
        [
            "Interactive mode; it should finish with a commit",
            "Modo interativo; que termine com commit",
            "Mode interactif ; il doit se terminer par un commit",
            "Interaktiver Modus; er soll mit einem Commit enden",
        ],
    ),
    (
        "⚠ El orquestador no encuentra `{programa}` (el de la plantilla).",
        [
            "⚠ The orchestrator can't find `{programa}` (the template's one).",
            "⚠ O orquestrador não encontra `{programa}` (o do modelo).",
            "⚠ L'orchestrateur ne trouve pas `{programa}` (celui du modèle).",
            "⚠ Der Orchestrator findet `{programa}` nicht (das aus der Vorlage).",
        ],
    ),
    (
        "Abre una pestaña en la carpeta actual y cierra esta ventana. Donde diga {prompt} va «{texto}».",
        [
            "Opens a tab in the current folder and closes this window. Where it says {prompt}, «{texto}» goes.",
            "Abre uma aba na pasta atual e fecha esta janela. Onde disser {prompt}, vai «{texto}».",
            "Ouvre un onglet dans le dossier actuel et ferme cette fenêtre. À l'endroit de {prompt} ira «{texto}».",
            "Öffnet einen Tab im aktuellen Ordner und schließt dieses Fenster. Wo {prompt} steht, kommt «{texto}» hin.",
        ],
    ),
    (
        "«{name}» guardado",
        [
            "«{name}» saved",
            "«{name}» salvo",
            "«{name}» enregistré",
            "«{name}» gespeichert",
        ],
    ),
    (
        "✔ Programa encontrado: {ruta}",
        [
            "✔ Program found: {ruta}",
            "✔ Programa encontrado: {ruta}",
            "✔ Programme trouvé : {ruta}",
            "✔ Programm gefunden: {ruta}",
        ],
    ),
    (
        "⚠ `{programa}` está roto: falta {ruta}",
        [
            "⚠ `{programa}` is broken: missing {ruta}",
            "⚠ `{programa}` está quebrado: falta {ruta}",
            "⚠ `{programa}` est cassé : manque {ruta}",
            "⚠ `{programa}` ist defekt: {ruta} fehlt",
        ],
    ),
    (
        "⚠ No encuentro `{programa}`.",
        [
            "⚠ I can't find `{programa}`.",
            "⚠ Não encontro `{programa}`.",
            "⚠ Je ne trouve pas `{programa}`.",
            "⚠ `{programa}` nicht gefunden.",
        ],
    ),
    (
        "Todavía no agregaste ninguno.",
        [
            "You haven't added any yet.",
            "Você ainda não adicionou nenhum.",
            "Vous n'en avez pas encore ajouté.",
            "Du hast noch keinen hinzugefügt.",
        ],
    ),
    (
        "\nTambién en el orquestador",
        [
            "\nAlso in the orchestrator",
            "\nTambém no orquestrador",
            "\nAussi dans l'orchestrateur",
            "\nAuch im Orchestrator",
        ],
    ),
    (
        "Tus ejecutores del orquestador",
        [
            "Your orchestrator executors",
            "Seus executores do orquestrador",
            "Vos exécuteurs de l'orchestrateur",
            "Deine Executor des Orchestrators",
        ],
    ),
    (
        "Cuando un comando falla, pregúntale qué pasó",
        [
            "When a command fails, ask it what happened",
            "Quando um comando falha, pergunte a ele o que aconteceu",
            "Quand une commande échoue, demandez-lui ce qui s'est passé",
            "Wenn ein Befehl fehlschlägt, frag ihn, was passiert ist",
        ],
    ),
    (
        "Escribe el arreglo en la línea, sin ejecutarlo",
        [
            "Writes the fix on the line, without running it",
            "Escreve a correção na linha, sem executá-la",
            "Écrit le correctif sur la ligne, sans l'exécuter",
            "Schreibt die Korrektur in die Zeile, ohne sie auszuführen",
        ],
    ),
    (
        "Descarta la sugerencia",
        [
            "Dismisses the suggestion",
            "Descarta a sugestão",
            "Ignore la suggestion",
            "Verwirft den Vorschlag",
        ],
    ),
    (
        "Activar el asistente",
        [
            "Turn on the assistant",
            "Ativar o assistente",
            "Activer l'assistant",
            "Assistenten aktivieren",
        ],
    ),
    (
        "Cuando un comando falla, te ofrece preguntarle a un modelo qué pasó. Viene apagado",
        [
            "When a command fails, it offers to ask a model what happened. It starts off",
            "Quando um comando falha, oferece perguntar a um modelo o que aconteceu. Vem desligado",
            "Quand une commande échoue, il propose de demander à un modèle ce qui s'est passé. Désactivé par défaut",
            "Wenn ein Befehl fehlschlägt, bietet er an, ein Modell zu fragen, was passiert ist. Ist standardmäßig aus",
        ],
    ),
    (
        "Proveedor",
        ["Provider", "Provedor", "Fournisseur", "Anbieter"],
    ),
    (
        "Ollama corre en tu equipo; el resto, en la nube",
        [
            "Ollama runs on your machine; the rest run in the cloud",
            "O Ollama roda no seu computador; os demais, na nuvem",
            "Ollama tourne sur votre machine ; les autres dans le cloud",
            "Ollama läuft auf deinem Rechner; die übrigen in der Cloud",
        ],
    ),
    (
        "Compatible con OpenAI",
        [
            "OpenAI-compatible",
            "Compatível com OpenAI",
            "Compatible OpenAI",
            "OpenAI-kompatibel",
        ],
    ),
    (
        "Vacía = Ollama en este equipo",
        [
            "Empty = Ollama on this machine",
            "Vazio = Ollama neste computador",
            "Vide = Ollama sur cette machine",
            "Leer = Ollama auf diesem Rechner",
        ],
    ),
    (
        "Sin /chat/completions: Orion lo agrega",
        [
            "Without /chat/completions: Orion adds it",
            "Sem /chat/completions: o Orion o acrescenta",
            "Sans /chat/completions : Orion l'ajoute",
            "Ohne /chat/completions: Orion fügt es hinzu",
        ],
    ),
    (
        "URL de la API",
        ["API URL", "URL da API", "URL de l'API", "API-URL"],
    ),
    (
        "Vacía = sin clave (servidores locales)",
        [
            "Empty = no key (local servers)",
            "Vazio = sem chave (servidores locais)",
            "Vide = sans clé (serveurs locaux)",
            "Leer = kein Schlüssel (lokale Server)",
        ],
    ),
    (
        "Variable con la clave",
        [
            "Key variable",
            "Variável da chave",
            "Variable de la clé",
            "Schlüssel-Variable",
        ],
    ),
    (
        "{nombre} está definida",
        [
            "{nombre} is set",
            "{nombre} está definida",
            "{nombre} est définie",
            "{nombre} ist gesetzt",
        ],
    ),
    (
        "Se busca {nombre} en tu shell al preguntar",
        [
            "{nombre} is looked up in your shell when asking",
            "{nombre} é buscada no seu shell ao perguntar",
            "{nombre} est recherchée dans votre shell lors de la requête",
            "{nombre} wird beim Fragen in deiner Shell gesucht",
        ],
    ),
    (
        "{nombre} no está definida: créala y reinicia Orion",
        [
            "{nombre} is not set: create it and restart Orion",
            "{nombre} não está definida: crie-a e reinicie o Orion",
            "{nombre} n'est pas définie : créez-la et redémarrez Orion",
            "{nombre} ist nicht gesetzt: lege sie an und starte Orion neu",
        ],
    ),
    (
        "La clave no se guarda en config.toml: va en una variable de entorno (ej. export DEEPSEEK_API_KEY=… en tu ~/.zshrc).",
        [
            "The key isn't saved in config.toml: it goes in an environment variable (e.g. export DEEPSEEK_API_KEY=… in your ~/.zshrc).",
            "A chave não é salva no config.toml: ela vai em uma variável de ambiente (ex.: export DEEPSEEK_API_KEY=… no seu ~/.zshrc).",
            "La clé n'est pas enregistrée dans config.toml : elle va dans une variable d'environnement (ex. export DEEPSEEK_API_KEY=… dans votre ~/.zshrc).",
            "Der Schlüssel wird nicht in config.toml gespeichert: er kommt in eine Umgebungsvariable (z. B. export DEEPSEEK_API_KEY=… in deiner ~/.zshrc).",
        ],
    ),
    (
        "Descarga uno con: ollama pull qwen2.5-coder",
        [
            "Download one with: ollama pull qwen2.5-coder",
            "Baixe um com: ollama pull qwen2.5-coder",
            "Téléchargez-en un avec : ollama pull qwen2.5-coder",
            "Lade eines herunter mit: ollama pull qwen2.5-coder",
        ],
    ),
    (
        "Uno de los que tienes descargados",
        [
            "One of the ones you have downloaded",
            "Um dos que você tem baixados",
            "Un de ceux que vous avez téléchargés",
            "Eines der Modelle, die du heruntergeladen hast",
        ],
    ),
    (
        "El nombre que usa la API (ej. deepseek-chat)",
        [
            "The name the API uses (e.g. deepseek-chat)",
            "O nome que a API usa (ex.: deepseek-chat)",
            "Le nom utilisé par l'API (ex. deepseek-chat)",
            "Der Name, den die API verwendet (z. B. deepseek-chat)",
        ],
    ),
    (
        "Elige uno",
        ["Choose one", "Escolha um", "Choisissez-en un", "Wähle eins"],
    ),
    (
        "Con un proveedor en la nube, el comando que falló, tu carpeta y las últimas {lineas} líneas de su salida salen de tu equipo. Orion tapa los secretos obvios (API_KEY=…, tokens, Authorization), pero no todos.",
        [
            "With a cloud provider, the failed command, your folder and the last {lineas} lines of its output leave your machine. Orion hides obvious secrets (API_KEY=…, tokens, Authorization), but not all of them.",
            "Com um provedor na nuvem, o comando que falhou, sua pasta e as últimas {lineas} linhas da saída saem do seu computador. O Orion oculta os segredos óbvios (API_KEY=…, tokens, Authorization), mas não todos.",
            "Avec un fournisseur cloud, la commande en échec, votre dossier et les {lineas} dernières lignes de sa sortie quittent votre machine. Orion masque les secrets évidents (API_KEY=…, tokens, Authorization), mais pas tous.",
            "Bei einem Cloud-Anbieter verlassen der fehlgeschlagene Befehl, dein Ordner und die letzten {lineas} Zeilen seiner Ausgabe deinen Rechner. Orion verbirgt offensichtliche Geheimnisse (API_KEY=…, Tokens, Authorization), aber nicht alle.",
        ],
    ),
    (
        "Líneas de salida",
        [
            "Output lines",
            "Linhas de saída",
            "Lignes de sortie",
            "Ausgabezeilen",
        ],
    ),
    (
        "Cuántas líneas del final del error ve el modelo: más contexto, más tokens",
        [
            "How many lines from the end of the error the model sees: more context, more tokens",
            "Quantas linhas do final do erro o modelo vê: mais contexto, mais tokens",
            "Combien de lignes de la fin de l'erreur voit le modèle : plus de contexte, plus de tokens",
            "Wie viele Zeilen vom Ende des Fehlers das Modell sieht: mehr Kontext, mehr Tokens",
        ],
    ),
    (
        "Preguntar sin que lo pidas",
        [
            "Ask without being asked",
            "Perguntar sem você pedir",
            "Demander sans que vous le demandiez",
            "Ohne Aufforderung fragen",
        ],
    ),
    (
        "Al fallar un comando le pregunta enseguida, sin esperar a que aprietes {tecla}",
        [
            "When a command fails, it asks right away, without waiting for you to press {tecla}",
            "Quando um comando falha, ele pergunta na hora, sem esperar você apertar {tecla}",
            "Quand une commande échoue, il demande tout de suite, sans attendre que vous appuyiez sur {tecla}",
            "Wenn ein Befehl fehlschlägt, fragt er sofort nach, ohne dass du {tecla} drücken musst",
        ],
    ),
    (
        "Preguntando…",
        ["Asking…", "Perguntando…", "Interrogation…", "Frage läuft…"],
    ),
    (
        "Manda una pregunta corta al modelo",
        [
            "Send a short question to the model",
            "Envie uma pergunta curta ao modelo",
            "Envoyez une courte question au modèle",
            "Schick dem Modell eine kurze Frage",
        ],
    ),
    (
        "Escribe un número entero mayor que cero.",
        [
            "Enter a whole number greater than zero.",
            "Escreva um número inteiro maior que zero.",
            "Saisissez un nombre entier supérieur à zéro.",
            "Gib eine ganze Zahl größer als null ein.",
        ],
    ),
    (
        "Escribe un importe mayor que cero, por ejemplo 2,50.",
        [
            "Enter an amount greater than zero, for example 2.50.",
            "Escreva um valor maior que zero, por exemplo 2,50.",
            "Saisissez un montant supérieur à zéro, par exemple 2,50.",
            "Gib einen Betrag größer als null ein, zum Beispiel 2,50.",
        ],
    ),
    (
        "Topes diarios",
        [
            "Daily limits",
            "Limites diários",
            "Plafonds quotidiens",
            "Tageslimits",
        ],
    ),
    (
        "Cada campo fija un máximo diario. Déjalo vacío para que ese consumo quede sin tope.",
        [
            "Each field sets a daily maximum. Leave it empty so that usage has no limit.",
            "Cada campo define um máximo diário. Deixe-o vazio para que esse consumo não tenha limite.",
            "Chaque champ fixe un maximum quotidien. Laissez-le vide pour que cette consommation n'ait pas de plafond.",
            "Jedes Feld legt ein tägliches Maximum fest. Leer lassen, damit dieser Verbrauch kein Limit hat.",
        ],
    ),
    (
        "Tokens acepta un entero como 1000000. USD acepta un importe como 5,50.",
        [
            "Tokens accepts a whole number like 1000000. USD accepts an amount like 5.50.",
            "Tokens aceita um inteiro, como 1000000. USD aceita um valor, como 5,50.",
            "Tokens accepte un entier comme 1000000. USD accepte un montant comme 5,50.",
            "Tokens akzeptiert eine ganze Zahl wie 1000000. USD akzeptiert einen Betrag wie 5,50.",
        ],
    ),
    (
        "El total suma ambas herramientas. Orion avisa al usar el 80 % y el 100 % de cada tope. Los agentes pueden seguir trabajando.",
        [
            "The total adds up both tools. Orion warns when you use 80% and 100% of each limit. Agents can keep working.",
            "O total soma as duas ferramentas. O Orion avisa ao usar 80 % e 100 % de cada limite. Os agentes podem continuar trabalhando.",
            "Le total additionne les deux outils. Orion prévient à 80 % et à 100 % de chaque plafond. Les agents peuvent continuer à travailler.",
            "Die Summe addiert beide Werkzeuge. Orion warnt bei 80 % und 100 % jedes Limits. Die Agenten können weiterarbeiten.",
        ],
    ),
    ("Alcance", ["Scope", "Escopo", "Portée", "Umfang"]),
    (
        "El costo en USD se estima con los precios disponibles.",
        [
            "The USD cost is estimated from the available prices.",
            "O custo em USD é estimado com os preços disponíveis.",
            "Le coût en USD est estimé à partir des prix disponibles.",
            "Die Kosten in USD werden anhand der verfügbaren Preise geschätzt.",
        ],
    ),
    (
        "Guardar topes",
        [
            "Save limits",
            "Salvar limites",
            "Enregistrer les plafonds",
            "Limits speichern",
        ],
    ),
    (
        "Deshacer cambios",
        [
            "Undo changes",
            "Desfazer alterações",
            "Annuler les modifications",
            "Änderungen verwerfen",
        ],
    ),
    (
        "Topes guardados.",
        [
            "Limits saved.",
            "Limites salvos.",
            "Plafonds enregistrés.",
            "Limits gespeichert.",
        ],
    ),
    (
        "No se pudieron guardar los topes ({error}).",
        [
            "The limits couldn't be saved ({error}).",
            "Não foi possível salvar os limites ({error}).",
            "Impossible d'enregistrer les plafonds ({error}).",
            "Die Limits konnten nicht gespeichert werden ({error}).",
        ],
    ),
    (
        "Sin tope",
        ["No limit", "Sem limite", "Sans plafond", "Kein Limit"],
    ),
    (
        "Consumo de hoy",
        [
            "Today's usage",
            "Consumo de hoje",
            "Consommation du jour",
            "Heutiger Verbrauch",
        ],
    ),
    (
        "Ver modelos",
        [
            "View models",
            "Ver modelos",
            "Voir les modèles",
            "Modelle ansehen",
        ],
    ),
    (
        "Todavía no hay consumo registrado hoy.",
        [
            "No usage recorded today yet.",
            "Ainda não há consumo registrado hoje.",
            "Aucune consommation enregistrée aujourd'hui pour l'instant.",
            "Heute ist noch kein Verbrauch erfasst.",
        ],
    ),
    ("Modelos", ["Models", "Modelos", "Modèles", "Modelle"]),
    (
        "Selecciona un modelo para ver su consumo.",
        [
            "Select a model to see its usage.",
            "Selecione um modelo para ver seu consumo.",
            "Sélectionnez un modèle pour voir sa consommation.",
            "Wähle ein Modell, um seinen Verbrauch zu sehen.",
        ],
    ),
    ("Tokens", ["Tokens", "Tokens", "Tokens", "Tokens"]),
    (
        "Costo (USD)",
        ["Cost (USD)", "Custo (USD)", "Coût (USD)", "Kosten (USD)"],
    ),
    (
        "Sin precio",
        ["No price", "Sem preço", "Sans prix", "Kein Preis"],
    ),
    (
        "Ver consumo de {nombre}. {cantidad} tokens. {costo}",
        [
            "View usage of {nombre}. {cantidad} tokens. {costo}",
            "Ver consumo de {nombre}. {cantidad} tokens. {costo}",
            "Voir la consommation de {nombre}. {cantidad} tokens. {costo}",
            "Verbrauch von {nombre} ansehen. {cantidad} Tokens. {costo}",
        ],
    ),
    (
        "— indica que el modelo no tiene un precio disponible.",
        [
            "— means the model has no available price.",
            "— indica que o modelo não tem preço disponível.",
            "— indique que le modèle n'a pas de prix disponible.",
            "— bedeutet, dass für das Modell kein Preis verfügbar ist.",
        ],
    ),
    (
        "El costo de estos modelos no está disponible.",
        [
            "The cost of these models isn't available.",
            "O custo desses modelos não está disponível.",
            "Le coût de ces modèles n'est pas disponible.",
            "Die Kosten dieser Modelle sind nicht verfügbar.",
        ],
    ),
    (
        "Categoría",
        ["Category", "Categoria", "Catégorie", "Kategorie"],
    ),
    (
        "% del total",
        [
            "% of total",
            "% do total",
            "% du total",
            "% der Gesamtsumme",
        ],
    ),
    (
        "{parte}. {cantidad} tokens. {porcion} del total.",
        [
            "{parte}. {cantidad} tokens. {porcion} of the total.",
            "{parte}. {cantidad} tokens. {porcion} do total.",
            "{parte}. {cantidad} tokens. {porcion} du total.",
            "{parte}. {cantidad} Tokens. {porcion} der Gesamtsumme.",
        ],
    ),
    (
        "Este modelo no tiene consumo registrado hoy.",
        [
            "This model has no usage recorded today.",
            "Este modelo não tem consumo registrado hoje.",
            "Ce modèle n'a aucune consommation enregistrée aujourd'hui.",
            "Für dieses Modell ist heute kein Verbrauch erfasst.",
        ],
    ),
    (
        "Configurar topes",
        [
            "Set limits",
            "Configurar limites",
            "Définir les plafonds",
            "Limits festlegen",
        ],
    ),
    (
        "El costo solo incluye los modelos con precio.",
        [
            "The cost only includes models with a price.",
            "O custo inclui só os modelos com preço.",
            "Le coût n'inclut que les modèles avec un prix.",
            "Die Kosten umfassen nur Modelle mit Preis.",
        ],
    ),
    (
        "Leyendo el consumo de hoy…",
        [
            "Reading today's usage…",
            "Lendo o consumo de hoje…",
            "Lecture de la consommation du jour…",
            "Heutigen Verbrauch lesen…",
        ],
    ),
    (
        "Cerca del tope",
        [
            "Near the limit",
            "Perto do limite",
            "Proche du plafond",
            "Nahe am Limit",
        ],
    ),
    (
        "Tope alcanzado",
        [
            "Limit reached",
            "Limite atingido",
            "Plafond atteint",
            "Limit erreicht",
        ],
    ),
    (
        "Tokens totales",
        [
            "Total tokens",
            "Tokens totais",
            "Tokens totaux",
            "Tokens gesamt",
        ],
    ),
    (
        "Costo estimado",
        [
            "Estimated cost",
            "Custo estimado",
            "Coût estimé",
            "Geschätzte Kosten",
        ],
    ),
    (
        "Tokens registrados",
        [
            "Recorded tokens",
            "Tokens registrados",
            "Tokens enregistrés",
            "Erfasste Tokens",
        ],
    ),
    (
        "{accion} de {titulo}. {subtitulo}",
        [
            "{accion} of {titulo}. {subtitulo}",
            "{accion} de {titulo}. {subtitulo}",
            "{accion} de {titulo}. {subtitulo}",
            "{accion} von {titulo}. {subtitulo}",
        ],
    ),
    (
        "Por herramienta",
        ["By tool", "Por ferramenta", "Par outil", "Nach Werkzeug"],
    ),
    (
        "Desglose de tokens",
        [
            "Token breakdown",
            "Detalhamento de tokens",
            "Détail des tokens",
            "Token-Aufschlüsselung",
        ],
    ),
    (
        "Anthropic · code.claude.com",
        [
            "Anthropic · code.claude.com",
            "Anthropic · code.claude.com",
            "Anthropic · code.claude.com",
            "Anthropic · code.claude.com",
        ],
    ),
    (
        "Google · npm i -g @google/gemini-cli",
        [
            "Google · npm i -g @google/gemini-cli",
            "Google · npm i -g @google/gemini-cli",
            "Google · npm i -g @google/gemini-cli",
            "Google · npm i -g @google/gemini-cli",
        ],
    ),
    (
        "Google · antigravity.google/docs/cli",
        [
            "Google · antigravity.google/docs/cli",
            "Google · antigravity.google/docs/cli",
            "Google · antigravity.google/docs/cli",
            "Google · antigravity.google/docs/cli",
        ],
    ),
    (
        "OpenAI · npm i -g @openai/codex",
        [
            "OpenAI · npm i -g @openai/codex",
            "OpenAI · npm i -g @openai/codex",
            "OpenAI · npm i -g @openai/codex",
            "OpenAI · npm i -g @openai/codex",
        ],
    ),
    (
        "open source · opencode.ai",
        [
            "open source · opencode.ai",
            "código aberto · opencode.ai",
            "open source · opencode.ai",
            "Open Source · opencode.ai",
        ],
    ),
    (
        "cualquier modelo, incluido DeepSeek · aider.chat",
        [
            "any model, including DeepSeek · aider.chat",
            "qualquer modelo, incluindo DeepSeek · aider.chat",
            "tout modèle, dont DeepSeek · aider.chat",
            "beliebiges Modell, auch DeepSeek · aider.chat",
        ],
    ),
    (
        "Qwen · github.com/QwenLM/qwen-code",
        [
            "Qwen · github.com/QwenLM/qwen-code",
            "Qwen · github.com/QwenLM/qwen-code",
            "Qwen · github.com/QwenLM/qwen-code",
            "Qwen · github.com/QwenLM/qwen-code",
        ],
    ),
    (
        "GitHub · github.com/github/copilot-cli",
        [
            "GitHub · github.com/github/copilot-cli",
            "GitHub · github.com/github/copilot-cli",
            "GitHub · github.com/github/copilot-cli",
            "GitHub · github.com/github/copilot-cli",
        ],
    ),
    (
        "Cursor · cursor.com/docs/cli",
        [
            "Cursor · cursor.com/docs/cli",
            "Cursor · cursor.com/docs/cli",
            "Cursor · cursor.com/docs/cli",
            "Cursor · cursor.com/docs/cli",
        ],
    ),
    (
        "open source · github.com/aaif-goose/goose",
        [
            "open source · github.com/aaif-goose/goose",
            "código aberto · github.com/aaif-goose/goose",
            "open source · github.com/aaif-goose/goose",
            "Open Source · github.com/aaif-goose/goose",
        ],
    ),
    (
        "Moonshot AI · moonshotai.github.io/kimi-cli",
        [
            "Moonshot AI · moonshotai.github.io/kimi-cli",
            "Moonshot AI · moonshotai.github.io/kimi-cli",
            "Moonshot AI · moonshotai.github.io/kimi-cli",
            "Moonshot AI · moonshotai.github.io/kimi-cli",
        ],
    ),
    (
        "modelos locales e integraciones · ollama.com",
        [
            "local models and integrations · ollama.com",
            "modelos locais e integrações · ollama.com",
            "modèles locaux et intégrations · ollama.com",
            "lokale Modelle und Integrationen · ollama.com",
        ],
    ),
    (
        "programar, revisar código y resolver tareas complejas con Claude",
        [
            "coding, reviewing code and solving complex tasks with Claude",
            "programar, revisar código e resolver tarefas complexas com Claude",
            "programmer, relire du code et résoudre des tâches complexes avec Claude",
            "programmieren, Code prüfen und komplexe Aufgaben mit Claude lösen",
        ],
    ),
    (
        "explorar repositorios, programar y revisar código con Gemini",
        [
            "explore repositories, code and review code with Gemini",
            "explorar repositórios, programar e revisar código com Gemini",
            "explorer des dépôts, programmer et relire du code avec Gemini",
            "Repositories erkunden, programmieren und Code mit Gemini prüfen",
        ],
    ),
    (
        "programar, explorar repositorios y revisar código con Antigravity",
        [
            "coding, exploring repositories and reviewing code with Antigravity",
            "programar, explorar repositórios e revisar código com Antigravity",
            "programmer, explorer des dépôts et relire du code avec Antigravity",
            "programmieren, Repositories erkunden und Code mit Antigravity prüfen",
        ],
    ),
    (
        "implementar cambios, depurar y escribir tests con Codex",
        [
            "implement changes, debug and write tests with Codex",
            "implementar mudanças, depurar e escrever testes com Codex",
            "implémenter des modifications, déboguer et écrire des tests avec Codex",
            "Änderungen umsetzen, debuggen und Tests mit Codex schreiben",
        ],
    ),
    (
        "programar con el modelo configurado en OpenCode, incluido DeepSeek",
        [
            "coding with the model configured in OpenCode, including DeepSeek",
            "programar com o modelo configurado no OpenCode, incluindo DeepSeek",
            "programmer avec le modèle configuré dans OpenCode, dont DeepSeek",
            "programmieren mit dem in OpenCode konfigurierten Modell, auch DeepSeek",
        ],
    ),
    (
        "editar código con distintos modelos, incluidos DeepSeek y modelos locales",
        [
            "edit code with different models, including DeepSeek and local models",
            "editar código com diferentes modelos, incluindo DeepSeek e modelos locais",
            "modifier du code avec différents modèles, dont DeepSeek et des modèles locaux",
            "Code mit verschiedenen Modellen bearbeiten, auch DeepSeek und lokale Modelle",
        ],
    ),
    (
        "implementar cambios y tests con Qwen Code",
        [
            "implement changes and tests with Qwen Code",
            "implementar mudanças e testes com Qwen Code",
            "implémenter des modifications et des tests avec Qwen Code",
            "Änderungen und Tests mit Qwen Code umsetzen",
        ],
    ),
    (
        "programar y revisar cambios con GitHub Copilot",
        [
            "coding and reviewing changes with GitHub Copilot",
            "programar e revisar mudanças com GitHub Copilot",
            "programmer et relire des modifications avec GitHub Copilot",
            "programmieren und Änderungen mit GitHub Copilot prüfen",
        ],
    ),
    (
        "implementar, refactorizar y revisar código con Cursor",
        [
            "implement, refactor and review code with Cursor",
            "implementar, refatorar e revisar código com Cursor",
            "implémenter, refactoriser et relire du code avec Cursor",
            "umsetzen, refaktorieren und Code mit Cursor prüfen",
        ],
    ),
    (
        "programar y automatizar tareas con las herramientas configuradas en Goose",
        [
            "coding and automating tasks with the tools configured in Goose",
            "programar e automatizar tarefas com as ferramentas configuradas no Goose",
            "programmer et automatiser des tâches avec les outils configurés dans Goose",
            "programmieren und Aufgaben mit den in Goose konfigurierten Werkzeugen automatisieren",
        ],
    ),
    (
        "programar y automatizar tareas con Kimi",
        [
            "coding and automating tasks with Kimi",
            "programar e automatizar tarefas com Kimi",
            "programmer et automatiser des tâches avec Kimi",
            "programmieren und Aufgaben mit Kimi automatisieren",
        ],
    ),
    (
        "abrir un agente de código conectado a modelos locales de Ollama",
        [
            "open a coding agent connected to local Ollama models",
            "abrir um agente de código conectado a modelos locais do Ollama",
            "ouvrir un agent de code connecté aux modèles locaux d'Ollama",
            "einen Code-Agenten öffnen, der mit lokalen Ollama-Modellen verbunden ist",
        ],
    ),
    (
        "no pude crear {ruta}: {e}",
        [
            "couldn't create {ruta}: {e}",
            "não consegui criar {ruta}: {e}",
            "impossible de créer {ruta} : {e}",
            "{ruta} konnte nicht erstellt werden: {e}",
        ],
    ),
    (
        "no encuentro git ({e})",
        [
            "git not found ({e})",
            "não encontro o git ({e})",
            "git introuvable ({e})",
            "git nicht gefunden ({e})",
        ],
    ),
    (
        "el repo no está en ninguna rama (HEAD suelto)",
        [
            "the repo is not on any branch (detached HEAD)",
            "o repo não está em nenhuma branch (HEAD solto)",
            "le dépôt n'est sur aucune branche (HEAD détaché)",
            "das Repo ist auf keinem Branch (losgelöster HEAD)",
        ],
    ),
    (
        "el agente tiene cambios sin commitear en su worktree",
        [
            "the agent has uncommitted changes in its worktree",
            "o agente tem alterações sem commit no worktree",
            "l'agent a des changements non validés dans son worktree",
            "der Agent hat nicht committete Änderungen in seinem Worktree",
        ],
    ),
    (
        "una pestaña de Orion tiene abierto su worktree",
        [
            "an Orion tab has its worktree open",
            "uma aba do Orion está com o worktree aberto",
            "un onglet d'Orion a son worktree ouvert",
            "ein Orion-Tab hat seinen Worktree geöffnet",
        ],
    ),
    (
        "la rama no tiene commits que fusionar",
        [
            "the branch has no commits to merge",
            "a branch não tem commits para mesclar",
            "la branche n'a aucun commit à fusionner",
            "der Branch hat keine Commits zum Mergen",
        ],
    ),
    (
        "el repo principal tiene cambios sin guardar: guárdalos antes de fusionar",
        [
            "the main repo has uncommitted changes: commit them before merging",
            "o repo principal tem alterações não salvas: salve-as antes de mesclar",
            "le dépôt principal a des changements non enregistrés : enregistrez-les avant de fusionner",
            "das Haupt-Repo hat ungesicherte Änderungen: sichere sie vor dem Mergen",
        ],
    ),
    (
        "conflicto al fusionar, se deshizo la fusión ({e})",
        [
            "merge conflict, the merge was undone ({e})",
            "conflito ao mesclar, a mesclagem foi desfeita ({e})",
            "conflit à la fusion, la fusion a été annulée ({e})",
            "Merge-Konflikt, der Merge wurde rückgängig gemacht ({e})",
        ],
    ),
    (
        "el repo principal tiene cambios sin guardar: guárdalos antes de integrar",
        [
            "the main repo has uncommitted changes: commit them before integrating",
            "o repo principal tem alterações não salvas: salve-as antes de integrar",
            "le dépôt principal a des changements non enregistrés : enregistrez-les avant d'intégrer",
            "das Haupt-Repo hat ungesicherte Änderungen: sichere sie vor dem Integrieren",
        ],
    ),
    (
        "{branch} no entró en {target} (ya entraron {i} de {total}): {e}",
        [
            "{branch} did not get into {target} ({i} of {total} already in): {e}",
            "{branch} não entrou em {target} (já entraram {i} de {total}): {e}",
            "{branch} n'est pas entrée dans {target} ({i} sur {total} déjà intégrées) : {e}",
            "{branch} kam nicht in {target} ({i} von {total} sind schon drin): {e}",
        ],
    ),
    (
        "El repo quedó en {target}; para volver: git checkout {antes}",
        [
            "The repo is now on {target}; to go back: git checkout {antes}",
            "O repo ficou em {target}; para voltar: git checkout {antes}",
            "Le dépôt est resté sur {target} ; pour revenir : git checkout {antes}",
            "Das Repo steht jetzt auf {target}; zurück mit: git checkout {antes}",
        ],
    ),
    (
        "cambió desde que se listó",
        [
            "it changed since it was listed",
            "mudou desde que foi listada",
            "elle a changé depuis qu'elle a été listée",
            "hat sich seit dem Auflisten geändert",
        ],
    ),
    (
        "git no la borró",
        [
            "git did not delete it",
            "o git não a apagou",
            "git ne l'a pas supprimée",
            "git hat ihn nicht gelöscht",
        ],
    ),
    (
        "Quedaron sin borrar:{lista}",
        [
            "Not deleted:{lista}",
            "Ficaram sem apagar:{lista}",
            "Non supprimées :{lista}",
            "Nicht gelöscht:{lista}",
        ],
    ),
    (
        "no pude abrir {name} ({e})",
        [
            "couldn't open {name} ({e})",
            "não consegui abrir {name} ({e})",
            "impossible d'ouvrir {name} ({e})",
            "{name} konnte nicht geöffnet werden ({e})",
        ],
    ),
    (
        "cancelado",
        ["cancelled", "cancelado", "annulé", "abgebrochen"],
    ),
    (
        "{name} falló: {error}",
        [
            "{name} failed: {error}",
            "{name} falhou: {error}",
            "{name} a échoué : {error}",
            "{name} ist fehlgeschlagen: {error}",
        ],
    ),
    (
        "«{comando}» tardó más de {min} min y lo corté: revisa que no se quede esperando algo",
        [
            "“{comando}” took more than {min} min and I stopped it: check that it isn't waiting for something",
            "“{comando}” demorou mais de {min} min e foi interrompido: veja se não fica esperando algo",
            "« {comando} » a dépassé {min} min et a été arrêté : vérifiez qu'il n'attend rien",
            "„{comando}“ dauerte länger als {min} min und wurde abgebrochen: prüfe, ob er auf etwas wartet",
        ],
    ),
    (
        "no pude esperar a «{comando}»: {e}",
        [
            "couldn't wait for “{comando}”: {e}",
            "não consegui esperar “{comando}”: {e}",
            "impossible d'attendre « {comando} » : {e}",
            "auf „{comando}“ konnte nicht gewartet werden: {e}",
        ],
    ),
    (
        "no entendí la respuesta de {name} ({e})",
        [
            "I couldn't understand {name}'s answer ({e})",
            "não entendi a resposta de {name} ({e})",
            "réponse de {name} incompréhensible ({e})",
            "die Antwort von {name} war nicht verständlich ({e})",
        ],
    ),
    (
        "{name} no pudo planificar: {why}",
        [
            "{name} couldn't make the plan: {why}",
            "{name} não conseguiu planejar: {why}",
            "{name} n'a pas pu planifier : {why}",
            "{name} konnte nicht planen: {why}",
        ],
    ),
    (
        "{name} no devolvió un plan",
        [
            "{name} returned no plan",
            "{name} não devolveu um plano",
            "{name} n'a renvoyé aucun plan",
            "{name} hat keinen Plan geliefert",
        ],
    ),
    (
        "el plan vino vacío",
        [
            "the plan came back empty",
            "o plano veio vazio",
            "le plan est vide",
            "der Plan ist leer",
        ],
    ),
    (
        "el plan pidió un ejecutor desconocido: {id}",
        [
            "the plan asked for an unknown executor: {id}",
            "o plano pediu um executor desconhecido: {id}",
            "le plan demande un exécuteur inconnu : {id}",
            "der Plan verlangt einen unbekannten Ausführer: {id}",
        ],
    ),
    (
        "el plan dice que «{titulo}» (subtarea {i}) va después de la {otra}: solo puede depender de subtareas anteriores",
        [
            "the plan says “{titulo}” (subtask {i}) goes after {otra}: it can only depend on earlier subtasks",
            "o plano diz que “{titulo}” (subtarefa {i}) vem depois da {otra}: só pode depender de subtarefas anteriores",
            "le plan place « {titulo} » (sous-tâche {i}) après la {otra} : elle ne peut dépendre que de sous-tâches précédentes",
            "laut Plan kommt „{titulo}“ (Teilaufgabe {i}) nach {otra}: sie darf nur von früheren abhängen",
        ],
    ),
    (
        "no pude fusionar {branch}: {e}",
        [
            "couldn't merge {branch}: {e}",
            "não consegui mesclar {branch}: {e}",
            "impossible de fusionner {branch} : {e}",
            "{branch} konnte nicht gemergt werden: {e}",
        ],
    ),
    (
        "no pude correr «{comando}»: {e}",
        [
            "couldn't run “{comando}”: {e}",
            "não consegui executar “{comando}”: {e}",
            "impossible d'exécuter « {comando} » : {e}",
            "„{comando}“ konnte nicht ausgeführt werden: {e}",
        ],
    ),
    (
        "la instalación de {name} está rota (falta {archivo}): reinstálala",
        [
            "the {name} installation is broken ({archivo} is missing): reinstall it",
            "a instalação de {name} está quebrada (falta {archivo}): reinstale",
            "l'installation de {name} est cassée ({archivo} manque) : réinstallez-la",
            "die Installation von {name} ist defekt ({archivo} fehlt): installiere neu",
        ],
    ),
    (
        "no encuentro {name} (`{binario}`)",
        [
            "{name} not found (`{binario}`)",
            "não encontro {name} (`{binario}`)",
            "{name} introuvable (`{binario}`)",
            "{name} nicht gefunden (`{binario}`)",
        ],
    ),
    (
        "Con varios agentes, cada uno necesita su rama",
        [
            "With several agents, each one needs its own branch",
            "Com vários agentes, cada um precisa da própria branch",
            "Avec plusieurs agents, chacun a besoin de sa branche",
            "Bei mehreren Agenten braucht jeder seinen eigenen Branch",
        ],
    ),
    (
        "Revisar «{title}»",
        [
            "Review «{title}»",
            "Revisar «{title}»",
            "Relire «{title}»",
            "«{title}» prüfen",
        ],
    ),
    (
        "Volver al plan (Esc)",
        [
            "Back to the plan (Esc)",
            "Voltar ao plano (Esc)",
            "Revenir au plan (Échap)",
            "Zurück zum Plan (Esc)",
        ],
    ),
    (
        "No pasó la comprobación",
        [
            "Did not pass the check",
            "Não passou na verificação",
            "N'a pas passé la vérification",
            "Prüfung nicht bestanden",
        ],
    ),
    (
        "Commits ({n})",
        [
            "Commits ({n})",
            "Commits ({n})",
            "Commits ({n})",
            "Commits ({n})",
        ],
    ),
    (
        "Archivos ({n})",
        [
            "Files ({n})",
            "Arquivos ({n})",
            "Fichiers ({n})",
            "Dateien ({n})",
        ],
    ),
    (
        "Su rama no cambia ningún archivo respecto de donde partió",
        [
            "Its branch changes no files compared to where it started",
            "Sua branch não muda nenhum arquivo em relação ao ponto de partida",
            "Sa branche ne modifie aucun fichier par rapport à son point de départ",
            "Sein Branch ändert keine Datei gegenüber seinem Ausgangspunkt",
        ],
    ),
    (
        "Revisar cambios",
        [
            "Review changes",
            "Revisar mudanças",
            "Relire les modifications",
            "Änderungen prüfen",
        ],
    ),
    (
        "Abre sus commits y el diff de cada archivo",
        [
            "Opens its commits and the diff of each file",
            "Abre seus commits e o diff de cada arquivo",
            "Ouvre ses commits et le diff de chaque fichier",
            "Öffnet seine Commits und den Diff jeder Datei",
        ],
    ),
    (
        "Pueden chocar",
        [
            "May clash",
            "Podem colidir",
            "Risque de conflit",
            "Können kollidieren",
        ],
    ),
    (
        "Estas subtareas cambian el mismo archivo al mismo tiempo. Encadenar hace que cada una espere a la anterior.",
        [
            "These subtasks change the same file at the same time. Chaining makes each one wait for the previous one.",
            "Estas subtarefas alteram o mesmo arquivo ao mesmo tempo. Encadear faz cada uma esperar a anterior.",
            "Ces sous-tâches modifient le même fichier en même temps. Les enchaîner fait attendre chacune la précédente.",
            "Diese Teilaufgaben ändern dieselbe Datei gleichzeitig. Verketten lässt jede auf die vorherige warten.",
        ],
    ),
    (
        "lo cambian {lista} a la vez",
        [
            "changed by {lista} at once",
            "alterado por {lista} ao mesmo tempo",
            "modifié par {lista} en même temps",
            "gleichzeitig geändert von {lista}",
        ],
    ),
    (
        "Subtarea",
        ["Subtask", "Subtarefa", "Sous-tâche", "Teilaufgabe"],
    ),
    ("Empieza", ["Starts", "Começa", "Démarre", "Start"]),
    (
        "Puede chocar con",
        [
            "May clash with",
            "Pode colidir com",
            "Risque de conflit avec",
            "Kann kollidieren mit",
        ],
    ),
    ("Ahora", ["Now", "Agora", "En ce moment", "Jetzt"]),
    (
        "Cambios",
        ["Changes", "Alterações", "Modifications", "Änderungen"],
    ),
    ("Tiempo", ["Time", "Tempo", "Durée", "Zeit"]),
    ("Estado", ["Status", "Estado", "État", "Status"]),
    (
        "empiezan juntas",
        [
            "start together",
            "começam juntas",
            "démarrent ensemble",
            "starten gemeinsam",
        ],
    ),
    (
        "empieza sola",
        [
            "starts on its own",
            "começa sozinha",
            "démarre seule",
            "startet von selbst",
        ],
    ),
    (
        "empiezan solas",
        [
            "start on their own",
            "começam sozinhas",
            "démarrent seules",
            "starten von selbst",
        ],
    ),
    (
        "al lanzar",
        ["on launch", "ao lançar", "au lancement", "beim Start"],
    ),
    ("nadie", ["none", "ninguém", "aucune", "keiner"]),
    (
        "encadenadas quedan {orden}",
        [
            "chained: {orden}",
            "encadeadas: {orden}",
            "enchaînées : {orden}",
            "verkettet: {orden}",
        ],
    ),
    (
        "#{n} {titulo} espera tu revisión",
        [
            "#{n} {titulo} is waiting for your review",
            "#{n} {titulo} espera a sua revisão",
            "#{n} {titulo} attend votre relecture",
            "#{n} {titulo} wartet auf deine Prüfung",
        ],
    ),
    (
        "#{n} {titulo} necesita atención",
        [
            "#{n} {titulo} needs attention",
            "#{n} {titulo} precisa de atenção",
            "#{n} {titulo} demande votre attention",
            "#{n} {titulo} braucht Aufmerksamkeit",
        ],
    ),
    (
        "Aprobar sola",
        [
            "Auto-approve",
            "Aprovar sozinha",
            "Approuver seule",
            "Automatisch genehmigen",
        ],
    ),
    (
        "Sus subtareas se aprueban sin esperarte apenas el agente hace commit y termina de contestar, sin cerrarlo, si pasa la comprobación (.orion/check). La que falle queda para revisar y solo detiene a las que dependen de ella.",
        [
            "Its subtasks are approved without waiting for you as soon as the agent commits and finishes replying, without closing it, if it passes the check (.orion/check). One that fails stays up for review and only holds back the ones that depend on it.",
            "Suas subtarefas são aprovadas sem esperar por você assim que o agente faz commit e termina de responder, sem fechá-lo, se passar na verificação (.orion/check). A que falhar fica para revisar e só segura as que dependem dela.",
            "Ses sous-tâches sont approuvées sans vous attendre dès que l'agent fait un commit et finit de répondre, sans le fermer, si elle passe la vérification (.orion/check). Celle qui échoue reste à relire et ne bloque que celles qui en dépendent.",
            "Seine Teilaufgaben werden ohne dich genehmigt, sobald der Agent committet und mit der Antwort fertig ist, ohne ihn zu schließen, wenn sie die Prüfung (.orion/check) besteht. Eine, die scheitert, bleibt zur Prüfung und hält nur die zurück, die von ihr abhängen.",
        ],
    ),
    (
        "«{title}» se aprobó sola (ronda automática)",
        [
            "«{title}» was approved automatically (auto round)",
            "«{title}» foi aprovada sozinha (rodada automática)",
            "«{title}» a été approuvée seule (tour automatique)",
            "«{title}» wurde automatisch genehmigt (automatische Runde)",
        ],
    ),
    (
        "Abre una terminal en su worktree y escribe el comando de .orion/run",
        [
            "Opens a terminal in its worktree and types the command from .orion/run",
            "Abre um terminal no seu worktree e digita o comando de .orion/run",
            "Ouvre un terminal dans son worktree et saisit la commande de .orion/run",
            "Öffnet ein Terminal in seinem Worktree und gibt den Befehl aus .orion/run ein",
        ],
    ),
    (
        "Orion se cerró al restaurar las pestañas la vez anterior: esta vez abre sin ellas",
        [
            "Orion closed while restoring the tabs last time: this time it opens without them",
            "O Orion fechou ao restaurar as abas da última vez: desta vez abre sem elas",
            "Orion s'est fermé en restaurant les onglets la dernière fois : cette fois il s'ouvre sans eux",
            "Orion wurde beim letzten Wiederherstellen der Tabs beendet: diesmal startet es ohne sie",
        ],
    ),
    (
        "{n} pestañas no volvieron: su carpeta ya no existe",
        [
            "{n} tabs did not come back: their folder no longer exists",
            "{n} abas não voltaram: a pasta delas não existe mais",
            "{n} onglets ne sont pas revenus : leur dossier n'existe plus",
            "{n} Tabs kamen nicht zurück: ihr Ordner existiert nicht mehr",
        ],
    ),
    (
        "{agente} estaba trabajando en esta pestaña",
        [
            "{agente} was working in this tab",
            "{agente} estava trabalhando nesta aba",
            "{agente} travaillait dans cet onglet",
            "{agente} hat in diesem Tab gearbeitet",
        ],
    ),
    (
        "Puedes retomar la conversación donde quedó o empezar de cero.",
        [
            "You can resume the conversation where it left off or start from scratch.",
            "Você pode retomar a conversa de onde parou ou começar do zero.",
            "Vous pouvez reprendre la conversation là où elle s'était arrêtée ou repartir de zéro.",
            "Du kannst das Gespräch dort fortsetzen, wo es aufgehört hat, oder neu anfangen.",
        ],
    ),
    (
        "Puedes retomar la última conversación de esta carpeta o empezar de cero.",
        [
            "You can resume the latest conversation in this folder or start from scratch.",
            "Você pode retomar a última conversa desta pasta ou começar do zero.",
            "Vous pouvez reprendre la dernière conversation de ce dossier ou repartir de zéro.",
            "Du kannst das letzte Gespräch in diesem Ordner fortsetzen oder neu anfangen.",
        ],
    ),
    (
        "Esta conversación no se puede retomar desde Orion: puedes empezar de cero.",
        [
            "This conversation can't be resumed from Orion: you can start from scratch.",
            "Esta conversa não pode ser retomada pelo Orion: você pode começar do zero.",
            "Cette conversation ne peut pas être reprise depuis Orion : vous pouvez repartir de zéro.",
            "Dieses Gespräch lässt sich in Orion nicht fortsetzen: du kannst neu anfangen.",
        ],
    ),
    (
        "Retomar no gasta nada hasta tu primer mensaje. Con ese mensaje el modelo vuelve a leer toda la conversación, así que si era larga cuesta bastante más que uno normal.",
        [
            "Resuming costs nothing until your first message. With that message the model reads the whole conversation again, so if it was long it costs much more than a normal one.",
            "Retomar não gasta nada até a sua primeira mensagem. Com essa mensagem o modelo lê a conversa inteira de novo, então se ela era longa custa bem mais que uma normal.",
            "Reprendre ne coûte rien jusqu'à votre premier message. Avec ce message, le modèle relit toute la conversation : si elle était longue, il coûte bien plus qu'un message normal.",
            "Fortsetzen kostet nichts bis zu deiner ersten Nachricht. Mit dieser Nachricht liest das Modell das ganze Gespräch erneut, bei einem langen Gespräch kostet sie also deutlich mehr als eine normale.",
        ],
    ),
    (
        "Retomar la conversación",
        [
            "Resume the conversation",
            "Retomar a conversa",
            "Reprendre la conversation",
            "Gespräch fortsetzen",
        ],
    ),
    (
        "Empezar de cero",
        [
            "Start from scratch",
            "Começar do zero",
            "Repartir de zéro",
            "Neu anfangen",
        ],
    ),
    (
        "Lanza el agente de nuevo, con una conversación vacía",
        [
            "Launches the agent again, with an empty conversation",
            "Inicia o agente de novo, com uma conversa vazia",
            "Relance l'agent, avec une conversation vide",
            "Startet den Agenten neu, mit einem leeren Gespräch",
        ],
    ),
    (
        "Solo la terminal",
        [
            "Just the terminal",
            "Só o terminal",
            "Juste le terminal",
            "Nur das Terminal",
        ],
    ),
    ("Imágenes", ["Images", "Imagens", "Images", "Bilder"]),
    (
        "Documentos",
        ["Documents", "Documentos", "Documents", "Dokumente"],
    ),
    ("Imagen", ["Image", "Imagem", "Image", "Bild"]),
    (
        "Archivo del proyecto",
        [
            "Project file",
            "Arquivo do projeto",
            "Fichier du projet",
            "Projektdatei",
        ],
    ),
    (
        "Carpeta del proyecto",
        [
            "Project folder",
            "Pasta do projeto",
            "Dossier du projet",
            "Projektordner",
        ],
    ),
    (
        "Documento",
        ["Document", "Documento", "Document", "Dokument"],
    ),
    ("Enlace", ["Link", "Link", "Lien", "Link"]),
    (
        "Pega el enlace: un issue, un PR o una página",
        [
            "Paste the link: an issue, a PR or a page",
            "Cole o link: uma issue, um PR ou uma página",
            "Collez le lien : une issue, une PR ou une page",
            "Füge den Link ein: ein Issue, ein PR oder eine Seite",
        ],
    ),
    ("Añadir", ["Add", "Adicionar", "Ajouter", "Hinzufügen"]),
    ("Adjuntar", ["Attach", "Anexar", "Joindre", "Anhängen"]),
    (
        "Imagen o captura",
        [
            "Image or screenshot",
            "Imagem ou captura",
            "Image ou capture",
            "Bild oder Screenshot",
        ],
    ),
    (
        "PNG, JPG o WebP · también se puede pegar",
        [
            "PNG, JPG or WebP · you can also paste it",
            "PNG, JPG ou WebP · também dá para colar",
            "PNG, JPG ou WebP · on peut aussi la coller",
            "PNG, JPG oder WebP · auch per Einfügen",
        ],
    ),
    (
        "El plan lo cita por su ruta",
        [
            "The plan refers to it by its path",
            "O plano o cita pelo caminho",
            "Le plan le cite par son chemin",
            "Der Plan nennt sie über ihren Pfad",
        ],
    ),
    (
        "Los agentes empiezan mirando ahí",
        [
            "The agents start by looking there",
            "Os agentes começam olhando ali",
            "Les agents commencent par regarder là",
            "Die Agenten schauen zuerst dort",
        ],
    ),
    (
        "MD, TXT o PDF de fuera del repo",
        [
            "MD, TXT or PDF from outside the repo",
            "MD, TXT ou PDF de fora do repo",
            "MD, TXT ou PDF hors du dépôt",
            "MD, TXT oder PDF außerhalb des Repos",
        ],
    ),
    (
        "Issue, PR o página de referencia",
        [
            "Issue, PR or reference page",
            "Issue, PR ou página de referência",
            "Issue, PR ou page de référence",
            "Issue, PR oder Referenzseite",
        ],
    ),
    ("ninguno", ["none", "nenhum", "aucun", "keiner"]),
    ("Planifica", ["Planned by", "Planeja", "Planifie", "Plant"]),
    (
        "Analiza el repo y arma el plan, sin cambiar código",
        [
            "Analyzes the repo and builds the plan, without changing code",
            "Analisa o repo e monta o plano, sem mudar código",
            "Analyse le dépôt et construit le plan, sans modifier le code",
            "Analysiert das Repo und erstellt den Plan, ohne Code zu ändern",
        ],
    ),
    ("1 agente", ["1 agent", "1 agente", "1 agent", "1 Agent"]),
    (
        "{n} agentes",
        ["{n} agents", "{n} agentes", "{n} agents", "{n} Agenten"],
    ),
    (
        "Quiénes pueden recibir subtareas",
        [
            "Who can receive subtasks",
            "Quem pode receber subtarefas",
            "Qui peut recevoir des sous-tâches",
            "Wer Teilaufgaben bekommen kann",
        ],
    ),
    (
        "Las ramas del plan salen de la rama actual del repo",
        [
            "The plan's branches start from the repo's current branch",
            "Os branches do plano saem do branch atual do repo",
            "Les branches du plan partent de la branche actuelle du dépôt",
            "Die Branches des Plans gehen vom aktuellen Branch des Repos aus",
        ],
    ),
    (
        "Planes de este proyecto",
        [
            "Plans in this project",
            "Planos deste projeto",
            "Plans de ce projet",
            "Pläne dieses Projekts",
        ],
    ),
    (
        "Las ramas salen de",
        [
            "Branches start from",
            "Os branches saem de",
            "Les branches partent de",
            "Die Branches gehen aus von",
        ],
    ),
    (
        "la rama actual",
        [
            "the current branch",
            "o branch atual",
            "la branche actuelle",
            "dem aktuellen Branch",
        ],
    ),
    (
        "Ver historial en el Grafo",
        [
            "See history in the Graph",
            "Ver histórico no Grafo",
            "Voir l'historique dans le Graphe",
            "Verlauf im Graph ansehen",
        ],
    ),
    (
        "Cada subtarea abre una pestaña con su propia rama. Haz clic en una para editarla, o en un círculo y luego en otro para poner o quitar una dependencia.",
        [
            "Each subtask opens a tab with its own branch. Click one to edit it, or click a circle and then another to add or remove a dependency.",
            "Cada subtarefa abre uma aba com seu próprio branch. Clique em uma para editá-la, ou em um círculo e depois em outro para pôr ou tirar uma dependência.",
            "Chaque sous-tâche ouvre un onglet avec sa propre branche. Cliquez sur l'une pour la modifier, ou sur un cercle puis sur un autre pour ajouter ou retirer une dépendance.",
            "Jede Teilaufgabe öffnet einen Tab mit eigenem Branch. Klicke auf eine, um sie zu bearbeiten, oder auf einen Kreis und dann auf einen anderen, um eine Abhängigkeit zu setzen oder zu entfernen.",
        ],
    ),
    (
        "¿Qué quieres lograr en {repo}?",
        [
            "What do you want to achieve in {repo}?",
            "O que você quer alcançar em {repo}?",
            "Que voulez-vous accomplir dans {repo} ?",
            "Was willst du in {repo} erreichen?",
        ],
    ),
    (
        "desde {rama}",
        [
            "from {rama}",
            "a partir de {rama}",
            "depuis {rama}",
            "von {rama}",
        ],
    ),
    (
        "{teclas} para planificar",
        [
            "{teclas} to plan",
            "{teclas} para planejar",
            "{teclas} pour planifier",
            "{teclas} zum Planen",
        ],
    ),
    (
        "{hechas} de {total} listas",
        [
            "{hechas} of {total} done",
            "{hechas} de {total} prontas",
            "{hechas} sur {total} terminées",
            "{hechas} von {total} fertig",
        ],
    ),
    (
        " · integrado en {rama}",
        [
            " · integrated into {rama}",
            " · integrado em {rama}",
            " · intégré dans {rama}",
            " · in {rama} integriert",
        ],
    ),
    (
        "desbloquea {lista}",
        [
            "unlocks {lista}",
            "desbloqueia {lista}",
            "débloque {lista}",
            "gibt {lista} frei",
        ],
    ),
    (
        "necesita {lista}",
        [
            "needs {lista}",
            "precisa de {lista}",
            "nécessite {lista}",
            "braucht {lista}",
        ],
    ),
    (
        "Subtarea {n} · Ronda {r}",
        [
            "Subtask {n} · Round {r}",
            "Subtarefa {n} · Rodada {r}",
            "Sous-tâche {n} · Tour {r}",
            "Teilaufgabe {n} · Runde {r}",
        ],
    ),
    (
        "Arranca en su propio worktree desde {rama}.",
        [
            "Starts in its own worktree from {rama}.",
            "Começa no seu próprio worktree a partir de {rama}.",
            "Démarre dans son propre worktree depuis {rama}.",
            "Startet in einem eigenen Worktree von {rama} aus.",
        ],
    ),
    (
        "Arranca en su propio worktree desde la rama de #{n}: ve su código.",
        [
            "Starts in its own worktree from #{n}'s branch: it sees its code.",
            "Começa no seu próprio worktree a partir do branch de #{n}: vê o código dela.",
            "Démarre dans son propre worktree depuis la branche de #{n} : elle voit son code.",
            "Startet in einem eigenen Worktree vom Branch von #{n}: sieht dessen Code.",
        ],
    ),
    (
        "Arranca en su propio worktree desde la rama de #{n} y le fusiona las de las demás que necesita: ve el código de todas.",
        [
            "Starts in its own worktree from #{n}'s branch and merges in the others it needs: it sees the code of all of them.",
            "Começa no seu próprio worktree a partir do branch de #{n} e mescla os das outras de que precisa: vê o código de todas.",
            "Démarre dans son propre worktree depuis la branche de #{n} et y fusionne celles des autres dont elle a besoin : elle voit le code de toutes.",
            "Startet in einem eigenen Worktree vom Branch von #{n} und führt die der anderen, die sie braucht, zusammen: sieht den Code aller.",
        ],
    ),
    (
        "Esperan por ella: {lista}.",
        [
            "Waiting for it: {lista}.",
            "Esperam por ela: {lista}.",
            "En attente d'elle : {lista}.",
            "Warten auf sie: {lista}.",
        ],
    ),
    (
        "{n} modelos",
        ["{n} models", "{n} modelos", "{n} modèles", "{n} Modelle"],
    ),
    (
        "{activos} de {total}",
        [
            "{activos} of {total}",
            "{activos} de {total}",
            "{activos} sur {total}",
            "{activos} von {total}",
        ],
    ),
];
