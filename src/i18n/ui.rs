//! Traducciones de la zona `ui`. Cómo se usan: ver `i18n`.

pub(crate) static TABLE: &[(&str, [&str; 4])] = &[
    (
        "Limpiando…",
        [
            "Cleaning up…",
            "Limpando…",
            "Nettoyage…",
            "Wird aufgeräumt…",
        ],
    ),
    (
        "La limpieza se interrumpió",
        [
            "The cleanup was interrupted",
            "A limpeza foi interrompida",
            "Le nettoyage a été interrompu",
            "Das Aufräumen wurde unterbrochen",
        ],
    ),
    (
        "Mostrar la barra lateral",
        [
            "Show sidebar",
            "Mostrar barra lateral",
            "Afficher la barre latérale",
            "Seitenleiste anzeigen",
        ],
    ),
    (
        "Ocultar la barra lateral",
        [
            "Hide sidebar",
            "Ocultar barra lateral",
            "Masquer la barre latérale",
            "Seitenleiste ausblenden",
        ],
    ),
    (
        "Dividir: a la derecha o hacia abajo, según el espacio\nClic derecho para elegir el lado",
        [
            "Split: to the right or down, depending on space\nRight-click to choose the side",
            "Dividir: à direita ou para baixo, conforme o espaço\nClique com o botão direito para escolher o lado",
            "Diviser : à droite ou vers le bas, selon l'espace\nClic droit pour choisir le côté",
            "Teilen: rechts oder nach unten, je nach Platz\nRechtsklick, um die Seite zu wählen",
        ],
    ),
    (
        "Dividir a la derecha",
        [
            "Split right",
            "Dividir à direita",
            "Diviser à droite",
            "Rechts teilen",
        ],
    ),
    (
        "Dividir hacia abajo",
        [
            "Split down",
            "Dividir para baixo",
            "Diviser vers le bas",
            "Nach unten teilen",
        ],
    ),
    (
        "Restaurar",
        ["Restore", "Restaurar", "Restaurer", "Wiederherstellen"],
    ),
    (
        "Maximizar",
        ["Maximize", "Maximizar", "Agrandir", "Maximieren"],
    ),
    (
        "Otro agente en este proyecto",
        [
            "Another agent in this project",
            "Outro agente neste projeto",
            "Un autre agent dans ce projet",
            "Weiterer Agent in diesem Projekt",
        ],
    ),
    (
        "Ver grafo de ramas",
        [
            "View branch graph",
            "Ver o grafo de branches",
            "Voir le graphe des branches",
            "Branch-Graph anzeigen",
        ],
    ),
    (
        "Ver mapa de archivos",
        [
            "View file map",
            "Ver mapa de arquivos",
            "Voir la carte des fichiers",
            "Dateikarte anzeigen",
        ],
    ),
    (
        "Orquestar este proyecto",
        [
            "Orchestrate this project",
            "Orquestrar este projeto",
            "Orchestrer ce projet",
            "Dieses Projekt orchestrieren",
        ],
    ),
    ("Proyecto", ["Project", "Projeto", "Projet", "Projekt"]),
    (
        "Nuevo proyecto (repo + agente)…",
        [
            "New project (repo + agent)…",
            "Novo projeto (repo + agente)…",
            "Nouveau projet (dépôt + agent)…",
            "Neues Projekt (Repo + Agent)…",
        ],
    ),
    (
        "Elige un repo y un agente; con worktree, cada uno en su rama.",
        [
            "Pick a repo and an agent; with a worktree, each one gets its own branch.",
            "Escolha um repo e um agente; com worktree, cada um na sua branch.",
            "Choisissez un dépôt et un agent ; avec un worktree, chacun a sa branche.",
            "Wähle ein Repo und einen Agenten; mit Worktree hat jeder seinen eigenen Branch.",
        ],
    ),
    (
        "Terminal ({nombre})",
        [
            "Terminal ({nombre})",
            "Terminal ({nombre})",
            "Terminal ({nombre})",
            "Terminal ({nombre})",
        ],
    ),
    (
        "Terminal: {nombre}",
        [
            "Terminal: {nombre}",
            "Terminal: {nombre}",
            "Terminal : {nombre}",
            "Terminal: {nombre}",
        ],
    ),
    ("Agente", ["Agent", "Agente", "Agent", "Agent"]),
    (
        "Agente en esta carpeta",
        [
            "Agent in this folder",
            "Agente nesta pasta",
            "Agent dans ce dossier",
            "Agent in diesem Ordner",
        ],
    ),
    (
        "Agente: {nombre}",
        [
            "Agent: {nombre}",
            "Agente: {nombre}",
            "Agent : {nombre}",
            "Agent: {nombre}",
        ],
    ),
    (
        "Agente: {nombre} (roto)",
        [
            "Agent: {nombre} (broken)",
            "Agente: {nombre} (quebrado)",
            "Agent : {nombre} (cassé)",
            "Agent: {nombre} (defekt)",
        ],
    ),
    (
        "Instalación rota: falta {falta}. Reinstálalo ({ayuda})",
        [
            "Broken install: {falta} is missing. Reinstall it ({ayuda})",
            "Instalação quebrada: falta {falta}. Reinstale ({ayuda})",
            "Installation cassée : il manque {falta}. Réinstallez-le ({ayuda})",
            "Defekte Installation: {falta} fehlt. Neu installieren ({ayuda})",
        ],
    ),
    (
        "{nombre}  ·  1 trabajando",
        [
            "{nombre}  ·  1 working",
            "{nombre}  ·  1 em andamento",
            "{nombre}  ·  1 en cours",
            "{nombre}  ·  1 läuft",
        ],
    ),
    (
        "{nombre}  ·  {n} trabajando",
        [
            "{nombre}  ·  {n} working",
            "{nombre}  ·  {n} em andamento",
            "{nombre}  ·  {n} en cours",
            "{nombre}  ·  {n} laufen",
        ],
    ),
    (
        "Terminales",
        ["Terminals", "Terminais", "Terminaux", "Terminals"],
    ),
    (
        "Grafo de git",
        ["Git graph", "Grafo do git", "Graphe git", "Git-Graph"],
    ),
    (
        "Abrir el grafo de dependencias del proyecto",
        [
            "Open the project's dependency graph",
            "Abrir o grafo de dependências do projeto",
            "Ouvrir le graphe de dépendances du projet",
            "Den Abhängigkeitsgraphen des Projekts öffnen",
        ],
    ),
    (
        "Mostrar los guardados",
        [
            "Show saved projects",
            "Mostrar os salvos",
            "Afficher les enregistrés",
            "Gespeicherte anzeigen",
        ],
    ),
    (
        "Esconder los guardados",
        [
            "Hide saved projects",
            "Ocultar os salvos",
            "Masquer les enregistrés",
            "Gespeicherte ausblenden",
        ],
    ),
    (
        "No hay agentes",
        ["No agents", "Nenhum agente", "Aucun agent", "Keine Agenten"],
    ),
    (
        "Terminal en la carpeta del repo",
        [
            "Terminal in the repo folder",
            "Terminal na pasta do repo",
            "Terminal dans le dossier du dépôt",
            "Terminal im Repo-Ordner",
        ],
    ),
    (
        "Nueva terminal en el worktree",
        [
            "New terminal in the worktree",
            "Novo terminal no worktree",
            "Nouveau terminal dans le worktree",
            "Neues Terminal im Worktree",
        ],
    ),
    (
        "Otra terminal en la carpeta de esta rama, colgada de su agente",
        [
            "Another terminal in this branch's folder, under its agent",
            "Outro terminal na pasta desta branch, abaixo do seu agente",
            "Un autre terminal dans le dossier de cette branche, sous son agent",
            "Ein weiteres Terminal im Ordner dieses Branches, unter seinem Agenten",
        ],
    ),
    (
        "Ver cambios",
        [
            "View changes",
            "Ver mudanças",
            "Voir les modifications",
            "Änderungen ansehen",
        ],
    ),
    (
        "Fusionar en {rama}",
        [
            "Merge into {rama}",
            "Mesclar em {rama}",
            "Fusionner dans {rama}",
            "In {rama} zusammenführen",
        ],
    ),
    (
        "Cerrar la terminal",
        [
            "Close terminal",
            "Fechar o terminal",
            "Fermer le terminal",
            "Terminal schließen",
        ],
    ),
    (
        "Cerrar pestaña",
        [
            "Close tab",
            "Fechar aba",
            "Fermer l'onglet",
            "Tab schließen",
        ],
    ),
    (
        "Arrástrala sobre un panel para verla al lado\nClic del medio para cerrar",
        [
            "Drag it over a pane to see it side by side\nMiddle click to close",
            "Arraste-a sobre um painel para vê-la ao lado\nClique do meio para fechar",
            "Faites-la glisser sur un volet pour la voir à côté\nClic du milieu pour fermer",
            "Auf ein Feld ziehen, um sie daneben zu sehen\nMittelklick zum Schließen",
        ],
    ),
    (
        "Clic del medio para cerrar",
        [
            "Middle click to close",
            "Clique do meio para fechar",
            "Clic du milieu pour fermer",
            "Mittelklick zum Schließen",
        ],
    ),
    (
        "Último comando: {comando}\n{pista}",
        [
            "Last command: {comando}\n{pista}",
            "Último comando: {comando}\n{pista}",
            "Dernière commande : {comando}\n{pista}",
            "Letzter Befehl: {comando}\n{pista}",
        ],
    ),
    (
        "🔔 {alerta}\n{pista}",
        [
            "🔔 {alerta}\n{pista}",
            "🔔 {alerta}\n{pista}",
            "🔔 {alerta}\n{pista}",
            "🔔 {alerta}\n{pista}",
        ],
    ),
    (
        "Guardados",
        ["Saved", "Salvos", "Enregistrés", "Gespeichert"],
    ),
    (
        "Quitar de los guardados",
        [
            "Remove from saved",
            "Remover dos salvos",
            "Retirer des enregistrés",
            "Aus Gespeichertem entfernen",
        ],
    ),
    (
        "Hoy · Calculando…",
        [
            "Today · Calculating…",
            "Hoje · Calculando…",
            "Aujourd'hui · Calcul…",
            "Heute · Wird berechnet…",
        ],
    ),
    (
        "Hoy · {tokens} tokens",
        [
            "Today · {tokens} tokens",
            "Hoje · {tokens} tokens",
            "Aujourd'hui · {tokens} tokens",
            "Heute · {tokens} Tokens",
        ],
    ),
    (
        "Ver consumo de hoy y topes diarios",
        [
            "View today's usage and daily limits",
            "Ver consumo de hoje e limites diários",
            "Voir la consommation du jour et les plafonds quotidiens",
            "Heutigen Verbrauch und tägliche Limits ansehen",
        ],
    ),
    (
        "↑  Actualizar a {version}",
        [
            "↑  Update to {version}",
            "↑  Atualizar para {version}",
            "↑  Mettre à jour vers {version}",
            "↑  Auf {version} aktualisieren",
        ],
    ),
    (
        "Descarga la versión nueva, la verifica y la deja lista",
        [
            "Downloads the new version, verifies it and leaves it ready",
            "Baixa a versão nova, verifica e deixa pronta",
            "Télécharge la nouvelle version, la vérifie et la prépare",
            "Lädt die neue Version, prüft sie und macht sie bereit",
        ],
    ),
    (
        "Descargando {version}…",
        [
            "Downloading {version}…",
            "Baixando {version}…",
            "Téléchargement de {version}…",
            "Lade {version} herunter…",
        ],
    ),
    (
        "Puedes seguir usando Orion mientras tanto",
        [
            "You can keep using Orion meanwhile",
            "Você pode continuar usando o Orion enquanto isso",
            "Vous pouvez continuer à utiliser Orion entre-temps",
            "Du kannst Orion in der Zwischenzeit weiter verwenden",
        ],
    ),
    (
        "↻  Reiniciar Orion",
        [
            "↻  Restart Orion",
            "↻  Reiniciar o Orion",
            "↻  Redémarrer Orion",
            "↻  Orion neu starten",
        ],
    ),
    (
        "Se cierran las pestañas y Orion abre la versión nueva",
        [
            "Tabs close and Orion opens the new version",
            "As abas fecham e o Orion abre a versão nova",
            "Les onglets se ferment et Orion ouvre la nouvelle version",
            "Tabs werden geschlossen und Orion öffnet die neue Version",
        ],
    ),
    (
        "\n▾ o clic derecho: proyecto, shell o agente",
        [
            "\n▾ or right-click: project, shell or agent",
            "\n▾ ou clique direito: projeto, shell ou agente",
            "\n▾ ou clic droit : projet, shell ou agent",
            "\n▾ oder Rechtsklick: Projekt, Shell oder Agent",
        ],
    ),
    (
        "Nuevo proyecto",
        [
            "New project",
            "Novo projeto",
            "Nouveau projet",
            "Neues Projekt",
        ],
    ),
    (
        "  para buscar cualquier acción",
        [
            "  to search for any action",
            "  para buscar qualquer ação",
            "  pour chercher n'importe quelle action",
            "  um beliebige Aktion suchen",
        ],
    ),
    ("Shell", ["Shell", "Shell", "Shell", "Shell"]),
    (
        "En el proyecto",
        [
            "In the project",
            "No projeto",
            "Dans le projet",
            "Im Projekt",
        ],
    ),
    (
        "Busca una acción, pestaña, agente o tema…",
        [
            "Search for an action, tab, agent or theme…",
            "Procure uma ação, aba, agente ou tema…",
            "Cherchez une action, un onglet, un agent ou un thème…",
            "Suche nach einer Aktion, einem Tab, Agenten oder Design…",
        ],
    ),
    (
        "Busca un tema…",
        [
            "Search for a theme…",
            "Procure um tema…",
            "Cherchez un thème…",
            "Suche nach einem Design…",
        ],
    ),
    (
        "Busca un fondo…",
        [
            "Search for a background…",
            "Procure um fundo…",
            "Cherchez un fond…",
            "Suche nach einem Hintergrund…",
        ],
    ),
    (
        "Abrir una pestaña con…",
        [
            "Open a tab with…",
            "Abrir uma aba com…",
            "Ouvrir un onglet avec…",
            "Einen Tab öffnen mit…",
        ],
    ),
    (
        "Qué abrir en este proyecto…",
        [
            "What to open in this project…",
            "O que abrir neste projeto…",
            "Que ouvrir dans ce projet…",
            "Was in diesem Projekt geöffnet werden soll…",
        ],
    ),
    ("Empezar", ["Start", "Começar", "Démarrer", "Loslegen"]),
    ("Pestañas", ["Tabs", "Abas", "Onglets", "Tabs"]),
    ("Proyectos", ["Projects", "Projetos", "Projets", "Projekte"]),
    ("Activo", ["Active", "Ativo", "Actif", "Aktiv"]),
    (
        "Abrir con {agente}",
        [
            "Open with {agente}",
            "Abrir com {agente}",
            "Ouvrir avec {agente}",
            "Mit {agente} öffnen",
        ],
    ),
    (
        "Paneles y vista",
        [
            "Panes and view",
            "Painéis e vista",
            "Volets et vue",
            "Felder und Ansicht",
        ],
    ),
    ("Sistema", ["System", "Sistema", "Système", "System"]),
    (
        "Resultados",
        ["Results", "Resultados", "Résultats", "Ergebnisse"],
    ),
    (
        "Recientes",
        ["Recent", "Recentes", "Récents", "Zuletzt verwendet"],
    ),
    (
        "Una terminal nueva",
        [
            "A new terminal",
            "Um terminal novo",
            "Un nouveau terminal",
            "Ein neues Terminal",
        ],
    ),
    (
        "Nuevo proyecto…",
        [
            "New project…",
            "Novo projeto…",
            "Nouveau projet…",
            "Neues Projekt…",
        ],
    ),
    (
        "Elige un repo y los agentes que lo trabajan",
        [
            "Pick a repo and the agents that work on it",
            "Escolha um repo e os agentes que trabalham nele",
            "Choisissez un dépôt et les agents qui y travaillent",
            "Wähle ein Repo und die Agenten, die daran arbeiten",
        ],
    ),
    (
        "Orquestar tarea con agentes…",
        [
            "Orchestrate a task with agents…",
            "Orquestrar tarefa com agentes…",
            "Orchestrer une tâche avec des agents…",
            "Aufgabe mit Agenten orchestrieren…",
        ],
    ),
    (
        "Divide una tarea y reparte cada parte a un agente",
        [
            "Splits a task and hands each part to an agent",
            "Divide uma tarefa e entrega cada parte a um agente",
            "Découpe une tâche et confie chaque partie à un agent",
            "Teilt eine Aufgabe auf und gibt jeden Teil an einen Agenten",
        ],
    ),
    (
        "Nueva pestaña con otra shell…",
        [
            "New tab with another shell…",
            "Nova aba com outro shell…",
            "Nouvel onglet avec un autre shell…",
            "Neuer Tab mit einer anderen Shell…",
        ],
    ),
    (
        "PowerShell, cmd, WSL…",
        [
            "PowerShell, cmd, WSL…",
            "PowerShell, cmd, WSL…",
            "PowerShell, cmd, WSL…",
            "PowerShell, cmd, WSL…",
        ],
    ),
    (
        "Nueva pestaña: {nombre}",
        [
            "New tab: {nombre}",
            "Nova aba: {nombre}",
            "Nouvel onglet : {nombre}",
            "Neuer Tab: {nombre}",
        ],
    ),
    (
        "Siguiente pestaña",
        ["Next tab", "Próxima aba", "Onglet suivant", "Nächster Tab"],
    ),
    (
        "Pestaña anterior",
        [
            "Previous tab",
            "Aba anterior",
            "Onglet précédent",
            "Vorheriger Tab",
        ],
    ),
    (
        "Agregar agente…",
        [
            "Add agent…",
            "Adicionar agente…",
            "Ajouter un agent…",
            "Agent hinzufügen…",
        ],
    ),
    (
        "Configura agentes y modelos locales",
        [
            "Set up agents and local models",
            "Configure agentes e modelos locais",
            "Configurer les agents et les modèles locaux",
            "Agenten und lokale Modelle einrichten",
        ],
    ),
    (
        "Abrir en {proyecto}…",
        [
            "Open in {proyecto}…",
            "Abrir em {proyecto}…",
            "Ouvrir dans {proyecto}…",
            "In {proyecto} öffnen…",
        ],
    ),
    (
        "Un agente o una terminal en este repo",
        [
            "An agent or a terminal in this repo",
            "Um agente ou um terminal neste repo",
            "Un agent ou un terminal dans ce dépôt",
            "Ein Agent oder ein Terminal in diesem Repo",
        ],
    ),
    (
        "Ramas y commits del repo",
        [
            "Branches and commits of the repo",
            "Branches e commits do repo",
            "Branches et commits du dépôt",
            "Branches und Commits des Repos",
        ],
    ),
    (
        "Nodos y vínculos entre archivos de la carpeta",
        [
            "Nodes and links between the files in the folder",
            "Nós e vínculos entre os arquivos da pasta",
            "Nœuds et liens entre les fichiers du dossier",
            "Knoten und Verknüpfungen zwischen den Dateien im Ordner",
        ],
    ),
    (
        "{mapa}: la estructura al día para todos los agentes",
        [
            "{mapa}: the structure up to date for all agents",
            "{mapa}: a estrutura atualizada para todos os agentes",
            "{mapa} : la structure à jour pour tous les agents",
            "{mapa}: die Struktur für alle Agenten aktuell",
        ],
    ),
    (
        "Actualizar el mapa del proyecto",
        [
            "Update the project map",
            "Atualizar o mapa do projeto",
            "Mettre à jour la carte du projet",
            "Projektkarte aktualisieren",
        ],
    ),
    (
        "Terminal en {proyecto}",
        [
            "Terminal in {proyecto}",
            "Terminal em {proyecto}",
            "Terminal dans {proyecto}",
            "Terminal in {proyecto}",
        ],
    ),
    (
        "Sin agente",
        ["No agent", "Sem agente", "Sans agent", "Ohne Agent"],
    ),
    (
        "Terminal sola",
        [
            "Terminal only",
            "Só terminal",
            "Terminal seul",
            "Nur Terminal",
        ],
    ),
    (
        "{agente} en {proyecto} (rama nueva)",
        [
            "{agente} in {proyecto} (new branch)",
            "{agente} em {proyecto} (branch nova)",
            "{agente} dans {proyecto} (nouvelle branche)",
            "{agente} in {proyecto} (neuer Branch)",
        ],
    ),
    (
        "En su propio worktree",
        [
            "In its own worktree",
            "No próprio worktree",
            "Dans son propre worktree",
            "In einem eigenen Worktree",
        ],
    ),
    (
        "{agente} · rama nueva",
        [
            "{agente} · new branch",
            "{agente} · branch nova",
            "{agente} · nouvelle branche",
            "{agente} · neuer Branch",
        ],
    ),
    (
        "{agente} en {proyecto} (carpeta del repo)",
        [
            "{agente} in {proyecto} (repo folder)",
            "{agente} em {proyecto} (pasta do repo)",
            "{agente} dans {proyecto} (dossier du dépôt)",
            "{agente} in {proyecto} (Repo-Ordner)",
        ],
    ),
    (
        "Comparte la carpeta del repo",
        [
            "Shares the repo folder",
            "Compartilha a pasta do repo",
            "Partage le dossier du dépôt",
            "Teilt den Repo-Ordner",
        ],
    ),
    (
        "{agente} · carpeta del repo",
        [
            "{agente} · repo folder",
            "{agente} · pasta do repo",
            "{agente} · dossier du dépôt",
            "{agente} · Repo-Ordner",
        ],
    ),
    (
        "Abrir proyecto: {proyecto}",
        [
            "Open project: {proyecto}",
            "Abrir projeto: {proyecto}",
            "Ouvrir le projet : {proyecto}",
            "Projekt öffnen: {proyecto}",
        ],
    ),
    (
        "Limpiar worktrees de Orion",
        [
            "Clean up Orion worktrees",
            "Limpar worktrees do Orion",
            "Nettoyer les worktrees d'Orion",
            "Orion-Worktrees aufräumen",
        ],
    ),
    (
        "Borra los que ninguna pestaña usa y no tienen cambios",
        [
            "Deletes the ones no tab uses and that have no changes",
            "Apaga os que nenhuma aba usa e não têm mudanças",
            "Supprime ceux qu'aucun onglet n'utilise et qui n'ont pas de modifications",
            "Löscht die, die kein Tab verwendet und die keine Änderungen haben",
        ],
    ),
    (
        "Caben hasta 4 paneles",
        [
            "Up to 4 panes fit",
            "Cabem até 4 painéis",
            "Jusqu'à 4 volets tiennent",
            "Bis zu 4 Felder passen",
        ],
    ),
    (
        "Quitar de la vista",
        [
            "Remove from view",
            "Tirar da vista",
            "Retirer de la vue",
            "Aus der Ansicht entfernen",
        ],
    ),
    (
        "La terminal sigue abierta en la barra lateral",
        [
            "The terminal stays open in the sidebar",
            "O terminal continua aberto na barra lateral",
            "Le terminal reste ouvert dans la barre latérale",
            "Das Terminal bleibt in der Seitenleiste geöffnet",
        ],
    ),
    (
        "Solo se ve una pestaña",
        [
            "Only one tab is visible",
            "Só se vê uma aba",
            "Un seul onglet est visible",
            "Nur ein Tab ist sichtbar",
        ],
    ),
    (
        "Mostrarla",
        ["Show it", "Mostrar", "L'afficher", "Anzeigen"],
    ),
    (
        "Ocultarla",
        ["Hide it", "Ocultar", "La masquer", "Ausblenden"],
    ),
    (
        "Fondo: {nombre}",
        [
            "Background: {nombre}",
            "Fundo: {nombre}",
            "Fond : {nombre}",
            "Hintergrund: {nombre}",
        ],
    ),
    (
        "Tema: {nombre}",
        [
            "Theme: {nombre}",
            "Tema: {nombre}",
            "Thème : {nombre}",
            "Design: {nombre}",
        ],
    ),
    ("Claro", ["Light", "Claro", "Clair", "Hell"]),
    ("Oscuro", ["Dark", "Escuro", "Sombre", "Dunkel"]),
    (
        "Temas, fuentes, shell y más",
        [
            "Themes, fonts, shell and more",
            "Temas, fontes, shell e mais",
            "Thèmes, polices, shell et plus",
            "Designs, Schriften, Shell und mehr",
        ],
    ),
    (
        "Mostrar rendimiento",
        [
            "Show performance",
            "Mostrar desempenho",
            "Afficher les performances",
            "Leistung anzeigen",
        ],
    ),
    (
        "Milisegundos por frame",
        [
            "Milliseconds per frame",
            "Milissegundos por quadro",
            "Millisecondes par image",
            "Millisekunden pro Frame",
        ],
    ),
    (
        "Tienes la {version}",
        [
            "You have {version}",
            "Você tem a {version}",
            "Vous avez la {version}",
            "Du hast {version}",
        ],
    ),
    (
        "Volver (Esc o Retroceso)",
        [
            "Back (Esc or Backspace)",
            "Voltar (Esc ou Backspace)",
            "Retour (Échap ou Retour arrière)",
            "Zurück (Esc oder Rücktaste)",
        ],
    ),
    (
        "Sin resultados para «{busqueda}»",
        [
            "No results for «{busqueda}»",
            "Nenhum resultado para «{busqueda}»",
            "Aucun résultat pour «{busqueda}»",
            "Keine Ergebnisse für «{busqueda}»",
        ],
    ),
    (
        "Prueba con otra palabra o cambia el filtro con Tab",
        [
            "Try another word or change the filter with Tab",
            "Tente outra palavra ou mude o filtro com Tab",
            "Essayez un autre mot ou changez le filtre avec Tab",
            "Versuche ein anderes Wort oder ändere den Filter mit Tab",
        ],
    ),
    (
        "No disponible",
        [
            "Unavailable",
            "Indisponível",
            "Indisponible",
            "Nicht verfügbar",
        ],
    ),
    ("Entrar", ["Open", "Abrir", "Ouvrir", "Öffnen"]),
    ("Ejecutar", ["Run", "Executar", "Exécuter", "Ausführen"]),
    ("Navegar", ["Navigate", "Navegar", "Naviguer", "Navigieren"]),
    ("Filtrar", ["Filter", "Filtrar", "Filtrer", "Filtern"]),
    (
        "Acerca de Orion",
        [
            "About Orion",
            "Sobre o Orion",
            "À propos d'Orion",
            "Über Orion",
        ],
    ),
    ("Servicios", ["Services", "Serviços", "Services", "Dienste"]),
    (
        "Ocultar Orion",
        [
            "Hide Orion",
            "Ocultar Orion",
            "Masquer Orion",
            "Orion ausblenden",
        ],
    ),
    (
        "Ocultar otros",
        [
            "Hide Others",
            "Ocultar outros",
            "Masquer les autres",
            "Andere ausblenden",
        ],
    ),
    (
        "Mostrar todo",
        [
            "Show All",
            "Mostrar tudo",
            "Tout afficher",
            "Alle einblenden",
        ],
    ),
    (
        "Minimizar",
        ["Minimize", "Minimizar", "Réduire", "Minimieren"],
    ),
    (
        "Pantalla completa",
        ["Enter Full Screen", "Tela cheia", "Plein écran", "Vollbild"],
    ),
    (
        "Traer todo al frente",
        [
            "Bring All to Front",
            "Trazer tudo para frente",
            "Tout ramener au premier plan",
            "Alle nach vorn holen",
        ],
    ),
    ("Archivo", ["File", "Arquivo", "Fichier", "Ablage"]),
    ("Ver", ["View", "Exibir", "Affichage", "Darstellung"]),
    ("Ventana", ["Window", "Janela", "Fenêtre", "Fenster"]),
    ("Texto", ["Text", "Texto", "Texte", "Text"]),
    (
        "Selección",
        ["Selection", "Seleção", "Sélection", "Auswahl"],
    ),
    ("Acento", ["Accent", "Destaque", "Accent", "Akzent"]),
    ("ANSI {n}", ["ANSI {n}", "ANSI {n}", "ANSI {n}", "ANSI {n}"]),
    (
        "Ponle un nombre al tema",
        [
            "Give the theme a name",
            "Dê um nome ao tema",
            "Donnez un nom au thème",
            "Gib dem Design einen Namen",
        ],
    ),
    (
        "Ese nombre ya es un tema incluido",
        [
            "That name is already a built-in theme",
            "Esse nome já é um tema incluído",
            "Ce nom correspond déjà à un thème intégré",
            "Dieser Name ist bereits ein eingebautes Design",
        ],
    ),
    (
        "No guardé la configuración: {error}",
        [
            "Couldn't save the settings: {error}",
            "Não salvei a configuração: {error}",
            "Je n'ai pas pu enregistrer la configuration : {error}",
            "Die Einstellungen konnten nicht gespeichert werden: {error}",
        ],
    ),
    (
        "config.toml tiene un error ({error}); arréglalo y se vuelve a leer solo",
        [
            "config.toml has an error ({error}); fix it and it will be read again automatically",
            "config.toml tem um erro ({error}); corrija-o e ele será lido de novo sozinho",
            "config.toml contient une erreur ({error}) ; corrigez-la et il sera relu automatiquement",
            "config.toml hat einen Fehler ({error}); korrigiere ihn, dann wird die Datei automatisch neu gelesen",
        ],
    ),
    (
        "Reinicia Orion para usar el motor gráfico nuevo",
        [
            "Restart Orion to use the new graphics engine",
            "Reinicie o Orion para usar o novo motor gráfico",
            "Redémarrez Orion pour utiliser le nouveau moteur graphique",
            "Starte Orion neu, um die neue Grafik-Engine zu verwenden",
        ],
    ),
    (
        "Reinicia Orion para ver ese fondo",
        [
            "Restart Orion to see that background",
            "Reinicie o Orion para ver esse fundo",
            "Redémarrez Orion pour voir ce fond",
            "Starte Orion neu, um diesen Hintergrund zu sehen",
        ],
    ),
    (
        "Volver al color del tema",
        [
            "Back to the theme color",
            "Voltar à cor do tema",
            "Revenir à la couleur du thème",
            "Zurück zur Farbe des Designs",
        ],
    ),
    (
        "Separadores",
        ["Separators", "Separadores", "Séparateurs", "Trennlinien"],
    ),
    (
        "Resaltado",
        ["Highlight", "Destaque", "Surbrillance", "Hervorhebung"],
    ),
    (
        "Terminó: {comando}",
        [
            "Finished: {comando}",
            "Terminou: {comando}",
            "Terminé : {comando}",
            "Beendet: {comando}",
        ],
    ),
    (
        "Comando copiado",
        [
            "Command copied",
            "Comando copiado",
            "Commande copiée",
            "Befehl kopiert",
        ],
    ),
    (
        "Salida copiada",
        [
            "Output copied",
            "Saída copiada",
            "Sortie copiée",
            "Ausgabe kopiert",
        ],
    ),
    (
        "Esa salida ya no está en el historial",
        [
            "That output is no longer in the history",
            "Essa saída não está mais no histórico",
            "Cette sortie n'est plus dans l'historique",
            "Diese Ausgabe ist nicht mehr im Verlauf",
        ],
    ),
    (
        "Copiar comando",
        [
            "Copy command",
            "Copiar comando",
            "Copier la commande",
            "Befehl kopieren",
        ],
    ),
    (
        "Copiar salida",
        [
            "Copy output",
            "Copiar saída",
            "Copier la sortie",
            "Ausgabe kopieren",
        ],
    ),
    (
        "Expandir bloque",
        [
            "Expand block",
            "Expandir bloco",
            "Déplier le bloc",
            "Block aufklappen",
        ],
    ),
    (
        "Colapsar bloque",
        [
            "Collapse block",
            "Recolher bloco",
            "Replier le bloc",
            "Block zuklappen",
        ],
    ),
    (
        "▸ {n} líneas · {etiqueta}",
        [
            "▸ {n} lines · {etiqueta}",
            "▸ {n} linhas · {etiqueta}",
            "▸ {n} lignes · {etiqueta}",
            "▸ {n} Zeilen · {etiqueta}",
        ],
    ),
    (
        "Clic para expandir",
        [
            "Click to expand",
            "Clique para expandir",
            "Cliquer pour déplier",
            "Klicken zum Aufklappen",
        ],
    ),
    (
        "Clic para colapsar",
        [
            "Click to collapse",
            "Clique para recolher",
            "Cliquer pour replier",
            "Klicken zum Zuklappen",
        ],
    ),
    ("salida", ["output", "saída", "sortie", "Ausgabe"]),
    (
        "Copiar la salida",
        [
            "Copy the output",
            "Copiar a saída",
            "Copier la sortie",
            "Die Ausgabe kopieren",
        ],
    ),
    ("comando", ["command", "comando", "commande", "Befehl"]),
    (
        "Copiar el comando",
        [
            "Copy the command",
            "Copiar o comando",
            "Copier la commande",
            "Den Befehl kopieren",
        ],
    ),
    (
        "Activa el asistente en Configuración → Asistente",
        [
            "Turn on the assistant in Settings → Assistant",
            "Ative o assistente em Configurações → Assistente",
            "Activez l'assistant dans Paramètres → Assistant",
            "Aktiviere den Assistenten unter Einstellungen → Assistent",
        ],
    ),
    (
        "El último comando no falló: no hay error que revisar",
        [
            "The last command didn't fail: there's no error to check",
            "O último comando não falhou: não há erro para revisar",
            "La dernière commande n'a pas échoué : il n'y a pas d'erreur à vérifier",
            "Der letzte Befehl ist nicht fehlgeschlagen: Es gibt keinen Fehler zu prüfen",
        ],
    ),
    (
        "{atajo}  Preguntar al asistente",
        [
            "{atajo}  Ask the assistant",
            "{atajo}  Perguntar ao assistente",
            "{atajo}  Demander à l'assistant",
            "{atajo}  Den Assistenten fragen",
        ],
    ),
    (
        "Mirando por qué falló el comando…",
        [
            "Looking into why the command failed…",
            "Vendo por que o comando falhou…",
            "Recherche la cause de l'échec de la commande…",
            "Es wird geprüft, warum der Befehl fehlgeschlagen ist…",
        ],
    ),
    (
        "No pude preguntarle al modelo: {error}",
        [
            "Couldn't ask the model: {error}",
            "Não consegui perguntar ao modelo: {error}",
            "Impossible d'interroger le modèle : {error}",
            "Das Modell konnte nicht gefragt werden: {error}",
        ],
    ),
    (
        "Usar  →",
        ["Use  →", "Usar  →", "Utiliser  →", "Verwenden  →"],
    ),
    (
        "Lo escribe en la línea, sin ejecutarlo",
        [
            "Types it on the line, without running it",
            "Escreve na linha, sem executar",
            "L'écrit sur la ligne, sans l'exécuter",
            "Schreibt es in die Zeile, ohne es auszuführen",
        ],
    ),
    (
        "Cancelar  Esc",
        [
            "Cancel  Esc",
            "Cancelar  Esc",
            "Annuler  Esc",
            "Abbrechen  Esc",
        ],
    ),
    (
        "Descartar  Esc",
        [
            "Dismiss  Esc",
            "Descartar  Esc",
            "Ignorer  Esc",
            "Verwerfen  Esc",
        ],
    ),
    (
        "Elige un modelo",
        [
            "Choose a model",
            "Escolha um modelo",
            "Choisissez un modèle",
            "Wähle ein Modell",
        ],
    ),
    (
        "Falta la URL de la API",
        [
            "The API URL is missing",
            "Falta a URL da API",
            "L'URL de l'API manque",
            "Die API-URL fehlt",
        ],
    ),
    (
        "No pude ejecutar curl: {error}",
        [
            "Couldn't run curl: {error}",
            "Não consegui executar o curl: {error}",
            "Impossible d'exécuter curl : {error}",
            "curl konnte nicht gestartet werden: {error}",
        ],
    ),
    (
        "No pude hablar con curl: {error}",
        [
            "Couldn't talk to curl: {error}",
            "Não consegui falar com o curl: {error}",
            "Impossible de communiquer avec curl : {error}",
            "Keine Verbindung zu curl: {error}",
        ],
    ),
    (
        "curl falló: {error}",
        [
            "curl failed: {error}",
            "O curl falhou: {error}",
            "curl a échoué : {error}",
            "curl ist fehlgeschlagen: {error}",
        ],
    ),
    (
        "No hubo respuesta",
        [
            "There was no response",
            "Não houve resposta",
            "Aucune réponse",
            "Keine Antwort",
        ],
    ),
    (
        "Respuesta inesperada (HTTP {estado})",
        [
            "Unexpected response (HTTP {estado})",
            "Resposta inesperada (HTTP {estado})",
            "Réponse inattendue (HTTP {estado})",
            "Unerwartete Antwort (HTTP {estado})",
        ],
    ),
    (
        "Error HTTP {estado}",
        [
            "HTTP error {estado}",
            "Erro HTTP {estado}",
            "Erreur HTTP {estado}",
            "HTTP-Fehler {estado}",
        ],
    ),
    (
        "La respuesta no trae texto",
        [
            "The response has no text",
            "A resposta não traz texto",
            "La réponse ne contient pas de texte",
            "Die Antwort enthält keinen Text",
        ],
    ),
    (
        "Ollama no responde: ¿está en marcha? (ollama serve)",
        [
            "Ollama isn't responding: is it running? (ollama serve)",
            "O Ollama não responde: ele está em execução? (ollama serve)",
            "Ollama ne répond pas : est-il lancé ? (ollama serve)",
            "Ollama antwortet nicht: läuft es? (ollama serve)",
        ],
    ),
    (
        "Sin conexión: {detalle}",
        [
            "No connection: {detalle}",
            "Sem conexão: {detalle}",
            "Pas de connexion : {detalle}",
            "Keine Verbindung: {detalle}",
        ],
    ),
    (
        "El modelo no devolvió una sugerencia",
        [
            "The model didn't return a suggestion",
            "O modelo não devolveu uma sugestão",
            "Le modèle n'a renvoyé aucune suggestion",
            "Das Modell hat keinen Vorschlag geliefert",
        ],
    ),
    (
        "Responde bien",
        [
            "Answers correctly",
            "Respondeu bem",
            "Répond correctement",
            "Antwortet korrekt",
        ],
    ),
    (
        "en este sistema no se actualiza solo",
        [
            "this system doesn't update automatically",
            "neste sistema não se atualiza sozinho",
            "ce système ne se met pas à jour seul",
            "auf diesem System gibt es keine automatische Aktualisierung",
        ],
    ),
    (
        "GitHub no dijo cuál es la última versión",
        [
            "GitHub didn't say which is the latest version",
            "O GitHub não disse qual é a última versão",
            "GitHub n'a pas indiqué la dernière version",
            "GitHub hat nicht mitgeteilt, welches die neueste Version ist",
        ],
    ),
    (
        "Orion no está abierto desde Orion.app: no hay qué reemplazar",
        [
            "Orion isn't open from Orion.app: there's nothing to replace",
            "O Orion não está aberto pelo Orion.app: não há o que substituir",
            "Orion n'est pas ouvert depuis Orion.app : rien à remplacer",
            "Orion ist nicht aus Orion.app geöffnet: Es gibt nichts zu ersetzen",
        ],
    ),
    (
        "la descarga no coincide con la publicada (SHA256 distinto): no instalé nada",
        [
            "the download doesn't match the published one (different SHA256): nothing was installed",
            "o download não corresponde ao publicado (SHA256 diferente): não instalei nada",
            "le téléchargement ne correspond pas à celui publié (SHA256 différent) : rien n'a été installé",
            "der Download stimmt nicht mit der veröffentlichten Version überein (anderer SHA256): nichts wurde installiert",
        ],
    ),
    (
        "el zip no trae {archivo}",
        [
            "the zip doesn't contain {archivo}",
            "o zip não traz {archivo}",
            "le zip ne contient pas {archivo}",
            "das ZIP enthält {archivo} nicht",
        ],
    ),
    (
        "no pude apartar la versión actual: {error}",
        [
            "couldn't set the current version aside: {error}",
            "não consegui pôr a versão atual de lado: {error}",
            "impossible de mettre de côté la version actuelle : {error}",
            "die aktuelle Version konnte nicht beiseitegelegt werden: {error}",
        ],
    ),
    (
        "no pude copiar la versión nueva: {error}",
        [
            "couldn't copy the new version: {error}",
            "não consegui copiar a versão nova: {error}",
            "impossible de copier la nouvelle version : {error}",
            "die neue Version konnte nicht kopiert werden: {error}",
        ],
    ),
    (
        "no pude copiar la versión nueva ({error}) ni restaurar la anterior ({vuelta}): renombra {viejo} a {actual} para volver a abrir Orion",
        [
            "couldn't copy the new version ({error}) or restore the previous one ({vuelta}): rename {viejo} to {actual} to open Orion again",
            "não consegui copiar a versão nova ({error}) nem restaurar a anterior ({vuelta}): renomeie {viejo} para {actual} para abrir o Orion de novo",
            "impossible de copier la nouvelle version ({error}) ni de restaurer l'ancienne ({vuelta}) : renommez {viejo} en {actual} pour rouvrir Orion",
            "die neue Version konnte nicht kopiert ({error}) und die vorherige nicht wiederhergestellt werden ({vuelta}): benenne {viejo} in {actual} um, um Orion wieder zu öffnen",
        ],
    ),
    (
        "no pude consultar GitHub",
        [
            "couldn't reach GitHub",
            "não consegui consultar o GitHub",
            "impossible de joindre GitHub",
            "GitHub konnte nicht abgefragt werden",
        ],
    ),
    (
        "no pude descargar la versión nueva",
        [
            "couldn't download the new version",
            "não consegui baixar a versão nova",
            "impossible de télécharger la nouvelle version",
            "die neue Version konnte nicht heruntergeladen werden",
        ],
    ),
    (
        "no pude descomprimir",
        [
            "couldn't unzip it",
            "não consegui descompactar",
            "impossible de décompresser",
            "konnte nicht entpackt werden",
        ],
    ),
    (
        "no pude verificar la descarga",
        [
            "couldn't verify the download",
            "não consegui verificar o download",
            "impossible de vérifier le téléchargement",
            "der Download konnte nicht überprüft werden",
        ],
    ),
    ("Grafo", ["Graph", "Grafo", "Graphe", "Graph"]),
    (
        "Grafo de dependencias",
        [
            "Dependency graph",
            "Grafo de dependências",
            "Graphe de dépendances",
            "Abhängigkeitsgraph",
        ],
    ),
    (
        "Mapa de archivos",
        [
            "File map",
            "Mapa de arquivos",
            "Carte des fichiers",
            "Dateikarte",
        ],
    ),
    (
        "Mapa · {carpeta}",
        [
            "Map · {carpeta}",
            "Mapa · {carpeta}",
            "Carte · {carpeta}",
            "Karte · {carpeta}",
        ],
    ),
    (
        "Quedó un plan sin terminar: ábrelo en Orquestar tarea con agentes",
        [
            "A plan was left unfinished: open it in Orchestrate a task with agents",
            "Ficou um plano inacabado: abra-o em Orquestrar tarefa com agentes",
            "Un plan est resté inachevé : ouvrez-le dans Orchestrer une tâche avec des agents",
            "Ein Plan blieb unvollständig: Öffne ihn unter Aufgabe mit Agenten orchestrieren",
        ],
    ),
    (
        "No pude abrir otra pestaña: {error}",
        [
            "Couldn't open another tab: {error}",
            "Não consegui abrir outra aba: {error}",
            "Impossible d'ouvrir un autre onglet : {error}",
            "Konnte keinen weiteren Tab öffnen: {error}",
        ],
    ),
    (
        "abre el agente desde una pestaña de PowerShell dentro del repo",
        [
            "start the agent from a PowerShell tab inside the repo",
            "abra o agente a partir de uma aba do PowerShell dentro do repo",
            "lancez l'agent depuis un onglet PowerShell dans le dépôt",
            "starte den Agenten aus einem PowerShell-Tab im Repo",
        ],
    ),
    (
        "No sé en qué repo estás: {consejo}",
        [
            "I don't know which repo you're in: {consejo}",
            "Não sei em qual repo você está: {consejo}",
            "Je ne sais pas dans quel dépôt vous êtes : {consejo}",
            "Ich weiß nicht, in welchem Repo du bist: {consejo}",
        ],
    ),
    (
        "se cortó al crearlo",
        [
            "creation was interrupted",
            "a criação foi interrompida",
            "la création a été interrompue",
            "die Erstellung wurde unterbrochen",
        ],
    ),
    (
        "No pude crear el worktree: {error}",
        [
            "Couldn't create the worktree: {error}",
            "Não consegui criar o worktree: {error}",
            "Impossible de créer le worktree : {error}",
            "Der Worktree konnte nicht erstellt werden: {error}",
        ],
    ),
    (
        "No se pudo abrir el proyecto (ver el aviso).",
        [
            "The project couldn't be opened (see the notice).",
            "Não foi possível abrir o projeto (veja o aviso).",
            "Le projet n'a pas pu être ouvert (voir l'avis).",
            "Das Projekt konnte nicht geöffnet werden (siehe Hinweis).",
        ],
    ),
    (
        "La carpeta del proyecto ya no existe",
        [
            "The project folder no longer exists",
            "A pasta do projeto não existe mais",
            "Le dossier du projet n'existe plus",
            "Der Projektordner existiert nicht mehr",
        ],
    ),
    (
        "El agente {agente} ya no está disponible",
        [
            "The agent {agente} is no longer available",
            "O agente {agente} não está mais disponível",
            "L'agent {agente} n'est plus disponible",
            "Der Agent {agente} ist nicht mehr verfügbar",
        ],
    ),
    (
        " ({n} con cambios sin guardar, se dejaron)",
        [
            " ({n} with unsaved changes, left alone)",
            " ({n} com mudanças não salvas, deixados de lado)",
            " ({n} avec des modifications non enregistrées, laissés en place)",
            " ({n} mit ungespeicherten Änderungen, belassen)",
        ],
    ),
    (
        "Worktrees limpiados: {quitados}{detalle}",
        [
            "Worktrees cleaned up: {quitados}{detalle}",
            "Worktrees limpos: {quitados}{detalle}",
            "Worktrees nettoyés : {quitados}{detalle}",
            "Worktrees aufgeräumt: {quitados}{detalle}",
        ],
    ),
    (
        "Hay worktrees creándose: limpia cuando terminen de arrancar los agentes",
        [
            "Worktrees are being created: clean up once the agents have started",
            "Há worktrees sendo criados: limpe quando os agentes terminarem de iniciar",
            "Des worktrees sont en cours de création : nettoyez quand les agents auront démarré",
            "Worktrees werden gerade erstellt: räume auf, wenn die Agenten gestartet sind",
        ],
    ),
    (
        "Hay agentes trabajando",
        [
            "Agents are still working",
            "Há agentes trabalhando",
            "Des agents sont en train de travailler",
            "Agenten arbeiten noch",
        ],
    ),
    (
        "El agente de esta pestaña sigue trabajando. Si la cierras, se corta a mitad de lo que hace y no commitea lo que lleva.",
        [
            "This tab's agent is still working. If you close it, it stops halfway and doesn't commit what it has so far.",
            "O agente desta aba ainda está trabalhando. Se você fechá-la, ele para no meio e não faz commit do que já fez.",
            "L'agent de cet onglet travaille encore. Si vous le fermez, il s'arrête en plein milieu et ne committe pas ce qu'il a fait.",
            "Der Agent dieses Tabs arbeitet noch. Wenn du ihn schließt, bricht er mittendrin ab und committet nicht, was er bisher hat.",
        ],
    ),
    (
        "{n} agente(s) siguen trabajando. Si cierras Orion, se cortan a mitad de lo que hacen y no commitean lo que llevan.",
        [
            "{n} agent(s) are still working. If you close Orion, they stop halfway and don't commit what they have so far.",
            "{n} agente(s) ainda estão trabalhando. Se você fechar o Orion, eles param no meio e não fazem commit do que já fizeram.",
            "{n} agent(s) travaillent encore. Si vous fermez Orion, ils s'arrêtent en plein milieu et ne committent pas ce qu'ils ont fait.",
            "{n} Agent(en) arbeiten noch. Wenn du Orion schließt, brechen sie mittendrin ab und committen nicht, was sie bisher haben.",
        ],
    ),
    (
        "Cerrar igual",
        [
            "Close anyway",
            "Fechar mesmo assim",
            "Fermer quand même",
            "Trotzdem schließen",
        ],
    ),
    (
        "Limpiando worktrees…",
        [
            "Cleaning up worktrees…",
            "Limpando worktrees…",
            "Nettoyage des worktrees…",
            "Worktrees werden aufgeräumt…",
        ],
    ),
    (
        "Esta pestaña no está en un repo",
        [
            "This tab isn't in a repo",
            "Esta aba não está em um repo",
            "Cet onglet n'est pas dans un dépôt",
            "Dieser Tab ist nicht in einem Repo",
        ],
    ),
    (
        "No pude actualizar el mapa: {error}",
        [
            "Couldn't update the map: {error}",
            "Não consegui atualizar o mapa: {error}",
            "Impossible de mettre à jour la carte : {error}",
            "Die Karte konnte nicht aktualisiert werden: {error}",
        ],
    ),
    (
        "No pude borrar el worktree vacío: {error}",
        [
            "Couldn't delete the empty worktree: {error}",
            "Não consegui apagar o worktree vazio: {error}",
            "Impossible de supprimer le worktree vide : {error}",
            "Der leere Worktree konnte nicht gelöscht werden: {error}",
        ],
    ),
    (
        "El worktree tiene trabajo: clic derecho → Ver cambios / Fusionar antes de cerrar",
        [
            "The worktree has work: right-click → View changes / Merge before closing",
            "O worktree tem trabalho: clique direito → Ver mudanças / Mesclar antes de fechar",
            "Le worktree contient du travail : clic droit → Voir les modifications / Fusionner avant de fermer",
            "Der Worktree enthält Arbeit: Rechtsklick → Änderungen ansehen / Zusammenführen vor dem Schließen",
        ],
    ),
    (
        "No sé en qué carpeta estás",
        [
            "I don't know which folder you're in",
            "Não sei em qual pasta você está",
            "Je ne sais pas dans quel dossier vous êtes",
            "Ich weiß nicht, in welchem Ordner du bist",
        ],
    ),
    (
        "No pude leer los cambios: {error}",
        [
            "Couldn't read the changes: {error}",
            "Não consegui ler as mudanças: {error}",
            "Impossible de lire les modifications : {error}",
            "Die Änderungen konnten nicht gelesen werden: {error}",
        ],
    ),
    (
        "{rama} fusionada en {destino}",
        [
            "{rama} merged into {destino}",
            "{rama} mesclada em {destino}",
            "{rama} fusionnée dans {destino}",
            "{rama} in {destino} zusammengeführt",
        ],
    ),
    (
        "No se fusionó: {error}",
        [
            "Not merged: {error}",
            "Não foi mesclado: {error}",
            "Non fusionné : {error}",
            "Nicht zusammengeführt: {error}",
        ],
    ),
    (
        "Rama {rama} descartada",
        [
            "Branch {rama} discarded",
            "Branch {rama} descartada",
            "Branche {rama} abandonnée",
            "Branch {rama} verworfen",
        ],
    ),
    (
        "No pude descartar el worktree: {error}",
        [
            "Couldn't discard the worktree: {error}",
            "Não consegui descartar o worktree: {error}",
            "Impossible d'abandonner le worktree : {error}",
            "Der Worktree konnte nicht verworfen werden: {error}",
        ],
    ),
    (
        "No pude abrir otra terminal: {error}",
        [
            "Couldn't open another terminal: {error}",
            "Não consegui abrir outro terminal: {error}",
            "Impossible d'ouvrir un autre terminal : {error}",
            "Konnte kein weiteres Terminal öffnen: {error}",
        ],
    ),
    (
        "No pude reiniciar: {error}",
        [
            "Couldn't restart: {error}",
            "Não consegui reiniciar: {error}",
            "Impossible de redémarrer : {error}",
            "Neustart nicht möglich: {error}",
        ],
    ),
    (
        "Configuración recargada",
        [
            "Settings reloaded",
            "Configuração recarregada",
            "Configuration rechargée",
            "Einstellungen neu geladen",
        ],
    ),
    (
        "Error en config.toml, {error}",
        [
            "Error in config.toml, {error}",
            "Erro no config.toml, {error}",
            "Erreur dans config.toml, {error}",
            "Fehler in config.toml, {error}",
        ],
    ),
    (
        "El agente {nombre} terminó con error (código {codigo})",
        [
            "The agent {nombre} ended with an error (code {codigo})",
            "O agente {nombre} terminou com erro (código {codigo})",
            "L'agent {nombre} s'est terminé avec une erreur (code {codigo})",
            "Der Agent {nombre} endete mit einem Fehler (Code {codigo})",
        ],
    ),
    (
        "Arrástrala a otro lugar de la vista",
        [
            "Drag it somewhere else in the view",
            "Arraste-a para outro lugar da vista",
            "Faites-la glisser ailleurs dans la vue",
            "Zu einer anderen Stelle der Ansicht ziehen",
        ],
    ),
    (
        "\nSigue abierta en la barra lateral",
        [
            "\nStays open in the sidebar",
            "\nContinua aberto na barra lateral",
            "\nReste ouvert dans la barre latérale",
            "\nBleibt in der Seitenleiste geöffnet",
        ],
    ),
    (
        "Se queda aquí",
        ["Stays here", "Fica aqui", "Reste ici", "Bleibt hier"],
    ),
    (
        "Orion está al día ({versión})",
        [
            "Orion is up to date ({versión})",
            "O Orion está atualizado ({versión})",
            "Orion est à jour ({versión})",
            "Orion ist auf dem neuesten Stand ({versión})",
        ],
    ),
    (
        "Actualización: {error}",
        [
            "Update: {error}",
            "Atualização: {error}",
            "Mise à jour : {error}",
            "Update: {error}",
        ],
    ),
    ("1 línea", ["1 line", "1 linha", "1 ligne", "1 Zeile"]),
    (
        "{n} líneas",
        ["{n} lines", "{n} linhas", "{n} lignes", "{n} Zeilen"],
    ),
    (
        "Copiado al portapapeles ({cuanto})",
        [
            "Copied to the clipboard ({cuanto})",
            "Copiado para a área de transferência ({cuanto})",
            "Copié dans le presse-papiers ({cuanto})",
            "In die Zwischenablage kopiert ({cuanto})",
        ],
    ),
    (
        "{ms} ms/frame · {fps} frames/s",
        [
            "{ms} ms/frame · {fps} frames/s",
            "{ms} ms/frame · {fps} frames/s",
            "{ms} ms/frame · {fps} frames/s",
            "{ms} ms/frame · {fps} frames/s",
        ],
    ),
    ("{n} s", ["{n} s", "{n} s", "{n} s", "{n} s"]),
    ("{n} min", ["{n} min", "{n} min", "{n} min", "{n} Min."]),
    ("{n} h", ["{n} h", "{n} h", "{n} h", "{n} Std."]),
    (
        "{h} h {m} min",
        [
            "{h} h {m} min",
            "{h} h {m} min",
            "{h} h {m} min",
            "{h} Std. {m} Min.",
        ],
    ),
    (
        "Barra lateral",
        ["Sidebar", "Barra lateral", "Barre latérale", "Seitenleiste"],
    ),
    (
        "Cambiar tema…",
        [
            "Change theme…",
            "Mudar tema…",
            "Changer de thème…",
            "Design wechseln…",
        ],
    ),
    (
        "Cambiar fondo…",
        [
            "Change background…",
            "Mudar fundo…",
            "Changer de fond…",
            "Hintergrund wechseln…",
        ],
    ),
    (
        "Agrandar letra",
        [
            "Increase font size",
            "Aumentar a letra",
            "Agrandir la police",
            "Schrift vergrößern",
        ],
    ),
    (
        "Achicar letra",
        [
            "Decrease font size",
            "Diminuir a letra",
            "Réduire la police",
            "Schrift verkleinern",
        ],
    ),
    (
        "Error en config.toml, {error}. Se usan los valores por defecto y no se guarda nada encima hasta que lo arregles (se vuelve a leer solo).",
        [
            "Error in config.toml, {error}. The default values are used and nothing is saved over it until you fix it (it is read again automatically).",
            "Erro no config.toml, {error}. Usam-se os valores padrão e nada é salvo por cima até você corrigir (ele é lido de novo sozinho).",
            "Erreur dans config.toml, {error}. Les valeurs par défaut sont utilisées et rien n'est enregistré par-dessus tant que vous ne l'avez pas corrigé (il est relu automatiquement).",
            "Fehler in config.toml, {error}. Es werden die Standardwerte verwendet, und nichts wird darüber gespeichert, bis du den Fehler behebst (die Datei wird automatisch neu gelesen).",
        ],
    ),
    (
        "Falta la variable de entorno {variable}",
        [
            "The environment variable {variable} is missing",
            "Falta a variável de ambiente {variable}",
            "La variable d'environnement {variable} manque",
            "Die Umgebungsvariable {variable} fehlt",
        ],
    ),
    (
        "Pide atención",
        [
            "Needs attention",
            "Precisa de atenção",
            "Demande votre attention",
            "Braucht Aufmerksamkeit",
        ],
    ),
    (
        "Configuración…",
        [
            "Settings…",
            "Configurações…",
            "Paramètres…",
            "Einstellungen…",
        ],
    ),
    (
        "Buscar actualizaciones…",
        [
            "Check for updates…",
            "Buscar atualizações…",
            "Rechercher des mises à jour…",
            "Nach Updates suchen…",
        ],
    ),
    (
        "Salir de Orion",
        [
            "Quit Orion",
            "Sair do Orion",
            "Quitter Orion",
            "Orion beenden",
        ],
    ),
    (
        "Paleta de comandos",
        [
            "Command palette",
            "Paleta de comandos",
            "Palette de commandes",
            "Befehlspalette",
        ],
    ),
    (
        "Siguiente tema",
        [
            "Next theme",
            "Próximo tema",
            "Thème suivant",
            "Nächstes Design",
        ],
    ),
    ("Todo", ["All", "Tudo", "Tout", "Alle"]),
    (
        "No hay ninguna pestaña abierta",
        [
            "No tab is open",
            "Nenhuma aba está aberta",
            "Aucun onglet n'est ouvert",
            "Kein Tab ist geöffnet",
        ],
    ),
    (
        "Solo hay una pestaña",
        [
            "Only one tab is open",
            "Só há uma aba",
            "Il n'y a qu'un seul onglet",
            "Es ist nur ein Tab geöffnet",
        ],
    ),
    (
        "Caben hasta 4 paneles: quita uno con su × o suelta la terminal en el centro de otro",
        [
            "Up to 4 panes fit: remove one with its × or drop the terminal in the middle of another",
            "Cabem até 4 painéis: remova um com o seu × ou solte o terminal no centro de outro",
            "Jusqu'à 4 volets tiennent : retirez-en un avec sa × ou déposez le terminal au centre d'un autre",
            "Bis zu 4 Felder passen: Entferne eins über sein × oder ziehe das Terminal in die Mitte eines anderen",
        ],
    ),
    (
        "Restaurar nombre",
        [
            "Restore name",
            "Restaurar nome",
            "Rétablir le nom",
            "Namen zurücksetzen",
        ],
    ),
    ("Color", ["Color", "Cor", "Couleur", "Farbe"]),
    (
        "Sin color",
        ["No color", "Sem cor", "Aucune couleur", "Keine Farbe"],
    ),
    ("Rojo", ["Red", "Vermelho", "Rouge", "Rot"]),
    ("Azul", ["Blue", "Azul", "Bleu", "Blau"]),
    ("Verde", ["Green", "Verde", "Vert", "Grün"]),
    ("Amarillo", ["Yellow", "Amarelo", "Jaune", "Gelb"]),
    ("Morado", ["Purple", "Roxo", "Violet", "Lila"]),
    ("Naranjo", ["Orange", "Laranja", "Orange", "Orange"]),
    ("Blanco", ["White", "Branco", "Blanc", "Weiß"]),
    ("Terminar", ["Finish", "Concluir", "Terminer", "Beenden"]),
    (
        "Soltar nodo",
        ["Unpin node", "Soltar nó", "Libérer le nœud", "Knoten lösen"],
    ),
    (
        "Volver a mover este nodo con la física",
        [
            "Let physics move this node again",
            "Deixar a física mover este nó novamente",
            "Laisser la physique déplacer ce nœud à nouveau",
            "Diesen Knoten wieder von der Physik bewegen lassen",
        ],
    ),
    (
        "Soltar fijados",
        ["Unpin all", "Soltar fixados", "Tout libérer", "Alle lösen"],
    ),
    (
        "Liberar todos los nodos fijados",
        [
            "Release all pinned nodes",
            "Liberar todos os nós fixados",
            "Libérer tous les nœuds épinglés",
            "Alle fixierten Knoten lösen",
        ],
    ),
    (
        "{path} · {incoming} entrantes · {outgoing} salientes · fijado (clic derecho para soltar)",
        [
            "{path} · {incoming} incoming · {outgoing} outgoing · pinned (right-click to unpin)",
            "{path} · {incoming} entrando · {outgoing} saindo · fixado (clique direito para soltar)",
            "{path} · {incoming} entrants · {outgoing} sortants · épinglé (clic droit pour libérer)",
            "{path} · {incoming} eingehend · {outgoing} ausgehend · fixiert (Rechtsklick zum Lösen)",
        ],
    ),
    (
        "Cargado desde caché (sin cambios)",
        [
            "Loaded from cache (no changes)",
            "Carregado do cache (sem alterações)",
            "Chargé depuis le cache (aucun changement)",
            "Aus dem Cache geladen (keine Änderungen)",
        ],
    ),
    (
        "Actualización incremental: {reparsed} reanalizados, {reused} reutilizados",
        [
            "Incremental update: {reparsed} reparsed, {reused} reused",
            "Atualização incremental: {reparsed} reanalisados, {reused} reutilizados",
            "Mise à jour incrémentale : {reparsed} réanalysés, {reused} réutilisés",
            "Inkrementelle Aktualisierung: {reparsed} neu analysiert, {reused} wiederverwendet",
        ],
    ),
    (
        "Análisis completo (caché actualizado)",
        [
            "Full scan (cache updated)",
            "Análise completa (cache atualizado)",
            "Analyse complète (cache mis à jour)",
            "Vollständige Analyse (Cache aktualisiert)",
        ],
    ),
    (
        "Actualizar caché de dependencias",
        [
            "Refresh dependency cache",
            "Atualizar cache de dependências",
            "Actualiser le cache des dépendances",
            "Abhängigkeits-Cache aktualisieren",
        ],
    ),
    (
        "Reanaliza los archivos de la carpeta y guarda el grafo en caché",
        [
            "Rescans the folder's files and saves the graph to cache",
            "Reanalisa os arquivos da pasta e salva o grafo no cache",
            "Réanalyse les fichiers du dossier et enregistre le graphe en cache",
            "Analysiert die Dateien im Ordner neu und speichert den Graphen im Cache",
        ],
    ),
    (
        "Limpiar cachés de grafos",
        [
            "Clean up graph caches",
            "Limpar caches de grafos",
            "Nettoyer les caches de graphes",
            "Graph-Caches aufräumen",
        ],
    ),
    (
        "Borra los cachés de carpetas que ya no existen",
        [
            "Deletes caches for folders that no longer exist",
            "Apaga os caches de pastas que não existem mais",
            "Supprime les caches des dossiers qui n'existent plus",
            "Löscht Caches von Ordnern, die nicht mehr existieren",
        ],
    ),
    (
        "Actualizando caché de dependencias…",
        [
            "Refreshing dependency cache…",
            "Atualizando cache de dependências…",
            "Actualisation du cache des dépendances…",
            "Abhängigkeits-Cache wird aktualisiert…",
        ],
    ),
    (
        "Caché actualizado: {n} archivos · {m} vínculos",
        [
            "Cache updated: {n} files · {m} links",
            "Cache atualizado: {n} arquivos · {m} vínculos",
            "Cache mis à jour : {n} fichiers · {m} liens",
            "Cache aktualisiert: {n} Dateien · {m} Verknüpfungen",
        ],
    ),
    (
        "No pude actualizar el caché de dependencias: {error}",
        [
            "Couldn't refresh the dependency cache: {error}",
            "Não consegui atualizar o cache de dependências: {error}",
            "Impossible d'actualiser le cache des dépendances : {error}",
            "Abhängigkeits-Cache konnte nicht aktualisiert werden: {error}",
        ],
    ),
    (
        "No había cachés de grafos obsoletos",
        [
            "No stale graph caches found",
            "Não havia caches de grafos obsoletos",
            "Aucun cache de graphe obsolète",
            "Keine veralteten Graph-Caches vorhanden",
        ],
    ),
    (
        "Se eliminó 1 caché de grafo obsoleto",
        [
            "Removed 1 stale graph cache",
            "1 cache de grafo obsoleto foi removido",
            "1 cache de graphe obsolète supprimé",
            "1 veralteter Graph-Cache entfernt",
        ],
    ),
    (
        "Se eliminaron {n} cachés de grafos obsoletos",
        [
            "Removed {n} stale graph caches",
            "{n} caches de grafos obsoletos foram removidos",
            "{n} caches de graphes obsolètes supprimés",
            "{n} veraltete Graph-Caches entfernt",
        ],
    ),
    (
        "No pude limpiar los cachés de grafos: {error}",
        [
            "Couldn't clean up graph caches: {error}",
            "Não consegui limpar os caches de grafos: {error}",
            "Impossible de nettoyer les caches de graphes : {error}",
            "Graph-Caches konnten nicht aufgeräumt werden: {error}",
        ],
    ),
    (
        "Copiar contexto",
        [
            "Copy context",
            "Copiar contexto",
            "Copier le contexte",
            "Kontext kopieren",
        ],
    ),
    (
        "Copiar archivo y sus dependencias para un modelo",
        [
            "Copy file and its dependencies for a model",
            "Copiar arquivo e suas dependências para um modelo",
            "Copier le fichier et ses dépendances pour un modèle",
            "Datei und ihre Abhängigkeiten für ein Modell kopieren",
        ],
    ),
    (
        "Contexto del nodo copiado al portapapeles",
        [
            "Node context copied to clipboard",
            "Contexto do nó copiado para a área de transferência",
            "Contexte du nœud copié dans le presse-papiers",
            "Knotenkontext in die Zwischenablage kopiert",
        ],
    ),
    (
        "Enviar al orquestador",
        [
            "Send to orchestrator",
            "Enviar ao orquestrador",
            "Envoyer à l'orchestrateur",
            "An Orchestrator senden",
        ],
    ),
    (
        "Abrir el orquestador con este nodo y sus dependencias como foco",
        [
            "Open the orchestrator with this node and its dependencies as focus",
            "Abrir o orquestrador com este nó e suas dependências como foco",
            "Ouvrir l'orchestrateur avec ce nœud et ses dépendances comme cible",
            "Den Orchestrator mit diesem Knoten und seinen Abhängigkeiten als Fokus öffnen",
        ],
    ),
    (
        "El orquestador ya tiene un plan activo; se copió el contexto al portapapeles",
            [
                "The orchestrator already has an active plan; context copied to clipboard",
                "O orquestrador já tem um plano ativo; contexto copiado para a área de transferência",
                "L'orchestrateur a déjà un plan actif ; contexte copié dans le presse-papiers",
                "Der Orchestrator hat bereits einen aktiven Plan; Kontext in die Zwischenablage kopiert",
            ],
        ),
        (
            "{hechas}/{total} terminadas",
            [
                "{hechas}/{total} finished",
                "{hechas}/{total} concluídas",
                "{hechas}/{total} terminées",
                "{hechas}/{total} fertig",
            ],
        ),
    ];
