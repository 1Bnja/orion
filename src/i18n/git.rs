//! Traducciones de la zona `git`. Cómo se usan: ver `i18n`.

pub(crate) static TABLE: &[(&str, [&str; 4])] = &[
    ("Cambios de {branch}", ["Changes in {branch}", "Mudanças de {branch}", "Modifications de {branch}", "Änderungen von {branch}"]),
    ("Lo que hizo el agente en su rama, para fusionarlo en {into}", ["What the agent did on its branch, to merge it into {into}", "O que o agente fez na sua branch, para fundi-la em {into}", "Ce que l'agent a fait sur sa branche, pour la fusionner dans {into}", "Was der Agent auf seinem Branch getan hat, um es in {into} zusammenzuführen"]),
    ("Cerrar (Esc)", ["Close (Esc)", "Fechar (Esc)", "Fermer (Échap)", "Schließen (Esc)"]),
    ("La rama no tiene commits propios", ["The branch has no commits of its own", "A branch não tem commits próprios", "La branche n'a pas de commits propres", "Der Branch hat keine eigenen Commits"]),
    ("1 commit", ["1 commit", "1 commit", "1 commit", "1 Commit"]),
    ("{n} commits", ["{n} commits", "{n} commits", "{n} commits", "{n} Commits"]),
    ("Hay cambios sin commitear en el worktree.", ["There are uncommitted changes in the worktree.", "Há mudanças sem commit no worktree.", "Il y a des modifications non commitées dans le worktree.", "Im Worktree gibt es nicht committete Änderungen."]),
    ("Se borran el worktree y la rama {branch}, incluidos los cambios sin guardar. No se puede deshacer.", ["The worktree and branch {branch} will be deleted, including unsaved changes. This cannot be undone.", "Vão ser apagados o worktree e a branch {branch}, incluindo as mudanças não salvas. Não dá para desfazer.", "Le worktree et la branche {branch} vont être supprimés, y compris les modifications non enregistrées. Impossible à annuler.", "Der Worktree und der Branch {branch} werden gelöscht, einschließlich nicht gespeicherter Änderungen. Das lässt sich nicht rückgängig machen."]),
    ("Descartar rama…", ["Discard branch…", "Descartar branch…", "Abandonner la branche…", "Branch verwerfen…"]),
    ("Descartar", ["Discard", "Descartar", "Abandonner", "Verwerfen"]),
    ("Fusionar en {into}", ["Merge into {into}", "Fundir em {into}", "Fusionner dans {into}", "In {into} zusammenführen"]),
    ("ahora", ["now", "agora", "maintenant", "jetzt"]),
    ("hace {n} min", ["{n} min ago", "há {n} min", "il y a {n} min", "vor {n} Min."]),
    ("hace {n} h", ["{n} h ago", "há {n} h", "il y a {n} h", "vor {n} Std."]),
    ("hace {n} d", ["{n} d ago", "há {n} d", "il y a {n} j", "vor {n} T."]),
    ("hace 1 mes", ["1 month ago", "há 1 mês", "il y a 1 mois", "vor 1 Monat"]),
    ("hace {n} meses", ["{n} months ago", "há {n} meses", "il y a {n} mois", "vor {n} Monaten"]),
    ("hace {n} a", ["{n} y ago", "há {n} a", "il y a {n} a", "vor {n} J."]),
    ("Buscar por asunto, autor, hash o ref…", ["Search by subject, author, hash or ref…", "Buscar por assunto, autor, hash ou ref…", "Chercher par sujet, auteur, hash ou ref…", "Nach Betreff, Autor, Hash oder Ref suchen…"]),
    ("Remotas", ["Remotes", "Remotas", "Distantes", "Remote"]),
    ("Tags", ["Tags", "Tags", "Tags", "Tags"]),
    ("Refrescar", ["Refresh", "Atualizar", "Actualiser", "Aktualisieren"]),
    ("RAMA / TAG", ["BRANCH / TAG", "BRANCH / TAG", "BRANCHE / TAG", "BRANCH / TAG"]),
    ("GRAFO", ["GRAPH", "GRAFO", "GRAPHE", "GRAPH"]),
    ("MENSAJE", ["MESSAGE", "MENSAGEM", "MESSAGE", "NACHRICHT"]),
    ("FECHA", ["DATE", "DATA", "DATE", "DATUM"]),
    ("No hay commits que mostrar.", ["There are no commits to show.", "Não há commits para mostrar.", "Il n'y a aucun commit à afficher.", "Keine Commits zum Anzeigen."]),
    ("Cargar más", ["Load more", "Carregar mais", "Charger plus", "Mehr laden"]),
    ("// WIP · {n} archivo", ["// WIP · {n} file", "// WIP · {n} arquivo", "// WIP · {n} fichier", "// WIP · {n} Datei"]),
    ("// WIP · {n} archivos", ["// WIP · {n} files", "// WIP · {n} arquivos", "// WIP · {n} fichiers", "// WIP · {n} Dateien"]),
    ("Cambios sin commitear: clic para prepararlos y commitear", ["Uncommitted changes: click to stage them and commit", "Mudanças sem commit: clique para prepará-las e commitar", "Modifications non commitées : cliquer pour les préparer et les committer", "Nicht committete Änderungen: klicken, um sie vorzubereiten und zu committen"]),
    ("Plegar {name}", ["Collapse {name}", "Recolher {name}", "Replier {name}", "{name} einklappen"]),
    ("Plegar la rama fusionada", ["Collapse merged branch", "Recolher a branch fundida", "Replier la branche fusionnée", "Zusammengeführten Branch einklappen"]),
    ("Abrir el PR #{n}
{url}", ["Open PR #{n}
{url}", "Abrir o PR #{n}
{url}", "Ouvrir la PR #{n}
{url}", "PR #{n} öffnen
{url}"]),
    ("la carga se interrumpió", ["loading was interrupted", "o carregamento foi interrompido", "le chargement a été interrompu", "das Laden wurde unterbrochen"]),
    ("No se pudo leer", ["Could not read", "Não foi possível ler", "Impossible de lire", "Konnte nicht gelesen werden"]),
    ("Cargando…", ["Loading…", "Carregando…", "Chargement…", "Wird geladen…"]),
    ("No pude leer el grafo: {e}", ["Could not read the graph: {e}", "Não consegui ler o grafo: {e}", "Je n'ai pas pu lire le graphe : {e}", "Der Graph konnte nicht gelesen werden: {e}"]),
    ("Fetch", ["Fetch", "Fetch", "Fetch", "Fetch"]),
    ("Pull", ["Pull", "Pull", "Pull", "Pull"]),
    ("Pull (solo fast-forward)", ["Pull (fast-forward only)", "Pull (somente fast-forward)", "Pull (fast-forward uniquement)", "Pull (nur Fast-Forward)"]),
    ("Pull con rebase", ["Pull with rebase", "Pull com rebase", "Pull avec rebase", "Pull mit Rebase"]),
    ("Traer los commits nuevos del remoto", ["Fetch the new commits from the remote", "Trazer os commits novos do remoto", "Récupérer les nouveaux commits du distant", "Neue Commits vom Remote holen"]),
    ("El remoto tiene {n} commit(s) que no tienes", ["The remote has {n} commit(s) you don't have", "O remoto tem {n} commit(s) que você não tem", "Le distant a {n} commit(s) que vous n'avez pas", "Das Remote hat {n} Commit(s), die du nicht hast"]),
    ("Push", ["Push", "Push", "Push", "Push"]),
    ("Subir tu rama al remoto", ["Push your branch to the remote", "Enviar sua branch ao remoto", "Envoyer votre branche au distant", "Deine Branch zum Remote hochladen"]),
    ("Tienes {n} commit(s) sin subir", ["You have {n} commit(s) not pushed", "Você tem {n} commit(s) sem enviar", "Vous avez {n} commit(s) non envoyé(s)", "Du hast {n} Commit(s), die nicht hochgeladen sind"]),
    ("{b} no tiene upstream: se sube a origin y queda configurado.", ["{b} has no upstream: it gets pushed to origin and set up", "{b} não tem upstream: será enviada ao origin e configurada", "{b} n'a pas d'upstream : elle sera envoyée à origin et configurée", "{b} hat keinen Upstream: sie wird zu origin hochgeladen und eingerichtet."]),
    ("Push de {b}", ["Push {b}", "Push de {b}", "Push de {b}", "Push von {b}"]),
    ("Push con force-with-lease…", ["Push with force-with-lease…", "Push com force-with-lease…", "Push avec force-with-lease…", "Push mit force-with-lease…"]),
    ("Push forzado de {b}", ["Force push of {b}", "Push forçado de {b}", "Push forcé de {b}", "Force-Push von {b}"]),
    ("Reemplaza la rama del remoto por la tuya. Si alguien subió commits que no tienes, git lo rechaza (force-with-lease); si no, lo que había en el remoto y no está en tu rama se pierde.", ["Replaces the remote branch with yours. If someone pushed commits you don't have, git rejects it (force-with-lease); otherwise, whatever was on the remote and isn't in your branch is lost.", "Substitui a branch do remoto pela sua. Se alguém enviou commits que você não tem, o git recusa (force-with-lease); se não, o que estava no remoto e não está na sua branch se perde.", "Remplace la branche du distant par la vôtre. Si quelqu'un a envoyé des commits que vous n'avez pas, git le refuse (force-with-lease) ; sinon, ce qui se trouvait sur le distant et pas dans votre branche est perdu.", "Ersetzt den Branch auf dem Remote durch deinen. Hat jemand Commits hochgeladen, die du nicht hast, lehnt git das ab (force-with-lease); andernfalls geht verloren, was auf dem Remote war und nicht in deinem Branch ist."]),
    ("Push forzado", ["Force push", "Push forçado", "Push forcé", "Force-Push"]),
    ("sin upstream", ["no upstream", "sem upstream", "sans upstream", "kein Upstream"]),
    ("Rama", ["Branch", "Branch", "Branche", "Branch"]),
    ("Stash", ["Stash", "Stash", "Stash", "Stash"]),
    ("Pop", ["Pop", "Pop", "Pop", "Pop"]),
    ("Crear PR", ["Create PR", "Criar PR", "Créer une PR", "PR erstellen"]),
    ("Crear PR…", ["Create PR…", "Criar PR…", "Créer une PR…", "PR erstellen…"]),
    ("Crear PR (solo de la rama actual)", ["Create PR (current branch only)", "Criar PR (só da branch atual)", "Créer une PR (branche actuelle seulement)", "PR erstellen (nur aktueller Branch)"]),
    ("Pop del stash", ["Pop of the stash", "Pop do stash", "Pop du stash", "Pop des Stashes"]),
    ("Aplicar el stash", ["Apply the stash", "Aplicar o stash", "Appliquer le stash", "Stash anwenden"]),
    ("Aplicar", ["Apply", "Aplicar", "Appliquer", "Anwenden"]),
    ("Borrar…", ["Delete…", "Apagar…", "Supprimer…", "Löschen…"]),
    ("Borrar la rama remota…", ["Delete the remote branch…", "Apagar a branch remota…", "Supprimer la branche distante…", "Remote-Branch löschen…"]),
    ("Crear la rama local que la sigue", ["Create the local branch that tracks it", "Criar a branch local que a acompanha", "Créer la branche locale qui la suit", "Lokalen Branch anlegen, der ihm folgt"]),
    ("Seguir {name}", ["Track {name}", "Seguir {name}", "Suivre {name}", "{name} verfolgen"]),
    ("Borrar {name} del remoto", ["Delete {name} from the remote", "Apagar {name} do remoto", "Supprimer {name} du distant", "{name} vom Remote löschen"]),
    ("Se borra la rama en el servidor, para todos.", ["The branch is deleted on the server, for everyone.", "A branch é apagada no servidor, para todos.", "La branche est supprimée sur le serveur, pour tout le monde.", "Der Branch wird auf dem Server gelöscht, für alle."]),
    ("Borrar tag", ["Delete tag", "Apagar tag", "Supprimer le tag", "Tag löschen"]),
    ("Borrar el tag {name}", ["Delete tag {name}", "Apagar o tag {name}", "Supprimer le tag {name}", "Tag {name} löschen"]),
    ("Borrar {stash}", ["Delete {stash}", "Apagar {stash}", "Supprimer {stash}", "{stash} löschen"]),
    ("Se pierden los cambios guardados en este stash:
{stash}", ["The changes saved in this stash will be lost:
{stash}", "As mudanças guardadas neste stash serão perdidas:
{stash}", "Les modifications enregistrées dans ce stash seront perdues :
{stash}", "Die in diesem Stash gespeicherten Änderungen gehen verloren:
{stash}"]),
    ("Abrir una terminal aquí", ["Open a terminal here", "Abrir um terminal aqui", "Ouvrir un terminal ici", "Hier ein Terminal öffnen"]),
    ("Rama nueva", ["New branch", "Nova branch", "Nouvelle branche", "Neuer Branch"]),
    ("Tag nuevo", ["New tag", "Nova tag", "Nouveau tag", "Neuer Tag"]),
    ("Renombrar {old}", ["Rename {old}", "Renomear {old}", "Renommer {old}", "{old} umbenennen"]),
    ("Renombrar", ["Rename", "Renomear", "Renommer", "Umbenennen"]),
    ("Renombrar…", ["Rename…", "Renomear…", "Renommer…", "Umbenennen…"]),
    ("Pull request de {head}", ["Pull request from {head}", "Pull request de {head}", "Pull request de {head}", "Pull Request von {head}"]),
    ("Cancelar (Esc)", ["Cancel (Esc)", "Cancelar (Esc)", "Annuler (Échap)", "Abbrechen (Esc)"]),
    ("En {at}", ["On {at}", "Em {at}", "Sur {at}", "Auf {at}"]),
    ("Nombre", ["Name", "Nome", "Nom", "Name"]),
    ("Cambiarse a la rama", ["Switch to the branch", "Mudar para a branch", "Basculer sur la branche", "Zum Branch wechseln"]),
    ("Título", ["Title", "Título", "Titre", "Titel"]),
    ("Descripción", ["Description", "Descrição", "Description", "Beschreibung"]),
    ("Rama base", ["Base branch", "Branch base", "Branche de base", "Basis-Branch"]),
    ("Subir {head} antes de crear el PR", ["Push {head} before creating the PR", "Enviar {head} antes de criar o PR", "Envoyer {head} avant de créer la PR", "{head} hochladen, bevor der PR erstellt wird"]),
    ("GitHub solo puede abrir el PR si la rama está en el remoto", ["GitHub can only open the PR if the branch is on the remote", "O GitHub só consegue abrir o PR se a branch estiver no remoto", "GitHub ne peut ouvrir la PR que si la branche est sur le distant", "GitHub kann den PR nur öffnen, wenn der Branch auf dem Remote liegt"]),
    ("PR creado", ["PR created", "PR criado", "PR créée", "PR erstellt"]),
    ("Abrir en el navegador", ["Open in the browser", "Abrir no navegador", "Ouvrir dans le navigateur", "Im Browser öffnen"]),
    ("Puedes abrirlo a mano en GitHub:", ["You can open it by hand on GitHub:", "Você pode abri-lo manualmente no GitHub:", "Vous pouvez l'ouvrir à la main sur GitHub :", "Du kannst es auf GitHub manuell öffnen:"]),
    ("Abrir la comparación", ["Open the comparison", "Abrir a comparação", "Ouvrir la comparaison", "Vergleich öffnen"]),
    ("origin no es un repo de GitHub: no hay página para abrirlo a mano.", ["origin is not a GitHub repo: there's no page to open it by hand.", "origin não é um repo do GitHub: não há página para abri-lo manualmente.", "origin n'est pas un dépôt GitHub : il n'y a pas de page pour l'ouvrir à la main.", "origin ist kein GitHub-Repo: es gibt keine Seite, um es manuell zu öffnen."]),
    ("Crear la rama {name}", ["Create branch {name}", "Criar a branch {name}", "Créer la branche {name}", "Branch {name} erstellen"]),
    ("Crear el tag {name}", ["Create tag {name}", "Criar a tag {name}", "Créer le tag {name}", "Tag {name} erstellen"]),
    ("Crear", ["Create", "Criar", "Créer", "Erstellen"]),
    ("El push de {head} falló:
{e}", ["The push of {head} failed:
{e}", "O push de {head} falhou:
{e}", "Le push de {head} a échoué :
{e}", "Das Push von {head} ist fehlgeschlagen:
{e}"]),
    ("Checkout…", ["Checkout…", "Checkout…", "Checkout…", "Checkout…"]),
    ("Checkout", ["Checkout", "Checkout", "Checkout", "Checkout"]),
    ("Checkout de {name}", ["Checkout of {name}", "Checkout de {name}", "Checkout de {name}", "Checkout von {name}"]),
    ("HEAD queda suelto (detached): los commits que hagas ahí no quedan en ninguna rama hasta que crees una.", ["HEAD is detached: the commits you make there won't belong to any branch until you create one.", "O HEAD fica solto (detached): os commits que você fizer ali não ficam em nenhuma branch até você criar uma.", "HEAD devient détaché : les commits que vous faites là ne sont rattachés à aucune branche tant que vous n'en créez pas une.", "HEAD wird losgelöst (detached): Die Commits, die du dort machst, gehören zu keinem Branch, bis du einen anlegst."]),
    ("Crear rama aquí…", ["Create branch here…", "Criar branch aqui…", "Créer une branche ici…", "Branch hier erstellen…"]),
    ("Crear tag aquí…", ["Create tag here…", "Criar tag aqui…", "Créer un tag ici…", "Tag hier erstellen…"]),
    ("Cherry-pick", ["Cherry-pick", "Cherry-pick", "Cherry-pick", "Cherry-pick"]),
    ("Cherry-pick de {name}", ["Cherry-pick of {name}", "Cherry-pick de {name}", "Cherry-pick de {name}", "Cherry-pick von {name}"]),
    ("Revert", ["Revert", "Reverter", "Revert", "Revert"]),
    ("Revert de {name}", ["Revert of {name}", "Reverter {name}", "Revert de {name}", "Revert von {name}"]),
    ("Reset {mode} de {branch} aquí", ["Reset {mode} of {branch} here", "Reset {mode} de {branch} aqui", "Reset {mode} de {branch} ici", "Reset {mode} von {branch} hier"]),
    ("Reset hard de {branch} aquí…", ["Reset hard of {branch} here…", "Reset hard de {branch} aqui…", "Reset hard de {branch} ici…", "Reset hard von {branch} hier…"]),
    ("Reset hard de {branch} a {name}", ["Reset hard of {branch} to {name}", "Reset hard de {branch} para {name}", "Reset hard de {branch} vers {name}", "Reset hard von {branch} auf {name}"]),
    ("Se pierden todos los cambios sin commitear (preparados o no) y los commits de la rama posteriores a este. No se puede deshacer.", ["All uncommitted changes (staged or not) are lost, along with the branch's commits after this one. This can't be undone.", "Perdem-se todas as mudanças não commitadas (preparadas ou não) e os commits da branch posteriores a este. Não dá para desfazer.", "Toutes les modifications non commitées (préparées ou non) sont perdues, ainsi que les commits de la branche postérieurs à celui-ci. Impossible à annuler.", "Alle nicht committeten Änderungen (vorbereitet oder nicht) gehen verloren, ebenso die Commits des Branchs nach diesem. Das lässt sich nicht rückgängig machen."]),
    ("Copiar hash", ["Copy hash", "Copiar hash", "Copier le hash", "Hash kopieren"]),
    ("Merge de {name}", ["Merge of {name}", "Merge de {name}", "Merge de {name}", "Merge von {name}"]),
    ("Rebase de {into} sobre {name}", ["Rebase of {into} onto {name}", "Rebase de {into} sobre {name}", "Rebase de {into} sur {name}", "Rebase von {into} auf {name}"]),
    ("Rebase sobre {name}", ["Rebase onto {name}", "Rebase sobre {name}", "Rebase sur {name}", "Rebase auf {name}"]),
    ("Continuar el {op}", ["Continue the {op}", "Continuar o {op}", "Continuer le {op}", "{op} fortsetzen"]),
    ("Abortar el {name}", ["Abort the {name}", "Abortar o {name}", "Abandonner le {name}", "{name} abbrechen"]),
    ("Todo vuelve a como estaba antes de empezar: se pierden los conflictos que ya resolviste. No se puede deshacer.", ["Everything goes back to how it was before starting: the conflicts you already resolved are lost. This can't be undone.", "Tudo volta a como estava antes de começar: perdem-se os conflitos que você já resolveu. Não dá para desfazer.", "Tout revient à l'état d'avant : les conflits que vous avez déjà résolus sont perdus. Impossible à annuler.", "Alles wird auf den Stand von vorher zurückgesetzt: Die Konflikte, die du schon gelöst hast, gehen verloren. Das lässt sich nicht rückgängig machen."]),
    ("Abortar", ["Abort", "Abortar", "Abandonner", "Abbrechen"]),
    ("{op} en curso · {n} conflicto", ["{op} in progress · {n} conflict", "{op} em andamento · {n} conflito", "{op} en cours · {n} conflit", "{op} läuft · {n} Konflikt"]),
    ("{op} en curso · {n} conflictos", ["{op} in progress · {n} conflicts", "{op} em andamento · {n} conflitos", "{op} en cours · {n} conflits", "{op} läuft · {n} Konflikte"]),
    ("{what} falló", ["{what} failed", "{what} falhou", "{what} a échoué", "{what} ist fehlgeschlagen"]),
    ("Quitar bloque", ["Remove hunk", "Remover bloco", "Retirer le bloc", "Block entfernen"]),
    ("Preparar bloque", ["Stage hunk", "Preparar bloco", "Indexer le bloc", "Block bereitstellen"]),
    ("En conflicto", ["Conflicted", "Em conflito", "En conflit", "Im Konflikt"]),
    ("Usar el mío", ["Use mine", "Usar o meu", "Garder le mien", "Meine verwenden"]),
    ("Usar el de ellos", ["Use theirs", "Usar o deles", "Garder le leur", "Deren verwenden"]),
    ("Abrir en editor", ["Open in editor", "Abrir no editor", "Ouvrir dans l'éditeur", "Im Editor öffnen"]),
    ("Sin preparar", ["Unstaged", "Sem preparar", "Non indexés", "Nicht bereitgestellt"]),
    ("Preparar todo", ["Stage all", "Preparar tudo", "Tout indexer", "Alles bereitstellen"]),
    ("Preparar", ["Stage", "Preparar", "Indexer", "Bereitstellen"]),
    ("Descartar…", ["Discard…", "Descartar…", "Abandonner…", "Verwerfen…"]),
    ("Preparar {path}", ["Stage {path}", "Preparar {path}", "Indexer {path}", "{path} bereitstellen"]),
    ("Descartar {path}", ["Discard {path}", "Descartar {path}", "Abandonner {path}", "{path} verwerfen"]),
    ("Se pierden los cambios sin preparar de este archivo (si es nuevo, se borra). No se puede deshacer.", ["Unstaged changes in this file are lost (if it's new, it's deleted). This can't be undone.", "As mudanças não preparadas deste arquivo se perdem (se for novo, é apagado). Não dá para desfazer.", "Les modifications non indexées de ce fichier sont perdues (s'il est nouveau, il est supprimé). Impossible à annuler.", "Die nicht bereitgestellten Änderungen dieser Datei gehen verloren (ist sie neu, wird sie gelöscht). Das lässt sich nicht rückgängig machen."]),
    ("Preparados", ["Staged", "Preparados", "Indexés", "Bereitgestellt"]),
    ("Quitar todo", ["Remove all", "Remover tudo", "Tout retirer", "Alles entfernen"]),
    ("Quitar {path}", ["Remove {path}", "Remover {path}", "Retirer {path}", "{path} entfernen"]),
    ("Resolver {path}", ["Resolve {path}", "Resolver {path}", "Résoudre {path}", "{path} auflösen"]),
    ("Resumen: qué cambia, en una línea", ["Summary: what changes, in one line", "Resumo: o que muda, em uma linha", "Résumé : ce qui change, en une ligne", "Zusammenfassung: was sich ändert, in einer Zeile"]),
    ("Descripción: por qué cambia y qué hay que saber para revisarlo", ["Description: why it changes and what to know to review it", "Descrição: por que muda e o que saber para revisar", "Description : pourquoi cela change et ce qu'il faut savoir pour le relire", "Beschreibung: warum es sich ändert und was man zum Prüfen wissen muss"]),
    ("1 línea pasa de {w} caracteres", ["1 line is over {w} characters", "1 linha passa de {w} caracteres", "1 ligne dépasse {w} caractères", "1 Zeile ist länger als {w} Zeichen"]),
    ("{n} líneas pasan de {w} caracteres", ["{n} lines are over {w} characters", "{n} linhas passam de {w} caracteres", "{n} lignes dépassent {w} caractères", "{n} Zeilen sind länger als {w} Zeichen"]),
    ("Ajustar a {w}", ["Wrap at {w}", "Quebrar em {w}", "Couper à {w}", "Auf {w} umbrechen"]),
    ("Corta las líneas largas en palabras, sin juntar las cortas", ["Wraps the long lines at word breaks, without joining the short ones", "Quebra as linhas longas em palavras, sem juntar as curtas", "Coupe les lignes longues aux mots, sans joindre les courtes", "Bricht lange Zeilen an Wortgrenzen um, ohne kurze zusammenzuziehen"]),
    ("Cambia el último commit", ["Changes the last commit", "Altera o último commit", "Modifie le dernier commit", "Ändert den letzten Commit"]),
    ("Amend", ["Amend", "Amend", "Amend", "Amend"]),
    ("Leer el último commit", ["Read the last commit", "Ler o último commit", "Lire le dernier commit", "Letzten Commit lesen"]),
    ("Commit", ["Commit", "Commit", "Commit", "Commit"]),
    ("Commit y push", ["Commit and push", "Commit e push", "Commit et push", "Commit und Push"]),
    ("Commit corregido", ["Commit amended", "Commit corrigido", "Commit corrigé", "Commit korrigiert"]),
    ("{what}{hash} hecho y subido", ["{what}{hash} done and pushed", "{what}{hash} feito e enviado", "{what}{hash} fait et envoyé", "{what}{hash} erledigt und hochgeladen"]),
    ("{what}{hash} hecho", ["{what}{hash} done", "{what}{hash} feito", "{what}{hash} fait", "{what}{hash} erledigt"]),
    ("El commit quedó hecho, pero el push falló:
{e}", ["The commit was made, but the push failed:
{e}", "O commit foi feito, mas o push falhou:
{e}", "Le commit a été fait, mais le push a échoué :
{e}", "Der Commit wurde erstellt, aber das Push ist fehlgeschlagen:
{e}"]),
    ("El cambio de rama quedó hecho, pero el pull falló:
{e}", ["The branch was switched, but the pull failed:
{e}", "A troca de branch foi feita, mas o pull falhou:
{e}", "Le changement de branche a été fait, mais le pull a échoué :
{e}", "Der Branch wurde gewechselt, aber das Pull ist fehlgeschlagen:
{e}"]),
    ("la operación se interrumpió", ["the operation was interrupted", "a operação foi interrompida", "l'opération a été interrompue", "der Vorgang wurde unterbrochen"]),
    ("{label}: listo", ["{label}: done", "{label}: pronto", "{label} : terminé", "{label}: fertig"]),
    ("Borrar ramas ya fusionadas", ["Delete merged branches", "Apagar branches já fundidas", "Supprimer les branches déjà fusionnées", "Bereits fusionierte Branches löschen"]),
    ("Su trabajo ya está en {into}. Se borran estas ramas locales (las del remoto quedan):
{list}", ["Your work is already in {into}. These local branches are deleted (the remote ones stay):
{list}", "Seu trabalho já está em {into}. Estas branches locais serão apagadas (as do remoto ficam):
{list}", "Votre travail est déjà dans {into}. Ces branches locales sont supprimées (celles du distant restent) :
{list}", "Deine Arbeit ist bereits in {into}. Diese lokalen Branches werden gelöscht (die auf dem Remote bleiben):
{list}"]),
    ("
• {branch} (y su worktree)", ["
• {branch} (and its worktree)", "
• {branch} (e o worktree dele)", "
• {branch} (et son worktree)", "
• {branch} (und sein Worktree)"]),
    ("
• {branch}", ["
• {branch}", "
• {branch}", "
• {branch}", "
• {branch}"]),
    ("{e}

Si la borras igual, se pierden los commits que no estén en otra rama.", ["{e}

If you delete it anyway, the commits that aren't in another branch are lost.", "{e}

Se apagar mesmo assim, perdem-se os commits que não estão em outra branch.", "{e}

Si vous la supprimez quand même, les commits absents d'une autre branche sont perdus.", "{e}

Löschst du sie trotzdem, gehen die Commits verloren, die in keinem anderen Branch sind."]),
    ("Forzar el borrado de {name}", ["Force delete of {name}", "Forçar a exclusão de {name}", "Forcer la suppression de {name}", "{name} erzwungen löschen"]),
    ("Borrar igual", ["Delete anyway", "Apagar mesmo assim", "Supprimer quand même", "Trotzdem löschen"]),
    ("Borrar la rama {name}", ["Delete branch {name}", "Apagar a branch {name}", "Supprimer la branche {name}", "Branch {name} löschen"]),
    ("Se borra la rama local (la del remoto queda). Si está abierta en un worktree de un agente sin cambios sin guardar, también se quita.", ["The local branch is deleted (the remote one stays). If it's open in an agent's worktree with no unsaved changes, that is removed too.", "A branch local é apagada (a do remoto fica). Se ela estiver aberta no worktree de um agente sem mudanças não salvas, ele também é removido.", "La branche locale est supprimée (celle du distant reste). Si elle est ouverte dans le worktree d'un agent sans modifications non enregistrées, celui-ci est aussi retiré.", "Der lokale Branch wird gelöscht (der auf dem Remote bleibt). Ist er im Worktree eines Agenten geöffnet, ohne ungespeicherte Änderungen, wird der auch entfernt."]),
    ("El commit {hash} no está cargado: prueba «Cargar más» o «Todas las ramas».", ["The commit {hash} isn't loaded: try «Load more» or «All branches».", "O commit {hash} não está carregado: tente «Carregar mais» ou «Todas as branches».", "Le commit {hash} n'est pas chargé : essayez « Charger plus » ou « Toutes les branches ».", "Der Commit {hash} ist nicht geladen: Versuche «Mehr laden» oder «Alle Branches»."]),
    ("Solo {branch}", ["Only {branch}", "Só {branch}", "Seulement {branch}", "Nur {branch}"]),
    ("Todas las ramas", ["All branches", "Todas as branches", "Toutes les branches", "Alle Branches"]),
    ("Ramas", ["Branches", "Branches", "Branches", "Branches"]),
    ("Worktrees", ["Worktrees", "Worktrees", "Worktrees", "Worktrees"]),
    ("Stashes", ["Stashes", "Stashes", "Stashes", "Stashes"]),
    ("Borrar fusionadas ({merged})", ["Delete merged ({merged})", "Apagar fundidas ({merged})", "Supprimer les fusionnées ({merged})", "Fusionierte löschen ({merged})"]),
    ("Borrar ramas ya fusionadas…", ["Delete merged branches…", "Apagar branches já fundidas…", "Supprimer les branches fusionnées…", "Bereits fusionierte Branches löschen…"]),
    ("Solo esta rama", ["Only this branch", "Só esta branch", "Seulement cette branche", "Nur dieser Branch"]),
    ("Comparar con la rama actual", ["Compare with the current branch", "Comparar com a branch atual", "Comparer avec la branche actuelle", "Mit dem aktuellen Branch vergleichen"]),
    ("Lo que cambia de {current} a {to}", ["What changes from {current} to {to}", "O que muda de {current} para {to}", "Ce qui change de {current} à {to}", "Was sich von {current} zu {to} ändert"]),
    ("Ver en el orquestador", ["See it in the orchestrator", "Ver no orquestrador", "Voir dans l'orchestrateur", "Im Orchestrator ansehen"]),
    ("Vacío", ["Empty", "Vazio", "Vide", "Leer"]),
    ("
De un plan del orquestador en curso", ["
From an orchestrator plan in progress", "
De um plano do orquestrador em andamento", "
D'un plan de l'orchestrateur en cours", "
Aus einem laufenden Plan des Orchestrators"]),
    ("
Ya fusionada en la rama actual", ["
Already merged into the current branch", "
Já fundida na branch atual", "
Déjà fusionnée dans la branche actuelle", "
Bereits in den aktuellen Branch fusioniert"]),
    ("Padre:", ["Parent:", "Pai:", "Parent :", "Elternteil:"]),
    ("Padres:", ["Parents:", "Pais:", "Parents :", "Eltern:"]),
    ("Comparando", ["Comparing", "Comparando", "Comparaison", "Vergleich"]),
    ("Dejar de comparar", ["Stop comparing", "Parar de comparar", "Arrêter la comparaison", "Vergleich beenden"]),
    ("Desde", ["From", "De", "De", "Von"]),
    ("Hasta", ["To", "Até", "À", "Bis"]),
    ("No pude compararlos: {e}", ["Could not compare them: {e}", "Não consegui compará-los: {e}", "Je n'ai pas pu les comparer : {e}", "Ich konnte sie nicht vergleichen: {e}"]),
    ("Copiar hash
{id}", ["Copy hash
{id}", "Copiar hash
{id}", "Copier le hash
{id}", "Hash kopieren
{id}"]),
    ("No pude leer el detalle: {e}", ["Could not read the details: {e}", "Não consegui ler o detalhe: {e}", "Je n'ai pas pu lire le détail : {e}", "Die Details konnten nicht gelesen werden: {e}"]),
    ("Sin cambios de archivos.", ["No file changes.", "Sem mudanças de arquivos.", "Aucun fichier modifié.", "Keine Dateiänderungen."]),
    ("nuevo", ["new", "novo", "nouveau", "neu"]),
    ("bin", ["bin", "bin", "bin", "bin"]),
    ("{name} · preparado", ["{name} · staged", "{name} · preparado", "{name} · indexé", "{name} · bereitgestellt"]),
    ("{name} · sin preparar", ["{name} · unstaged", "{name} · sem preparar", "{name} · non indexé", "{name} · nicht bereitgestellt"]),
    ("Cerrar diff", ["Close diff", "Fechar diff", "Fermer le diff", "Diff schließen"]),
    ("No pude leer el diff: {e}", ["Could not read the diff: {e}", "Não consegui ler o diff: {e}", "Je n'ai pas pu lire le diff : {e}", "Der Diff konnte nicht gelesen werden: {e}"]),
    ("Sin diff de texto (binario o sin cambios).", ["No text diff (binary or no changes).", "Sem diff de texto (binário ou sem mudanças).", "Pas de diff texte (binaire ou sans modifications).", "Kein Textdiff (binär oder ohne Änderungen)."]),
    ("… diff recortado: es demasiado largo.", ["… diff cut short: it's too long.", "… diff cortado: é longo demais.", "… diff coupé : il est trop long.", "… Diff gekürzt: er ist zu lang."]),
    ("Ocultar aviso", ["Hide notice", "Ocultar aviso", "Masquer l'avis", "Hinweis ausblenden"]),
    ("{n} archivos · {m} vínculos", ["{n} files · {m} links", "{n} arquivos · {m} vínculos", "{n} fichiers · {m} liens", "{n} Dateien · {m} Verknüpfungen"]),
    ("{base} (+{n} omitidos)", ["{base} (+{n} omitted)", "{base} (+{n} omitidos)", "{base} (+{n} omis)", "{base} (+{n} ausgelassen)"]),
    ("Buscar archivo o ruta…", ["Search file or path…", "Buscar arquivo ou caminho…", "Chercher un fichier ou un chemin…", "Datei oder Pfad suchen…"]),
    ("Huérfanos", ["Orphans", "Órfãos", "Orphelins", "Verwaiste"]),
    ("Flechas", ["Arrows", "Setas", "Flèches", "Pfeile"]),
    ("Fuerzas", ["Forces", "Forças", "Forces", "Kräfte"]),
    ("Simulación física", ["Physics simulation", "Simulação física", "Simulation physique", "Physiksimulation"]),
    ("Repulsión", ["Repulsion", "Repulsão", "Répulsion", "Abstoßung"]),
    ("Distancia de enlace", ["Link distance", "Distância do vínculo", "Distance de liaison", "Verbindungslänge"]),
    ("Fuerza de enlace", ["Link strength", "Força do vínculo", "Force de liaison", "Verbindungsstärke"]),
    ("Gravedad central", ["Central gravity", "Gravidade central", "Gravité centrale", "Zentrale Schwerkraft"]),
    ("Reiniciar", ["Reset", "Reiniciar", "Réinitialiser", "Zurücksetzen"]),
    ("Ajustar", ["Fit", "Ajustar", "Ajuster", "Einpassen"]),
    ("Encuadrar todos los archivos visibles", ["Frame all visible files", "Enquadrar todos os arquivos visíveis", "Cadrer tous les fichiers visibles", "Alle sichtbaren Dateien einrahmen"]),
    ("Recargar", ["Reload", "Recarregar", "Recharger", "Neu laden"]),
    ("Se mostraron los primeros {shown} archivos ({omitted} omitidos por el tope).", ["The first {shown} files are shown ({omitted} left out by the limit).", "Foram mostrados os primeiros {shown} arquivos ({omitted} omitidos pelo limite).", "Les {shown} premiers fichiers sont affichés ({omitted} omis à cause de la limite).", "Die ersten {shown} Dateien werden angezeigt ({omitted} wegen der Grenze ausgelassen)."]),
    ("Cerrar panel", ["Close panel", "Fechar painel", "Fermer le panneau", "Panel schließen"]),
    ("Abrir archivo", ["Open file", "Abrir arquivo", "Ouvrir le fichier", "Datei öffnen"]),
    ("Uniones totales", ["Total links", "Vínculos totais", "Liens totaux", "Verknüpfungen gesamt"]),
    ("Lo llaman (entrantes)", ["Called by (incoming)", "Chamado por (entrantes)", "Appelé par (entrants)", "Aufgerufen von (eingehend)"]),
    ("Llama a (salientes)", ["Calls (outgoing)", "Chama (salientes)", "Appelle (sortants)", "Ruft auf (ausgehend)"]),
    ("Lo llaman", ["Called by", "Chamado por", "Appelé par", "Aufgerufen von"]),
    ("Llama a", ["Calls", "Chama", "Appelle", "Ruft auf"]),
    ("{title} ({n})", ["{title} ({n})", "{title} ({n})", "{title} ({n})", "{title} ({n})"]),
    ("No se encontraron archivos para graficar.", ["No files found to graph.", "Não foram encontrados arquivos para graficar.", "Aucun fichier trouvé à représenter.", "Keine Dateien zum Darstellen gefunden."]),
    ("{path} · {incoming} entrantes · {outgoing} salientes", ["{path} · {incoming} incoming · {outgoing} outgoing", "{path} · {incoming} entrantes · {outgoing} salientes", "{path} · {incoming} entrants · {outgoing} sortants", "{path} · {incoming} eingehend · {outgoing} ausgehend"]),
    ("No pude leer el grafo de archivos: {e}", ["Could not read the file graph: {e}", "Não consegui ler o grafo de arquivos: {e}", "Je n'ai pas pu lire le graphe de fichiers : {e}", "Der Dateigraph konnte nicht gelesen werden: {e}"]),
    ("no pude ejecutar {what} ({e})", ["couldn't run {what} ({e})", "não consegui executar {what} ({e})", "je n'ai pas pu lancer {what} ({e})", "{what} konnte nicht gestartet werden ({e})"]),
    ("{what} falló sin dar un mensaje ({status})", ["{what} failed without giving a message ({status})", "{what} falhou sem dar mensagem ({status})", "{what} a échoué sans donner de message ({status})", "{what} ist ohne Meldung fehlgeschlagen ({status})"]),
    ("nombre no válido: «{name}»", ["invalid name: «{name}»", "nome inválido: «{name}»", "nom non valide : «{name}»", "ungültiger Name: «{name}»"]),
    ("no hay rutas", ["there are no paths", "não há caminhos", "il n'y a aucun chemin", "keine Pfade"]),
    ("no pude leer {file}: {e}", ["couldn't read {file}: {e}", "não consegui ler {file}: {e}", "je n'ai pas pu lire {file} : {e}", "{file} konnte nicht gelesen werden: {e}"]),
    ("no pude ejecutar git ({e})", ["couldn't run git ({e})", "não consegui executar o git ({e})", "je n'ai pas pu lancer git ({e})", "git konnte nicht gestartet werden ({e})"]),
    ("la pila de stashes cambió: vuelve a elegir el stash", ["the stash list changed: choose the stash again", "a lista de stashes mudou: escolha o stash de novo", "la liste des stashes a changé : choisissez à nouveau le stash", "die Stash-Liste hat sich geändert: wähle den Stash erneut"]),
    ("no existe la rama «{branch}»", ["there is no branch «{branch}»", "não existe a branch «{branch}»", "la branche «{branch}» n'existe pas", "der Branch «{branch}» existiert nicht"]),
    ("el repo no tiene ningún remoto", ["the repo has no remote", "o repo não tem nenhum remoto", "le dépôt n'a aucun distant", "das Repo hat kein Remote"]),
    ("«{remote_branch}» no es una rama de un remoto", ["«{remote_branch}» is not a branch of a remote", "«{remote_branch}» não é uma branch de um remoto", "«{remote_branch}» n'est pas une branche d'un distant", "«{remote_branch}» ist kein Branch eines Remotes"]),
    ("«{path}» no está en conflicto", ["«{path}» is not in conflict", "«{path}» não está em conflito", "«{path}» n'est pas en conflit", "«{path}» ist nicht im Konflikt"]),
    ("origin no es un repo de GitHub", ["origin is not a GitHub repo", "origin não é um repo do GitHub", "origin n'est pas un dépôt GitHub", "origin ist kein GitHub-Repo"]),
    ("gh no devolvió la URL: {salida}", ["gh didn't return the URL: {salida}", "o gh não devolveu a URL: {salida}", "gh n'a pas renvoyé l'URL : {salida}", "gh hat die URL nicht zurückgegeben: {salida}"]),
    ("▸ {n} commits de {name}", ["▸ {n} commits of {name}", "▸ {n} commits de {name}", "▸ {n} commits de {name}", "▸ {n} Commits von {name}"]),
    ("▸ {n} commits", ["▸ {n} commits", "▸ {n} commits", "▸ {n} commits", "▸ {n} Commits"]),
    ("Algo nuevo", ["Something new", "Algo novo", "Nouveauté", "Etwas Neues"]),
    ("Arregla un error", ["Fixes a bug", "Corrige um erro", "Corrige une erreur", "Behebt einen Fehler"]),
    ("Solo documentación", ["Documentation only", "Só documentação", "Documentation seulement", "Nur Dokumentation"]),
    ("Reordena sin cambiar lo que hace", ["Restructures without changing behavior", "Reorganiza sem mudar o que faz", "Réorganise sans changer le comportement", "Ordnet um, ohne das Verhalten zu ändern"]),
    ("Tests", ["Tests", "Testes", "Tests", "Tests"]),
    ("Más rápido o liviano", ["Faster or lighter", "Mais rápido ou leve", "Plus rapide ou plus léger", "Schneller oder schlanker"]),
    ("Formato, sin cambiar el código", ["Formatting, without changing the code", "Formatação, sem mudar o código", "Mise en forme, sans changer le code", "Formatierung, ohne den Code zu ändern"]),
    ("Mantenimiento: dependencias, CI, scripts", ["Maintenance: dependencies, CI, scripts", "Manutenção: dependências, CI, scripts", "Maintenance : dépendances, CI, scripts", "Wartung: Abhängigkeiten, CI, Skripte"]),
    ("Checkout de {branch}", ["Checkout of {branch}", "Checkout de {branch}", "Checkout de {branch}", "Checkout von {branch}"]),
    ("Ver su tarjeta en el orquestador", ["See its card in the orchestrator", "Ver o cartão dele no orquestrador", "Voir sa carte dans l'orchestrateur", "Seine Karte im Orchestrator anzeigen"]),
    ("{branch} está en otro worktree", ["{branch} is in another worktree", "{branch} está em outro worktree", "{branch} est dans un autre worktree", "{branch} ist in einem anderen Worktree"]),
    ("Git no abre una rama en dos lugares a la vez. Esta ya está abierta en:\n{path}", ["Git doesn't open a branch in two places at once. This one is already open in:\n{path}", "O Git não abre um branch em dois lugares ao mesmo tempo. Este já está aberto em:\n{path}", "Git n'ouvre pas une branche à deux endroits à la fois. Celle-ci est déjà ouverte dans :\n{path}", "Git öffnet einen Branch nicht an zwei Orten zugleich. Dieser ist bereits geöffnet in:\n{path}"]),
    ("Abrir una terminal ahí", ["Open a terminal there", "Abrir um terminal ali", "Ouvrir un terminal à cet endroit", "Dort ein Terminal öffnen"]),
    ("Guardar cambios y cambiar a {name}", ["Save changes and switch to {name}", "Guardar alterações e mudar para {name}", "Enregistrer les modifications et passer à {name}", "Änderungen sichern und zu {name} wechseln"]),
    ("Cambiar a {name} pisaría lo que tienes sin commitear en:\n{files}\n\nOrion puede guardar todos tus cambios en un stash y cambiar. Quedan ahí para aplicarlos cuando quieras.", ["Switching to {name} would overwrite your uncommitted work in:\n{files}\n\nOrion can save all your changes in a stash and switch. They stay there for you to apply whenever you want.", "Mudar para {name} sobrescreveria o que você não commitou em:\n{files}\n\nO Orion pode guardar todas as suas alterações em um stash e mudar. Elas ficam lá para aplicar quando quiser.", "Passer à {name} écraserait votre travail non commité dans :\n{files}\n\nOrion peut enregistrer toutes vos modifications dans un stash et changer. Elles y restent pour les appliquer quand vous voulez.", "Der Wechsel zu {name} würde deine nicht committete Arbeit überschreiben in:\n{files}\n\nOrion kann alle deine Änderungen in einem Stash sichern und wechseln. Dort bleiben sie, bis du sie anwendest."]),
    ("Guardar en un stash y cambiar", ["Stash and switch", "Guardar em um stash e mudar", "Mettre en stash et changer", "In Stash sichern und wechseln"]),
    ("¿A qué rama te cambias?", ["Which branch do you want to switch to?", "Para qual branch você quer mudar?", "Vers quelle branche passer ?", "Zu welchem Branch wechseln?"]),
    ("Antes de cambiar a {name}", ["Before switching to {name}", "Antes de mudar para {name}", "Avant de passer à {name}", "Vor dem Wechsel zu {name}"]),
];
