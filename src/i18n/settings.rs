//! Traducciones de Configuración (`app::settings`) y palabras comunes. Cómo se usan: ver `i18n`.

pub(crate) static TABLE: &[(&str, [&str; 4])] = &[
    // Palabras comunes: las otras zonas las usan sin repetirlas en su tabla.
    ("Guardar", ["Save", "Salvar", "Enregistrer", "Speichern"]),
    ("Borrar", ["Delete", "Apagar", "Effacer", "Löschen"]),
    ("Abrir", ["Open", "Abrir", "Ouvrir", "Öffnen"]),
    ("Cerrar", ["Close", "Fechar", "Fermer", "Schließen"]),
    ("Cancelar", ["Cancel", "Cancelar", "Annuler", "Abbrechen"]),
    ("Aceptar", ["OK", "OK", "OK", "OK"]),
    ("Copiar", ["Copy", "Copiar", "Copier", "Kopieren"]),
    ("Pegar", ["Paste", "Colar", "Coller", "Einfügen"]),
    ("Eliminar", ["Remove", "Excluir", "Supprimer", "Entfernen"]),
    ("Quitar", ["Remove", "Remover", "Retirer", "Entfernen"]),
    ("Agregar", ["Add", "Adicionar", "Ajouter", "Hinzufügen"]),
    ("Editar", ["Edit", "Editar", "Modifier", "Bearbeiten"]),
    ("Volver", ["Back", "Voltar", "Retour", "Zurück"]),
    (
        "Actualizar",
        ["Update", "Atualizar", "Mettre à jour", "Aktualisieren"],
    ),
    (
        "Reintentar",
        ["Retry", "Tentar de novo", "Réessayer", "Erneut versuchen"],
    ),
    ("Probar", ["Test", "Testar", "Tester", "Testen"]),
    ("Detener", ["Stop", "Parar", "Arrêter", "Stoppen"]),
    (
        "Continuar",
        ["Continue", "Continuar", "Continuer", "Weiter"],
    ),
    (
        "Nueva pestaña",
        ["New tab", "Nova aba", "Nouvel onglet", "Neuer Tab"],
    ),
    // Configuración.
    (
        "Configuración",
        ["Settings", "Configurações", "Paramètres", "Einstellungen"],
    ),
    (
        "Configuración — Orion",
        [
            "Settings — Orion",
            "Configurações — Orion",
            "Paramètres — Orion",
            "Einstellungen — Orion",
        ],
    ),
    (
        "Apariencia",
        ["Appearance", "Aparência", "Apparence", "Darstellung"],
    ),
    ("Colores", ["Colors", "Cores", "Couleurs", "Farben"]),
    ("Fuente", ["Font", "Fonte", "Police", "Schriftart"]),
    ("Terminal", ["Terminal", "Terminal", "Terminal", "Terminal"]),
    ("Agentes", ["Agents", "Agentes", "Agents", "Agenten"]),
    (
        "Asistente",
        ["Assistant", "Assistente", "Assistant", "Assistent"],
    ),
    ("Consumo", ["Usage", "Consumo", "Consommation", "Verbrauch"]),
    ("Avanzado", ["Advanced", "Avançado", "Avancé", "Erweitert"]),
    (
        "El tema, lo que se ve detrás de la terminal y el tamaño de todo.",
        [
            "The theme, what shows behind the terminal and the size of everything.",
            "O tema, o que aparece atrás do terminal e o tamanho de tudo.",
            "Le thème, ce qu’on voit derrière le terminal et la taille de tout.",
            "Das Design, was hinter dem Terminal zu sehen ist und die Größe von allem.",
        ],
    ),
    (
        "Cambia colores sueltos del tema. Lo que no toques sigue al tema.",
        [
            "Change individual theme colors. Whatever you leave alone follows the theme.",
            "Mude cores específicas do tema. O que você não mexer segue o tema.",
            "Changez des couleurs du thème une par une. Le reste suit le thème.",
            "Ändere einzelne Farben des Designs. Alles andere folgt dem Design.",
        ],
    ),
    (
        "La letra de la terminal: cuál, de qué tamaño y cuánto aire entre líneas.",
        [
            "The terminal font: which one, how big and how much space between lines.",
            "A letra do terminal: qual, de que tamanho e quanto espaço entre linhas.",
            "La police du terminal : laquelle, sa taille et l’espace entre les lignes.",
            "Die Schrift des Terminals: welche, wie groß und wie viel Zeilenabstand.",
        ],
    ),
    (
        "Qué shell abren las pestañas nuevas y si Orion busca versiones nuevas.",
        [
            "Which shell new tabs open and whether Orion checks for new versions.",
            "Qual shell as novas abas abrem e se o Orion procura versões novas.",
            "Quel shell ouvrent les nouveaux onglets et si Orion cherche des mises à jour.",
            "Welche Shell neue Tabs öffnen und ob Orion nach neuen Versionen sucht.",
        ],
    ),
    (
        "Los agentes de código (Claude Code, Codex…) que Orion abre y entre los que reparte tareas.",
        [
            "The coding agents (Claude Code, Codex…) that Orion opens and splits tasks between.",
            "Os agentes de código (Claude Code, Codex…) que o Orion abre e entre os quais divide tarefas.",
            "Les agents de code (Claude Code, Codex…) qu’Orion ouvre et entre lesquels il répartit les tâches.",
            "Die Coding-Agenten (Claude Code, Codex…), die Orion öffnet und auf die es Aufgaben verteilt.",
        ],
    ),
    (
        "Un modelo que te explica por qué falló un comando y cómo arreglarlo.",
        [
            "A model that explains why a command failed and how to fix it.",
            "Um modelo que explica por que um comando falhou e como corrigi-lo.",
            "Un modèle qui explique pourquoi une commande a échoué et comment la corriger.",
            "Ein Modell, das erklärt, warum ein Befehl fehlschlug und wie man ihn repariert.",
        ],
    ),
    (
        "Topes diarios de tokens y de costo, para que ningún agente gaste de más.",
        [
            "Daily token and cost limits, so no agent overspends.",
            "Limites diários de tokens e de custo, para nenhum agente gastar demais.",
            "Plafonds quotidiens de jetons et de coût, pour qu’aucun agent ne dépense trop.",
            "Tageslimits für Tokens und Kosten, damit kein Agent zu viel ausgibt.",
        ],
    ),
    (
        "Ajustes que casi nunca hace falta tocar.",
        [
            "Settings you will rarely need to touch.",
            "Ajustes em que quase nunca é preciso mexer.",
            "Des réglages qu’il faut rarement toucher.",
            "Einstellungen, die man fast nie ändern muss.",
        ],
    ),
    (
        "Sin resultados",
        [
            "No results",
            "Nenhum resultado",
            "Aucun résultat",
            "Keine Ergebnisse",
        ],
    ),
    ("Buscar…", ["Search…", "Buscar…", "Rechercher…", "Suchen…"]),
    ("Idioma", ["Language", "Idioma", "Langue", "Sprache"]),
    (
        "El de los textos de Orion",
        [
            "The language of Orion’s text",
            "O dos textos do Orion",
            "Celle des textes d’Orion",
            "Die Sprache der Texte in Orion",
        ],
    ),
    (
        "Sistema ({idioma})",
        [
            "System ({idioma})",
            "Sistema ({idioma})",
            "Système ({idioma})",
            "System ({idioma})",
        ],
    ),
    ("Tema", ["Theme", "Tema", "Thème", "Design"]),
    (
        "Los colores de la terminal y de todas las ventanas de Orion",
        [
            "The colors of the terminal and every Orion window",
            "As cores do terminal e de todas as janelas do Orion",
            "Les couleurs du terminal et de toutes les fenêtres d’Orion",
            "Die Farben des Terminals und aller Orion-Fenster",
        ],
    ),
    (
        "Guardar como tema",
        [
            "Save as theme",
            "Salvar como tema",
            "Enregistrer comme thème",
            "Als Design speichern",
        ],
    ),
    (
        "Guarda los colores de ahora con un nombre, para volver a ellos",
        [
            "Saves the current colors under a name, so you can return to them",
            "Salva as cores atuais com um nome, para voltar a elas",
            "Enregistre les couleurs actuelles sous un nom, pour y revenir",
            "Speichert die aktuellen Farben unter einem Namen, um später zurückzukehren",
        ],
    ),
    (
        "Nombre del tema",
        [
            "Theme name",
            "Nome do tema",
            "Nom du thème",
            "Name des Designs",
        ],
    ),
    (
        "Borrar tema",
        [
            "Delete theme",
            "Apagar tema",
            "Supprimer le thème",
            "Design löschen",
        ],
    ),
    (
        "Quita de la lista este tema que guardaste",
        [
            "Removes this theme you saved from the list",
            "Remove da lista este tema que você salvou",
            "Retire de la liste ce thème que vous avez enregistré",
            "Entfernt dieses gespeicherte Design aus der Liste",
        ],
    ),
    (
        "Fondo",
        ["Background", "Fundo", "Arrière-plan", "Hintergrund"],
    ),
    (
        "Sólido, o translúcido para que se adivine lo que hay detrás",
        [
            "Solid, or translucent so you can sense what is behind",
            "Sólido, ou translúcido para entrever o que há atrás",
            "Opaque, ou translucide pour deviner ce qu’il y a derrière",
            "Deckend oder durchscheinend, sodass man das Dahinterliegende erahnt",
        ],
    ),
    ("Ninguno", ["None", "Nenhum", "Aucun", "Keiner"]),
    ("Acrílico", ["Acrylic", "Acrílico", "Acrylique", "Acryl"]),
    (
        "Mica: un tinte suave, casi sólido. Acrílico: desenfoca lo de atrás. En Windows 11 y macOS.",
        [
            "Mica: a soft, almost solid tint. Acrylic: blurs what is behind. On Windows 11 and macOS.",
            "Mica: um tom suave, quase sólido. Acrílico: desfoca o que está atrás. No Windows 11 e macOS.",
            "Mica : une teinte douce, presque opaque. Acrylique : floute l’arrière-plan. Sur Windows 11 et macOS.",
            "Mica: eine sanfte, fast deckende Tönung. Acryl: zeichnet den Hintergrund weich. Unter Windows 11 und macOS.",
        ],
    ),
    ("Escala", ["Scale", "Escala", "Échelle", "Skalierung"]),
    (
        "Agranda o achica todo Orion: textos, botones y terminal",
        [
            "Makes all of Orion bigger or smaller: text, buttons and terminal",
            "Aumenta ou diminui todo o Orion: textos, botões e terminal",
            "Agrandit ou réduit tout Orion : textes, boutons et terminal",
            "Vergrößert oder verkleinert ganz Orion: Texte, Schaltflächen und Terminal",
        ],
    ),
    (
        "También con {mas} y {menos} ({cero} vuelve a 100 %)",
        [
            "Also with {mas} and {menos} ({cero} resets to 100 %)",
            "Também com {mas} e {menos} ({cero} volta a 100 %)",
            "Aussi avec {mas} et {menos} ({cero} revient à 100 %)",
            "Auch mit {mas} und {menos} ({cero} setzt auf 100 % zurück)",
        ],
    ),
    (
        "Cambios sobre {tema}. Lo que no cambies sigue al tema; si eliges otro, se guardan como tema propio.",
        [
            "Changes to {tema}. Whatever you don’t change follows the theme; if you pick another, they’re saved as your own theme.",
            "Mudanças sobre {tema}. O que você não mudar segue o tema; se escolher outro, elas são salvas como tema próprio.",
            "Modifications de {tema}. Ce que vous ne changez pas suit le thème ; si vous en choisissez un autre, elles sont enregistrées comme thème personnel.",
            "Änderungen an {tema}. Was du nicht änderst, folgt dem Design; wählst du ein anderes, werden sie als eigenes Design gespeichert.",
        ],
    ),
    (
        "{tema} personalizado",
        [
            "{tema} custom",
            "{tema} personalizado",
            "{tema} personnalisé",
            "{tema} angepasst",
        ],
    ),
    (
        "Restablecer",
        ["Reset", "Restaurar", "Réinitialiser", "Zurücksetzen"],
    ),
    (
        "Volver todos los colores al tema",
        [
            "Reset all colors to the theme",
            "Voltar todas as cores ao tema",
            "Revenir aux couleurs du thème",
            "Alle Farben auf das Design zurücksetzen",
        ],
    ),
    (
        "Más colores",
        [
            "More colors",
            "Mais cores",
            "Plus de couleurs",
            "Mehr Farben",
        ],
    ),
    (
        "Esta fuente no es monoespaciada: en la terminal las letras pueden encimarse.",
        [
            "This font is not monospaced: letters may overlap in the terminal.",
            "Esta fonte não é monoespaçada: no terminal as letras podem se sobrepor.",
            "Cette police n’est pas à chasse fixe : les lettres peuvent se chevaucher dans le terminal.",
            "Diese Schrift ist nicht dicktengleich: Im Terminal können sich Zeichen überlappen.",
        ],
    ),
    (
        "Tamaño y espaciado",
        [
            "Size and spacing",
            "Tamanho e espaçamento",
            "Taille et espacement",
            "Größe und Abstand",
        ],
    ),
    ("Tamaño", ["Size", "Tamanho", "Taille", "Größe"]),
    (
        "Qué tan grande se ve la letra de la terminal",
        [
            "How big the terminal text looks",
            "O tamanho da letra do terminal",
            "La taille du texte dans le terminal",
            "Wie groß die Schrift im Terminal ist",
        ],
    ),
    (
        "Interlineado",
        ["Line height", "Entrelinha", "Interligne", "Zeilenhöhe"],
    ),
    (
        "Cuánto aire queda entre una línea y la siguiente",
        [
            "How much space is left between one line and the next",
            "Quanto espaço fica entre uma linha e a seguinte",
            "L’espace entre une ligne et la suivante",
            "Wie viel Platz zwischen den Zeilen bleibt",
        ],
    ),
    (
        "Familia",
        ["Family", "Família", "Famille", "Schriftfamilie"],
    ),
    (
        "Incluir proporcionales",
        [
            "Include proportional",
            "Incluir proporcionais",
            "Inclure les proportionnelles",
            "Proportionale anzeigen",
        ],
    ),
    (
        "Muestra también las fuentes de ancho variable, que no suelen cuadrar en una terminal",
        [
            "Also shows variable-width fonts, which rarely fit well in a terminal",
            "Mostra também as fontes de largura variável, que não costumam se encaixar num terminal",
            "Affiche aussi les polices à largeur variable, souvent mal adaptées à un terminal",
            "Zeigt auch Schriften mit variabler Breite, die selten in ein Terminal passen",
        ],
    ),
    (
        "Buscar fuente…",
        [
            "Search font…",
            "Buscar fonte…",
            "Rechercher une police…",
            "Schriftart suchen…",
        ],
    ),
    (
        "1 fuente",
        ["1 font", "1 fonte", "1 police", "1 Schriftart"],
    ),
    (
        "{n} fuentes",
        ["{n} fonts", "{n} fontes", "{n} polices", "{n} Schriftarten"],
    ),
    (
        "{cuantas} · Para agregar otra, arrastra un archivo .ttf u .otf a la ventana.",
        [
            "{cuantas} · To add another, drag a .ttf or .otf file onto the window.",
            "{cuantas} · Para adicionar outra, arraste um arquivo .ttf ou .otf para a janela.",
            "{cuantas} · Pour en ajouter, glissez un fichier .ttf ou .otf dans la fenêtre.",
            "{cuantas} · Zum Hinzufügen eine .ttf- oder .otf-Datei ins Fenster ziehen.",
        ],
    ),
    (
        "{familia} · {tamano} pt · interlineado {alto}",
        [
            "{familia} · {tamano} pt · line height {alto}",
            "{familia} · {tamano} pt · entrelinha {alto}",
            "{familia} · {tamano} pt · interligne {alto}",
            "{familia} · {tamano} pt · Zeilenhöhe {alto}",
        ],
    ),
    (
        "No encontré fuentes instaladas.",
        [
            "No installed fonts found.",
            "Não encontrei fontes instaladas.",
            "Aucune police installée trouvée.",
            "Keine installierten Schriftarten gefunden.",
        ],
    ),
    (
        "Ninguna fuente coincide con «{busqueda}».",
        [
            "No font matches “{busqueda}”.",
            "Nenhuma fonte corresponde a “{busqueda}”.",
            "Aucune police ne correspond à « {busqueda} ».",
            "Keine Schriftart passt zu „{busqueda}“.",
        ],
    ),
    (
        "Proporcional",
        [
            "Proportional",
            "Proporcional",
            "Proportionnelle",
            "Proportional",
        ],
    ),
    (
        "Shell por defecto",
        [
            "Default shell",
            "Shell padrão",
            "Shell par défaut",
            "Standard-Shell",
        ],
    ),
    (
        "El programa que recibe tus comandos en cada pestaña nueva",
        [
            "The program that receives your commands in each new tab",
            "O programa que recebe seus comandos em cada nova aba",
            "Le programme qui reçoit vos commandes dans chaque nouvel onglet",
            "Das Programm, das in jedem neuen Tab deine Befehle empfängt",
        ],
    ),
    (
        "Abre una pestaña nueva con {atajo}",
        [
            "Open a new tab with {atajo}",
            "Abra uma nova aba com {atajo}",
            "Ouvrez un nouvel onglet avec {atajo}",
            "Neuen Tab öffnen mit {atajo}",
        ],
    ),
    (
        "Estado de los agentes solo con color",
        [
            "Agent status as color only",
            "Estado dos agentes só com cor",
            "État des agents en couleur seulement",
            "Agentenstatus nur als Farbe",
        ],
    ),
    (
        "En la barra lateral, un punto de color en vez de «Trabajando», «Te espera»… Ocupa menos, si ya sabes qué dice cada color",
        [
            "In the sidebar, a colored dot instead of «Working», «Waiting for you»… Takes less space, if you already know what each color means",
            "Na barra lateral, um ponto colorido em vez de «Trabalhando», «Esperando você»… Ocupa menos, se você já sabe o que cada cor significa",
            "Dans la barre latérale, un point de couleur au lieu de «Au travail», «Vous attend»… Prend moins de place, si vous savez déjà ce que dit chaque couleur",
            "In der Seitenleiste ein farbiger Punkt statt «Arbeitet», «Wartet auf dich»… Braucht weniger Platz, wenn du schon weißt, was jede Farbe bedeutet",
        ],
    ),
    (
        "Morado: trabajando · Amarillo: te espera · Verde: terminó · Rojo: falló",
        [
            "Purple: working · Yellow: waiting for you · Green: finished · Red: failed",
            "Roxo: trabalhando · Amarelo: esperando você · Verde: terminou · Vermelho: falhou",
            "Violet : au travail · Jaune : vous attend · Vert : terminé · Rouge : échec",
            "Lila: arbeitet · Gelb: wartet auf dich · Grün: fertig · Rot: fehlgeschlagen",
        ],
    ),
    (
        "Buscar actualizaciones",
        [
            "Check for updates",
            "Procurar atualizações",
            "Rechercher les mises à jour",
            "Nach Updates suchen",
        ],
    ),
    (
        "Al abrir Orion, revisa en GitHub si hay una versión nueva y te avisa",
        [
            "When Orion opens, checks GitHub for a new version and lets you know",
            "Ao abrir o Orion, verifica no GitHub se há uma versão nova e avisa você",
            "À l’ouverture d’Orion, vérifie sur GitHub s’il existe une nouvelle version et vous prévient",
            "Prüft beim Start auf GitHub, ob es eine neue Version gibt, und sagt Bescheid",
        ],
    ),
    (
        "Cómo dibuja Orion en la pantalla. Déjalo en Automático salvo que algo se vea mal. Ahora: {motor}. Se aplica al reiniciar.",
        [
            "How Orion draws on screen. Leave it on Automatic unless something looks wrong. Now: {motor}. Applies after restart.",
            "Como o Orion desenha na tela. Deixe em Automático, a menos que algo pareça errado. Agora: {motor}. Vale ao reiniciar.",
            "La façon dont Orion dessine à l’écran. Laissez sur Automatique sauf problème d’affichage. Actuel : {motor}. Appliqué au redémarrage.",
            "Wie Orion auf den Bildschirm zeichnet. Auf Automatisch lassen, außer etwas sieht falsch aus. Aktuell: {motor}. Gilt nach Neustart.",
        ],
    ),
    (
        "Con qué se dibuja el texto de la terminal. En la GPU, repintar casi no usa la CPU. Ahora: {forma}. Se aplica al instante.",
        [
            "What draws the terminal text. On the GPU, repainting barely uses the CPU. Now: {forma}. Applies right away.",
            "O que desenha o texto do terminal. Na GPU, redesenhar quase não usa a CPU. Agora: {forma}. Vale na hora.",
            "Ce qui dessine le texte du terminal. Sur le GPU, redessiner n’utilise presque pas le CPU. Actuel : {forma}. Appliqué tout de suite.",
            "Womit der Terminaltext gezeichnet wird. Auf der GPU braucht das Neuzeichnen kaum CPU. Aktuell: {forma}. Gilt sofort.",
        ],
    ),
    (
        "Grilla de la terminal",
        [
            "Terminal grid",
            "Grade do terminal",
            "Grille du terminal",
            "Terminal-Raster",
        ],
    ),
    (
        "Automático usa la GPU si el motor es wgpu y hay una tarjeta de verdad. egui dibuja como siempre, con la CPU.",
        [
            "Automatic uses the GPU when the engine is wgpu and there is a real graphics card. egui draws as before, on the CPU.",
            "Automático usa a GPU se o motor for wgpu e houver uma placa de vídeo de verdade. egui desenha como sempre, na CPU.",
            "Automatique utilise le GPU si le moteur est wgpu et qu’il y a une vraie carte graphique. egui dessine comme avant, sur le CPU.",
            "Automatisch nutzt die GPU, wenn die Engine wgpu ist und es eine echte Grafikkarte gibt. egui zeichnet wie bisher, auf der CPU.",
        ],
    ),
    (
        "en la GPU",
        ["on the GPU", "na GPU", "sur le GPU", "auf der GPU"],
    ),
    (
        "con egui, en la CPU",
        [
            "with egui, on the CPU",
            "com egui, na CPU",
            "avec egui, sur le CPU",
            "mit egui, auf der CPU",
        ],
    ),
    ("GPU", ["GPU", "GPU", "GPU", "GPU"]),
    ("egui", ["egui", "egui", "egui", "egui"]),
    (
        "Motor gráfico",
        [
            "Graphics engine",
            "Motor gráfico",
            "Moteur graphique",
            "Grafik-Engine",
        ],
    ),
    (
        "Automático",
        ["Automatic", "Automático", "Automatique", "Automatisch"],
    ),
    // El tipo de tarjeta gráfica, entre paréntesis después de su nombre (`renderer::describe`).
    ("dedicada", ["dedicated", "dedicada", "dédiée", "dediziert"]),
    (
        "integrada",
        ["integrated", "integrada", "intégrée", "integriert"],
    ),
    ("virtual", ["virtual", "virtual", "virtuelle", "virtuell"]),
    (
        "por software",
        ["software", "por software", "logicielle", "Software"],
    ),
    (
        "Automático usa el nativo del sistema (DirectX 12 en Windows, Metal en macOS) y, si no arranca, prueba los demás. Cambia a OpenGL si algo se ve mal.",
        [
            "Automatic uses the system’s native one (DirectX 12 on Windows, Metal on macOS) and, if it fails to start, tries the others. Switch to OpenGL if something looks wrong.",
            "Automático usa o nativo do sistema (DirectX 12 no Windows, Metal no macOS) e, se não iniciar, tenta os outros. Mude para OpenGL se algo parecer errado.",
            "Automatique utilise le moteur natif du système (DirectX 12 sur Windows, Metal sur macOS) et, s’il ne démarre pas, essaie les autres. Passez à OpenGL en cas de problème d’affichage.",
            "Automatisch nutzt die native Schnittstelle des Systems (DirectX 12 unter Windows, Metal unter macOS) und probiert sonst die anderen. Bei Darstellungsfehlern auf OpenGL wechseln.",
        ],
    ),
    (
        "Todos estos ajustes en texto (config.toml), para editarlos a mano",
        [
            "All these settings as text (config.toml), to edit by hand",
            "Todos estes ajustes em texto (config.toml), para editar à mão",
            "Tous ces réglages en texte (config.toml), à modifier à la main",
            "Alle Einstellungen als Text (config.toml), zum Bearbeiten von Hand",
        ],
    ),
    (
        "Archivo de configuración",
        [
            "Configuration file",
            "Arquivo de configuração",
            "Fichier de configuration",
            "Konfigurationsdatei",
        ],
    ),
    (
        "No encuentro la carpeta de configuración.",
        [
            "I can’t find the configuration folder.",
            "Não encontro a pasta de configuração.",
            "Dossier de configuration introuvable.",
            "Konfigurationsordner nicht gefunden.",
        ],
    ),
    ("Total", ["Total", "Total", "Total", "Gesamt"]),
    (
        "theme.name vacío",
        [
            "theme.name is empty",
            "theme.name vazio",
            "theme.name est vide",
            "theme.name ist leer",
        ],
    ),
    (
        "theme.{clave}: '{valor}' no es #RRGGBB",
        [
            "theme.{clave}: '{valor}' is not #RRGGBB",
            "theme.{clave}: '{valor}' não é #RRGGBB",
            "theme.{clave} : '{valor}' n'est pas #RRGGBB",
            "theme.{clave}: '{valor}' ist nicht #RRGGBB",
        ],
    ),
    (
        "colors.{clave}: '{valor}' no es un color #RRGGBB",
        [
            "colors.{clave}: '{valor}' is not a #RRGGBB color",
            "colors.{clave}: '{valor}' não é uma cor #RRGGBB",
            "colors.{clave} : '{valor}' n'est pas une couleur #RRGGBB",
            "colors.{clave}: '{valor}' ist keine #RRGGBB-Farbe",
        ],
    ),
    (
        "línea {line}: {error}",
        [
            "line {line}: {error}",
            "linha {line}: {error}",
            "ligne {line} : {error}",
            "Zeile {line}: {error}",
        ],
    ),
    (
        "no conozco el idioma \"{valor}\"",
        [
            "unknown language \"{valor}\"",
            "idioma desconhecido \"{valor}\"",
            "langue inconnue « {valor} »",
            "unbekannte Sprache \"{valor}\"",
        ],
    ),
    (
        "daily_limit: hay más de un tope para {tool}",
        [
            "daily_limit: more than one limit for {tool}",
            "daily_limit: há mais de um limite para {tool}",
            "daily_limit : plus d'un plafond pour {tool}",
            "daily_limit: mehr als ein Limit für {tool}",
        ],
    ),
    (
        "daily_limit ({tool}): indica tokens o usd",
        [
            "daily_limit ({tool}): set tokens or usd",
            "daily_limit ({tool}): indique tokens ou usd",
            "daily_limit ({tool}) : indiquez tokens ou usd",
            "daily_limit ({tool}): gib tokens oder usd an",
        ],
    ),
    (
        "daily_limit ({tool}): tokens debe ser mayor que cero",
        [
            "daily_limit ({tool}): tokens must be greater than zero",
            "daily_limit ({tool}): tokens deve ser maior que zero",
            "daily_limit ({tool}) : tokens doit être supérieur à zéro",
            "daily_limit ({tool}): tokens muss größer als null sein",
        ],
    ),
    (
        "daily_limit ({tool}): usd debe ser finito y mayor que cero",
        [
            "daily_limit ({tool}): usd must be finite and greater than zero",
            "daily_limit ({tool}): usd deve ser finito e maior que zero",
            "daily_limit ({tool}) : usd doit être fini et supérieur à zéro",
            "daily_limit ({tool}): usd muss endlich und größer als null sein",
        ],
    ),
    (
        "no hay un tema \"{valor}\"",
        [
            "there is no theme \"{valor}\"",
            "não há um tema \"{valor}\"",
            "il n'y a pas de thème « {valor} »",
            "es gibt kein Design \"{valor}\"",
        ],
    ),
    (
        "no conozco la shell \"{valor}\"",
        [
            "unknown shell \"{valor}\"",
            "shell desconhecida \"{valor}\"",
            "shell inconnu « {valor} »",
            "unbekannte Shell \"{valor}\"",
        ],
    ),
    (
        "no hay un fondo \"{valor}\"",
        [
            "there is no background \"{valor}\"",
            "não há um fundo \"{valor}\"",
            "il n'y a pas de fond « {valor} »",
            "es gibt keinen Hintergrund \"{valor}\"",
        ],
    ),
    (
        "no conozco la forma de dibujar la grilla \"{valor}\"",
        [
            "unknown way to draw the grid \"{valor}\"",
            "forma de desenhar a grade desconhecida \"{valor}\"",
            "façon de dessiner la grille inconnue « {valor} »",
            "unbekannte Art, das Raster zu zeichnen \"{valor}\"",
        ],
    ),
    (
        "no conozco el motor gráfico \"{valor}\"",
        [
            "unknown graphics engine \"{valor}\"",
            "motor gráfico desconhecido \"{valor}\"",
            "moteur graphique inconnu « {valor} »",
            "unbekannte Grafik-Engine \"{valor}\"",
        ],
    ),
    (
        "no lo pude leer: {e}",
        [
            "couldn't read it: {e}",
            "não consegui ler: {e}",
            "lecture impossible : {e}",
            "konnte nicht gelesen werden: {e}",
        ],
    ),
    (
        "no encuentro la carpeta de configuración",
        [
            "I can’t find the configuration folder",
            "não encontro a pasta de configuração",
            "dossier de configuration introuvable",
            "Konfigurationsordner nicht gefunden",
        ],
    ),
];
