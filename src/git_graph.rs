//! Datos para la pestaña "Grafo" (`app::graph`): las ramas y commits del repo, en filas
//! con su carril y las líneas que bajan a la fila siguiente (estilo GitKraken, solo lectura).
//! Una rama lateral ya fusionada se puede plegar en una sola fila: se cambia la lista de commits
//! y los carriles se calculan igual que siempre.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::i18n::tf;

/// Un commit tal como lo cuenta `git log`.
#[derive(Clone, Debug)]
pub(crate) struct Commit {
    pub(crate) id: String,
    pub(crate) parents: Vec<String>,
    pub(crate) refs: Vec<String>,
    pub(crate) author: String,
    pub(crate) time: i64,
    pub(crate) subject: String,
}

/// Una fila del grafo: dónde va el commit y qué líneas la cruzan.
///
/// Cada línea corre por un carril y solo cambia de carril en la fila de un commit, con un codo
/// (estilo GitKraken): sale del nodo en horizontal y dobla hacia abajo, o baja y dobla hacia el
/// nodo. Así no hay diagonales a media fila que crucen otras líneas, y un nodo nunca queda
/// atravesado por una línea que no es suya.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Row {
    /// Carril del commit.
    pub(crate) lane: usize,
    /// Llega una línea desde arriba por el carril del commit (un hijo en la misma rama).
    pub(crate) up: bool,
    /// Sale una línea hacia abajo por el carril del commit (hacia el primer padre).
    pub(crate) down: bool,
    /// Carriles que cruzan la fila entera sin tocar el commit.
    pub(crate) through: Vec<usize>,
    /// Carriles que bajan desde arriba y doblan hacia el commit: hijos en otras ramas, o sea,
    /// el punto donde esas ramas se separaron.
    pub(crate) bends_in: Vec<usize>,
    /// Carriles hacia los que sale el commit y dobla hacia abajo: los otros padres de un merge.
    pub(crate) bends_out: Vec<usize>,
}

/// Los commits y sus filas, en el mismo orden (`rows[i]` corresponde a `commits[i]`).
#[derive(Clone, Debug, Default)]
pub(crate) struct Graph {
    pub(crate) commits: Vec<Commit>,
    pub(crate) rows: Vec<Row>,
    /// Cuántos carriles usa el grafo (el ancho que necesita).
    pub(crate) lanes: usize,
    /// Fila del commit de HEAD, si está entre los leídos. Va siempre en el carril 0 y nada
    /// ocupa ese carril más arriba: ahí se dibuja la línea hacia el WIP.
    pub(crate) head: Option<usize>,
}

/// Una rama lateral ya fusionada, que se puede plegar en una sola fila.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Branch {
    /// De su ref o, si ya se borró, del asunto del merge.
    pub(crate) name: Option<String>,
    /// Índices de sus commits, de la punta hacia la base (al menos dos).
    pub(crate) commits: Vec<usize>,
}

/// Una referencia del repo (rama, tag, stash o worktree) y el commit al que apunta.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RefItem {
    pub(crate) name: String,
    /// Hash del commit.
    pub(crate) target: String,
    pub(crate) current: bool,
}

/// Todas las referencias del repo, agrupadas por tipo.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Refs {
    pub(crate) local: Vec<RefItem>,
    pub(crate) remote: Vec<RefItem>,
    pub(crate) tags: Vec<RefItem>,
    pub(crate) stashes: Vec<RefItem>,
    pub(crate) worktrees: Vec<RefItem>,
}

/// Un archivo cambiado y sus líneas; `None` en binarios y en archivos no rastreados.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct FileChange {
    pub(crate) path: String,
    pub(crate) added: Option<u32>,
    pub(crate) removed: Option<u32>,
}

/// El detalle de un commit.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Details {
    /// Mensaje completo.
    pub(crate) message: String,
    pub(crate) files: Vec<FileChange>,
}

/// Lee hasta `limit` commits y arma el grafo: de todas las ramas, o con `rev` solo los
/// alcanzables desde ahí.
pub(crate) fn load_rev(repo: &Path, rev: Option<&str>, limit: usize) -> Result<Graph, String> {
    let n = limit.to_string();
    // Un solo comando: cada commit en una línea, con campos separados por 0x1f.
    let mut args = vec![
        "log",
        "--topo-order",
        "-n",
        &n,
        "--format=%H\x1f%P\x1f%D\x1f%an\x1f%at\x1f%s",
    ];
    match rev {
        // `--end-of-options` evita que un rev que empiece con `-` se lea como opción.
        Some(rev) => args.extend(["--end-of-options", rev]),
        None => args.push("--all"),
    }
    args.push("--");
    let text = crate::agents::git(repo, &args)?;
    Ok(build(parse(&text)))
}

/// Arma el grafo de commits ya leídos (en orden topológico, los hijos antes que los padres).
pub(crate) fn build(commits: Vec<Commit>) -> Graph {
    let head = commits.iter().position(is_head);
    let tip = head.or((!commits.is_empty()).then_some(0));
    let trunk = trunk(&commits, &index(&commits), tip);
    let rows = layout(&commits, &trunk, tip.map(|i| commits[i].id.as_str()));
    let lanes = rows
        .iter()
        .flat_map(|row| {
            let lines = row
                .through
                .iter()
                .chain(&row.bends_in)
                .chain(&row.bends_out);
            std::iter::once(&row.lane).chain(lines)
        })
        .max()
        .map_or(0, |&lane| lane + 1);
    Graph {
        commits,
        rows,
        lanes,
        head,
    }
}

fn is_head(commit: &Commit) -> bool {
    (commit.refs.iter()).any(|r| r == "HEAD" || r.starts_with("HEAD -> "))
}

/// Dónde está cada commit, por su hash.
fn index(commits: &[Commit]) -> HashMap<&str, usize> {
    (commits.iter().enumerate())
        .map(|(i, c)| (c.id.as_str(), i))
        .collect()
}

/// El tronco: la cadena de primeros padres desde `tip`, que es HEAD (o el primer commit, si
/// HEAD no está entre los leídos, como al filtrar por una rama). Va recto por el carril 0.
fn trunk<'a>(
    commits: &'a [Commit],
    index: &HashMap<&str, usize>,
    tip: Option<usize>,
) -> HashSet<&'a str> {
    let mut trunk = HashSet::new();
    let mut next = tip;
    while let Some(i) = next.filter(|&i| trunk.insert(commits[i].id.as_str())) {
        next = commits[i]
            .parents
            .first()
            .and_then(|p| index.get(p.as_str()).copied());
    }
    trunk
}

/// Las ramas laterales fusionadas: desde cada padre extra de un merge, los commits en línea
/// recta (fuera del tronco, con un solo padre y un solo hijo) hasta donde la rama se separó.
/// ponytail: un merge dentro de la rama (traer main a mitad de camino) la corta ahí; para
/// plegarla entera, la fila plegada tendría que heredar los padres de esos merges.
pub(crate) fn merged_branches(commits: &[Commit]) -> Vec<Branch> {
    let index = index(commits);
    let head = commits.iter().position(is_head);
    let trunk = trunk(commits, &index, head.or((!commits.is_empty()).then_some(0)));
    let mut children = vec![0u32; commits.len()];
    for parent in commits.iter().flat_map(|c| &c.parents) {
        if let Some(&i) = index.get(parent.as_str()) {
            children[i] += 1;
        }
    }
    let mut branches = Vec::new();
    for merge in commits {
        for parent in merge.parents.iter().skip(1) {
            let mut chain = Vec::new();
            let mut next = index.get(parent.as_str()).copied();
            while let Some(i) = next.filter(|&i| {
                let c = &commits[i];
                children[i] == 1 && c.parents.len() <= 1 && !trunk.contains(c.id.as_str())
            }) {
                chain.push(i);
                next = commits[i]
                    .parents
                    .first()
                    .and_then(|p| index.get(p.as_str()).copied());
            }
            if chain.len() > 1 {
                branches.push(Branch {
                    name: branch_name(&commits[chain[0]].refs, &merge.subject),
                    commits: chain,
                });
            }
        }
    }
    branches
}

/// El nombre de una rama fusionada: el de una ref de su punta (la más corta: la local antes
/// que su remota) o, si ya no tiene, el que dejó GitHub o git en el asunto del merge.
fn branch_name(refs: &[String], merge: &str) -> Option<String> {
    let of_ref = (refs.iter())
        .filter(|r| !r.starts_with("tag: ") && !r.ends_with("HEAD") && *r != "refs/stash")
        .min_by_key(|r| r.len())
        .map(String::as_str);
    let pull_request = || {
        let rest = merge.strip_prefix("Merge pull request ")?;
        Some(rest.split_once(" from ")?.1.split_once('/')?.1)
    };
    let quoted = || merge.split('\'').nth(1);
    of_ref
        .or_else(pull_request)
        .or_else(quoted)
        .map(String::from)
}

/// Los commits con cada rama de `branches` convertida en una sola fila, en el lugar de su punta
/// y con su hash (el merge la sigue encontrando); su padre es el de la base de la rama. Las
/// refs de los commits escondidos pasan a esa fila.
pub(crate) fn fold(commits: &[Commit], branches: &[&Branch]) -> Vec<Commit> {
    let mut rows: Vec<Option<Commit>> = commits.iter().cloned().map(Some).collect();
    for branch in branches {
        let (Some(&tip), Some(&base)) = (branch.commits.first(), branch.commits.last()) else {
            continue;
        };
        let n = branch.commits.len();
        let subject = match &branch.name {
            Some(name) => tf(
                "▸ {n} commits de {name}",
                &[("n", &n.to_string()), ("name", name.as_str())],
            ),
            None => tf("▸ {n} commits", &[("n", &n.to_string())]),
        };
        let row = Commit {
            parents: commits[base].parents.clone(),
            refs: (branch.commits.iter())
                .flat_map(|&i| commits[i].refs.clone())
                .collect(),
            subject,
            ..commits[tip].clone()
        };
        for &i in &branch.commits {
            rows[i] = None;
        }
        rows[tip] = Some(row);
    }
    rows.into_iter().flatten().collect()
}

/// Ramas locales y remotas, tags, stashes y worktrees del repo.
pub(crate) fn refs(repo: &Path) -> Result<Refs, String> {
    let mut refs = Refs::default();
    let git = |args: &'static [&'static str]| move || crate::agents::git(repo, args);
    // Las cuatro consultas a la vez: cada `git` cuesta mucho más en arrancar que en responder.
    let (text, stashes, root, worktrees) = std::thread::scope(|s| {
        let text = s.spawn(git(&[
            "for-each-ref",
            // `*objectname` solo existe en tags anotados: es el commit al que apuntan.
            "--format=%(HEAD)%1f%(objectname)%1f%(*objectname)%1f%(refname)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ]));
        let stashes = s.spawn(git(&["stash", "list", "--format=%H%x1f%gd: %gs"]));
        let root = s.spawn(move || crate::agents::repo_root(repo));
        let worktrees = git(&["worktree", "list", "--porcelain"])();
        (joined(text), joined(stashes), joined(root), worktrees)
    });
    let text = text?;
    for line in text.lines() {
        // El primer campo es `*` o un espacio (que `git` puede haber recortado).
        let mut fields = line.split('\x1f');
        let (Some(head), Some(object), Some(peeled), Some(full)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let (list, name) = if let Some(name) = full.strip_prefix("refs/heads/") {
            (&mut refs.local, name)
        } else if let Some(name) = full.strip_prefix("refs/remotes/") {
            if name.ends_with("/HEAD") {
                continue;
            }
            (&mut refs.remote, name)
        } else if let Some(name) = full.strip_prefix("refs/tags/") {
            (&mut refs.tags, name)
        } else {
            continue;
        };
        list.push(RefItem {
            name: name.to_string(),
            target: if peeled.is_empty() { object } else { peeled }.to_string(),
            current: head == "*",
        });
    }

    refs.stashes = stashes?
        .lines()
        .filter_map(|line| line.split_once('\x1f'))
        .map(|(target, name)| RefItem {
            name: name.to_string(),
            target: target.to_string(),
            current: false,
        })
        .collect();

    // Se comparan rutas canónicas: git y Windows no siempre las escriben igual.
    let here = root.ok().and_then(|root| root.canonicalize().ok());
    let text = worktrees?;
    let mut path = "";
    for line in text.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            path = p;
        } else if let Some(head) = line.strip_prefix("HEAD ") {
            // Un repo bare no trae línea HEAD y queda fuera.
            refs.worktrees.push(RefItem {
                name: path.to_string(),
                target: head.to_string(),
                current: here.is_some() && Path::new(path).canonicalize().ok() == here,
            });
        }
    }

    Ok(refs)
}

/// Mensaje completo y archivos cambiados de un commit. Un merge puede venir sin archivos.
pub(crate) fn details(repo: &Path, id: &str) -> Result<Details, String> {
    // El NUL tras `%B` separa el mensaje del numstat.
    let text = crate::agents::git(
        repo,
        &[
            "show",
            "--numstat",
            "--no-renames",
            "-z",
            "--format=%B%x00",
            "--end-of-options",
            id,
            "--",
        ],
    )?;
    let (message, numstat) = text.split_once('\0').unwrap_or((&text, ""));
    Ok(Details {
        message: message.trim_end().to_string(),
        files: parse_numstat(numstat),
    })
}

/// El diff de un archivo en un commit. `path` es relativo a la raíz del repo.
/// ponytail: `agents::git` recorta la salida, así que se pierden las líneas en blanco finales;
/// si la UI las necesita, habrá que leer la salida cruda.
pub(crate) fn diff(repo: &Path, id: &str, path: &str) -> Result<String, String> {
    let path = format!(":(top,literal){path}");
    crate::agents::git(
        repo,
        &[
            "show",
            "--format=",
            "--no-renames",
            "--no-color",
            "--no-ext-diff",
            "--end-of-options",
            id,
            "--",
            &path,
        ],
    )
}

/// Lo que cambia de `from` a `to` (dos commits, ramas o tags): sus archivos con sus líneas, como
/// el detalle de un commit pero sin mensaje.
pub(crate) fn compare(repo: &Path, from: &str, to: &str) -> Result<Details, String> {
    let numstat = crate::agents::git(
        repo,
        &[
            "diff",
            "--numstat",
            "--no-renames",
            "-z",
            "--end-of-options",
            from,
            to,
            "--",
        ],
    )?;
    Ok(Details {
        message: String::new(),
        files: parse_numstat(&numstat),
    })
}

/// El diff de un archivo de `from` a `to`. `path` es relativo a la raíz del repo.
pub(crate) fn compare_diff(
    repo: &Path,
    from: &str,
    to: &str,
    path: &str,
) -> Result<String, String> {
    let path = format!(":(top,literal){path}");
    crate::agents::git(
        repo,
        &[
            "diff",
            "--no-renames",
            "--no-color",
            "--no-ext-diff",
            "--end-of-options",
            from,
            to,
            "--",
            &path,
        ],
    )
}

/// Un texto que cambia si cambian HEAD, alguna ref o el WIP; sirve para saber cuándo recargar.
/// Se pide cada pocos segundos, así que son solo dos `git`, a la vez. `repo` es la raíz del repo.
pub(crate) fn fingerprint(repo: &Path) -> Result<String, String> {
    let (refs, status) = std::thread::scope(|s| {
        // `%(HEAD)` delata un cambio de rama aunque ambas apunten al mismo commit.
        let refs = s.spawn(|| {
            let format = "--format=%(HEAD)%(objectname)%(refname)";
            crate::agents::git(repo, &["for-each-ref", format])
        });
        // `--branch` trae HEAD (también suelto). Sin locks opcionales, para no chocar con los
        // git de los agentes al consultar seguido.
        let status = crate::agents::git(
            repo,
            &[
                "--no-optional-locks",
                "status",
                "--porcelain=v2",
                "--branch",
                "--no-renames",
                "--untracked-files=all",
                "-z",
            ],
        );
        (joined(refs), status)
    });
    let status = status?;
    let mut print = format!("{}\n{status}", refs?);
    // `status` no cambia al volver a editar un archivo ya modificado: se suman tamaño y fecha.
    for path in status.split('\0').filter_map(status_path) {
        if let Ok(meta) = std::fs::metadata(repo.join(path)) {
            print += &format!("\n{path} {} {:?}", meta.len(), meta.modified().ok());
        }
    }
    Ok(print)
}

/// La ruta de una entrada de `status --porcelain=v2 -z` (cambiada, en conflicto o sin rastrear).
fn status_path(entry: &str) -> Option<&str> {
    match entry.split_once(' ')? {
        ("1", rest) => rest.splitn(8, ' ').nth(7),
        ("u", rest) => rest.splitn(10, ' ').nth(9),
        ("?", path) => Some(path),
        _ => None,
    }
}

/// El resultado de un hilo de `thread::scope`; si el hilo entró en pánico, sigue el pánico.
pub(crate) fn joined<T>(handle: std::thread::ScopedJoinHandle<'_, T>) -> T {
    handle
        .join()
        .unwrap_or_else(|e| std::panic::resume_unwind(e))
}

/// Separa la salida de `--numstat -z --no-renames`: `agregadas\tquitadas\truta` y un NUL.
fn parse_numstat(text: &str) -> Vec<FileChange> {
    text.split('\0')
        .filter_map(|record| {
            let mut fields = record.trim_start_matches('\n').splitn(3, '\t');
            let added = fields.next()?;
            let removed = fields.next()?;
            let path = fields.next()?;
            Some(FileChange {
                path: path.to_string(),
                // En binarios numstat pone `-`, que no parsea: queda `None`.
                added: added.parse().ok(),
                removed: removed.parse().ok(),
            })
        })
        .collect()
}

/// Separa el texto de `git log` en commits. Una línea por commit, seis campos por 0x1f:
/// hash, padres, refs, autor, fecha y asunto.
fn parse(text: &str) -> Vec<Commit> {
    text.lines()
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let mut fields = line.splitn(6, '\x1f');
            let id = fields.next()?;
            let parents = fields.next()?;
            let refs = fields.next()?;
            let author = fields.next()?;
            let time = fields.next()?;
            let subject = fields.next()?;
            Some(Commit {
                id: id.to_string(),
                parents: parents
                    .split(' ')
                    .filter(|p| !p.is_empty())
                    .map(String::from)
                    .collect(),
                refs: refs
                    .split(", ")
                    .map(str::trim)
                    .filter(|r| !r.is_empty())
                    .map(String::from)
                    .collect(),
                author: author.to_string(),
                time: time.parse().unwrap_or(0),
                subject: subject.to_string(),
            })
        })
        .collect()
}

/// Asigna carriles con el algoritmo clásico (cada carril guarda el commit que espera), con dos
/// reglas para que se lea fácil: el tronco va siempre por el carril 0, que queda reservado
/// para él (vacío por encima de su punta), y las ramas siguen por su carril hasta el commit
/// del que salieron, donde doblan hacia él.
fn layout<'a>(commits: &'a [Commit], trunk: &HashSet<&str>, tip: Option<&str>) -> Vec<Row> {
    // `lanes[j]` es el id del commit que el carril j está esperando (None si está libre).
    let mut lanes: Vec<Option<&'a str>> = Vec::new();
    // Commits del tronco que faltan: mientras quede alguno, el carril 0 es solo suyo.
    let mut trunk_left = trunk.len();
    let mut rows = Vec::with_capacity(commits.len());

    for commit in commits {
        let id = commit.id.as_str();
        let on_trunk = trunk.contains(id);
        let reserve = usize::from(trunk_left > 0);
        let expecting: Vec<usize> = (lanes.iter().enumerate())
            .filter(|(_, slot)| **slot == Some(id))
            .map(|(j, _)| j)
            .collect();
        let lane = if on_trunk {
            0
        } else {
            match expecting.first() {
                Some(&j) => j,
                None => free(&mut lanes, reserve, &[]),
            }
        };
        if lanes.len() <= lane {
            lanes.resize(lane + 1, None);
        }

        let mut row = Row {
            lane,
            ..Row::default()
        };
        for (j, slot) in lanes.iter().enumerate() {
            match *slot {
                Some(x) if x == id && j == lane => row.up = true,
                Some(x) if x == id => row.bends_in.push(j),
                Some(_) => row.through.push(j),
                None => {}
            }
        }
        for &j in &expecting {
            lanes[j] = None;
        }
        if on_trunk {
            trunk_left -= 1;
        }
        let reserve = usize::from(trunk_left > 0);

        // El primer padre sigue por el carril del commit, aunque ya lo espere otra rama: las
        // dos líneas van en paralelo hasta él.
        if let Some(first) = commit.parents.first() {
            lanes[lane] = Some(first.as_str());
            row.down = true;
        }
        // Los otros padres (un merge) van por el carril que ya los espera o por uno libre. Los
        // carriles que acaban de llegar al commit no se reusan en la misma fila: la línea
        // entraría y saldría por el mismo lado y parecería pasar de largo.
        for parent in commit.parents.iter().skip(1) {
            let parent = parent.as_str();
            let j = match lanes.iter().position(|slot| *slot == Some(parent)) {
                Some(j) => j,
                // La punta del tronco, si todavía no apareció, se alcanza directo por el carril
                // 0, que está vacío hasta ella.
                None if Some(parent) == tip && lanes[0].is_none() => 0,
                None => free(&mut lanes, reserve, &row.bends_in),
            };
            lanes[j] = Some(parent);
            if !row.bends_out.contains(&j) {
                row.bends_out.push(j);
            }
        }
        // Los carriles libres del final no hace falta recordarlos.
        while lanes.len() > 1 && lanes.last() == Some(&None) {
            lanes.pop();
        }
        rows.push(row);
    }
    rows
}

/// Un carril libre desde `from` (sin usar los de `skip`); si no hay, abre uno a la derecha.
fn free(lanes: &mut Vec<Option<&str>>, from: usize, skip: &[usize]) -> usize {
    let found = (from..lanes.len()).find(|j| lanes[*j].is_none() && !skip.contains(j));
    found.unwrap_or_else(|| {
        let j = lanes.len().max(from);
        lanes.resize(j + 1, None);
        j
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(id: &str, parents: &[&str]) -> Commit {
        Commit {
            id: id.to_string(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            refs: Vec::new(),
            author: "t".to_string(),
            time: 0,
            subject: id.to_string(),
        }
    }

    #[test]
    fn parse_lee_los_campos_separados_por_0x1f() {
        let text = concat!(
            "abc\x1fdef ghi\x1fHEAD -> main, tag: v1\x1fAna\x1f1700000000\x1farregla\n",
            "sin\x1f\x1f\x1fLuis\x1f1700000001\x1fsolo",
        );
        let commits = parse(text);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].id, "abc");
        assert_eq!(commits[0].parents, vec!["def", "ghi"]);
        assert_eq!(commits[0].refs, vec!["HEAD -> main", "tag: v1"]);
        assert_eq!(commits[0].author, "Ana");
        assert_eq!(commits[0].time, 1_700_000_000);
        assert_eq!(commits[0].subject, "arregla");
        assert!(commits[1].parents.is_empty());
        assert!(commits[1].refs.is_empty());
    }

    fn with_refs(mut c: Commit, refs: &[&str]) -> Commit {
        c.refs = refs.iter().map(|r| r.to_string()).collect();
        c
    }

    #[test]
    fn layout_puro_abre_usa_y_libera_carriles() {
        let graph = build(vec![
            with_refs(commit("merge", &["a", "b"]), &["HEAD -> main"]),
            commit("a", &["raiz"]),
            commit("b", &["raiz"]),
            commit("raiz", &[]),
        ]);
        let rows = &graph.rows;
        assert_eq!((graph.lanes, graph.head), (2, Some(0)));

        // El merge va en el tronco (carril 0): baja por su carril y dobla hacia el 1.
        let merge = Row {
            lane: 0,
            down: true,
            bends_out: vec![1],
            ..Row::default()
        };
        assert_eq!(rows[0], merge);
        // `a` sigue el tronco; la rama lateral pasa de largo por el carril 1.
        let a = Row {
            lane: 0,
            up: true,
            down: true,
            through: vec![1],
            ..Row::default()
        };
        assert_eq!(rows[1], a);
        // `b` vive en el carril 1 y sigue por él hasta la raíz, aunque el tronco ya la espere.
        assert_eq!((rows[2].lane, rows[2].up, rows[2].down), (1, true, true));
        assert_eq!(rows[2].through, vec![0]);
        // La raíz recibe al tronco desde arriba y a la rama con un codo; no baja nada.
        let raiz = Row {
            lane: 0,
            up: true,
            bends_in: vec![1],
            ..Row::default()
        };
        assert_eq!(rows[3], raiz);
    }

    #[test]
    fn el_tronco_va_por_el_carril_0_aunque_otra_rama_sea_mas_nueva() {
        // `lado` es lo más nuevo, pero HEAD está en `main`: el tronco no se corre.
        let graph = build(vec![
            commit("lado", &["base"]),
            with_refs(commit("main", &["base"]), &["HEAD -> main"]),
            commit("base", &[]),
        ]);
        let rows = &graph.rows;
        assert_eq!(graph.head, Some(1));
        assert_eq!(rows[0].lane, 1);
        // Por encima de HEAD el carril 0 queda libre (ahí va la línea del WIP).
        assert!(!rows[0].through.contains(&0) && !rows[0].up);
        assert_eq!((rows[1].lane, rows[1].up), (0, false));
        assert_eq!(rows[1].through, vec![1]);
        // La rama dobla hacia el commit del que salió.
        assert_eq!((rows[2].lane, rows[2].bends_in.clone()), (0, vec![1]));
    }

    #[test]
    fn un_merge_hacia_la_punta_del_tronco_baja_por_el_carril_0() {
        // Una rama que trajo los cambios de main: su merge apunta a la punta del tronco, que
        // todavía no apareció; la línea baja directo por el carril 0, que está libre.
        let graph = build(vec![
            commit("trae", &["rama", "main"]),
            commit("rama", &["base"]),
            with_refs(commit("main", &["base"]), &["HEAD -> main"]),
            commit("base", &[]),
        ]);
        let rows = &graph.rows;
        assert_eq!(rows[0].lane, 1);
        assert_eq!(rows[0].bends_out, vec![0]);
        assert_eq!(rows[1].through, vec![0]);
        assert!(rows[2].up && rows[2].lane == 0);
        assert_eq!(graph.lanes, 2);
    }

    #[test]
    fn plegar_una_rama_fusionada_deja_una_fila_en_su_carril() {
        let mut merge = with_refs(commit("merge", &["m1", "f3"]), &["HEAD -> main"]);
        merge.subject = "Merge pull request #7 from ana/feat/x".into();
        let commits = vec![
            merge,
            commit("m1", &["base"]),
            commit("f3", &["f2"]),
            with_refs(commit("f2", &["f1"]), &["tag: v1"]),
            commit("f1", &["base"]),
            commit("base", &[]),
        ];
        let branches = merged_branches(&commits);
        let expected = Branch {
            name: Some("feat/x".into()),
            commits: vec![2, 3, 4],
        };
        assert_eq!(branches, vec![expected]);

        let graph = build(fold(&commits, &[&branches[0]]));
        let ids: Vec<&str> = graph.commits.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["merge", "m1", "f3", "base"]);
        let row = &graph.commits[2];
        assert_eq!(row.subject, "▸ 3 commits de feat/x");
        assert_eq!(row.parents, ["base"]);
        assert_eq!(row.refs, ["tag: v1"]);
        assert_eq!(graph.rows[2].lane, 1);
        assert_eq!(graph.rows[3].bends_in, vec![1]);
    }

    #[test]
    fn no_se_pliega_el_tronco_ni_lo_que_otra_rama_usa() {
        // `trae` mete main en una rama: su segundo padre es el tronco.
        let trunk = [
            commit("trae", &["r", "m2"]),
            commit("r", &["m0"]),
            with_refs(commit("m2", &["m1"]), &["HEAD -> main"]),
            commit("m1", &["m0"]),
            commit("m0", &[]),
        ];
        assert_eq!(merged_branches(&trunk), vec![]);
        // De `f2` salió otra rama: la fusionada llega solo hasta ahí, y con un commit no basta.
        let shared = [
            commit("otra", &["f2"]),
            with_refs(commit("merge", &["m1", "f3"]), &["HEAD -> main"]),
            commit("f3", &["f2"]),
            commit("f2", &["f1"]),
            commit("f1", &["m1"]),
            commit("m1", &[]),
        ];
        assert_eq!(merged_branches(&shared), vec![]);
    }

    #[test]
    fn ninguna_linea_atraviesa_un_nodo() {
        // Varias ramas que se cruzan y se fusionan, con lo más nuevo fuera del tronco.
        let graph = build(vec![
            commit("x2", &["x1"]),
            with_refs(commit("m2", &["m1", "y1"]), &["HEAD -> main"]),
            commit("y1", &["m0"]),
            commit("x1", &["m1"]),
            commit("m1", &["m0", "z1"]),
            commit("z1", &["m0"]),
            commit("m0", &[]),
        ]);
        for (i, row) in graph.rows.iter().enumerate() {
            assert!(!row.through.contains(&row.lane), "fila {i}: {row:?}");
            assert!(!row.bends_out.contains(&row.lane), "fila {i}: {row:?}");
            assert!(!row.bends_in.contains(&row.lane), "fila {i}: {row:?}");
        }
        // Lo que baja de una fila es lo que entra a la siguiente.
        for pair in graph.rows.windows(2) {
            let mut below: Vec<usize> = pair[0].through.clone();
            below.extend(&pair[0].bends_out);
            below.extend(pair[0].down.then_some(pair[0].lane));
            let mut above: Vec<usize> = pair[1].through.clone();
            above.extend(&pair[1].bends_in);
            above.extend(pair[1].up.then_some(pair[1].lane));
            below.sort();
            below.dedup();
            above.sort();
            assert_eq!(below, above, "{pair:?}");
        }
    }

    fn run(repo: &Path, args: &[&str]) {
        crate::agents::git(repo, args).unwrap();
    }

    fn add_commit(repo: &Path, file: &str, text: &str, message: &str) {
        std::fs::write(repo.join(file), text).unwrap();
        run(repo, &["add", "."]);
        run(repo, &["commit", "-q", "-m", message]);
    }

    #[test]
    fn load_arma_filas_y_carriles_de_un_merge() {
        let base = std::env::temp_dir().join(format!("orion-graph-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("repo");
        std::fs::create_dir_all(&repo).unwrap();

        run(&repo, &["init", "-q"]);
        run(&repo, &["config", "user.name", "t"]);
        run(&repo, &["config", "user.email", "t@t"]);
        add_commit(&repo, "raiz.txt", "raiz\n", "raiz");
        run(&repo, &["branch", "-M", "main"]);

        // Un segundo commit en main y, desde ahí, una rama lateral.
        add_commit(&repo, "base.txt", "base\n", "base");
        run(&repo, &["checkout", "-q", "-b", "lateral"]);
        add_commit(&repo, "lateral.txt", "lado\n", "lateral");
        run(&repo, &["checkout", "-q", "main"]);
        run(&repo, &["merge", "--no-ff", "-q", "-m", "merge", "lateral"]);

        let graph = load_rev(&repo, None, 100).unwrap();
        assert_eq!(graph.commits.len(), 4);
        assert_eq!(graph.lanes, 2);

        // El merge es HEAD: va en el carril 0, sigue por él y dobla hacia el carril 1.
        let merge = graph
            .commits
            .iter()
            .position(|c| c.parents.len() == 2)
            .unwrap();
        assert_eq!(graph.head, Some(merge));
        assert_eq!(graph.rows[merge].lane, 0);
        assert!(graph.rows[merge].down);
        assert_eq!(graph.rows[merge].bends_out, vec![1]);

        // La rama lateral ocupa el carril 1 y dobla hacia el commit del que salió.
        let lateral = graph
            .commits
            .iter()
            .position(|c| c.subject == "lateral")
            .unwrap();
        assert_eq!(graph.rows[lateral].lane, 1);
        let fork = graph
            .commits
            .iter()
            .position(|c| c.subject == "base")
            .unwrap();
        assert_eq!(graph.rows[fork].bends_in, vec![1]);

        // La raíz no tiene líneas hacia abajo.
        let root = graph
            .commits
            .iter()
            .position(|c| c.parents.is_empty())
            .unwrap();
        assert_eq!(graph.rows[root].lane, 0);
        assert!(!graph.rows[root].down);
        assert!(graph.rows[root].bends_out.is_empty());

        let _ = std::fs::remove_dir_all(&base);
    }

    /// Crea un repo temporal con un commit en `main`; devuelve la carpeta base y el repo.
    fn temp_repo(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let base = std::env::temp_dir().join(format!("orion-graph-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        run(&repo, &["init", "-q"]);
        run(&repo, &["config", "user.name", "t"]);
        run(&repo, &["config", "user.email", "t@t"]);
        add_commit(&repo, "raiz.txt", "raiz\n", "raiz");
        run(&repo, &["branch", "-M", "main"]);
        (base, repo)
    }

    fn head(repo: &Path) -> String {
        crate::agents::git(repo, &["rev-parse", "HEAD"]).unwrap()
    }

    #[test]
    fn compare_da_los_archivos_y_el_diff_entre_dos_ramas() {
        let (base, repo) = temp_repo("compare");
        run(&repo, &["checkout", "-q", "-b", "agente"]);
        add_commit(&repo, "nuevo.txt", "uno\ndos\n", "agrega");
        add_commit(&repo, "raiz.txt", "raiz cambiada\n", "cambia");

        let details = compare(&repo, "main", "agente").unwrap();
        assert_eq!(details.message, "");
        let files: Vec<(&str, Option<u32>, Option<u32>)> = (details.files.iter())
            .map(|f| (f.path.as_str(), f.added, f.removed))
            .collect();
        assert_eq!(
            files,
            vec![
                ("nuevo.txt", Some(2), Some(0)),
                ("raiz.txt", Some(1), Some(1))
            ]
        );
        let diff = compare_diff(&repo, "main", "agente", "raiz.txt").unwrap();
        assert!(diff.contains("-raiz\n+raiz cambiada"), "{diff}");
        // Al revés, lo agregado se ve quitado.
        let back = compare_diff(&repo, "agente", "main", "nuevo.txt").unwrap();
        assert!(back.contains("-uno"), "{back}");
        assert!(compare(&repo, "main", "no-existe").is_err());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn load_rev_de_una_rama_no_trae_commits_de_la_otra() {
        let (base, repo) = temp_repo("rev");
        run(&repo, &["checkout", "-q", "-b", "lateral"]);
        add_commit(&repo, "lateral.txt", "lado\n", "lateral");
        run(&repo, &["checkout", "-q", "main"]);
        add_commit(&repo, "main.txt", "main\n", "solo-main");

        let subjects = |rev| -> Vec<String> {
            let graph = load_rev(&repo, rev, 100).unwrap();
            graph.commits.into_iter().map(|c| c.subject).collect()
        };
        assert_eq!(subjects(Some("main")), vec!["solo-main", "raiz"]);
        assert_eq!(subjects(Some("lateral")), vec!["lateral", "raiz"]);
        assert_eq!(subjects(None).len(), 3);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn refs_agrupa_ramas_tags_stashes_y_worktrees() {
        let (base, repo) = temp_repo("refs");
        let first = head(&repo);

        let empty = refs(&repo).unwrap();
        assert!(empty.remote.is_empty());
        assert!(empty.tags.is_empty());
        assert!(empty.stashes.is_empty());

        run(&repo, &["tag", "ligero"]);
        run(&repo, &["tag", "-a", "-m", "v1", "anotado"]);
        run(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let origin_head = "refs/remotes/origin/HEAD";
        run(
            &repo,
            &["symbolic-ref", origin_head, "refs/remotes/origin/main"],
        );
        let other = base.join("otro");
        let other_arg = other.to_str().unwrap();
        run(&repo, &["worktree", "add", "-q", "-b", "otra", other_arg]);
        std::fs::write(repo.join("raiz.txt"), "cambio\n").unwrap();
        run(&repo, &["stash", "push", "-q", "-m", "guardado"]);

        let all = refs(&repo).unwrap();
        let item = |name: &str, current| RefItem {
            name: name.to_string(),
            target: first.clone(),
            current,
        };
        assert_eq!(all.local, vec![item("main", true), item("otra", false)]);
        assert_eq!(all.remote, vec![item("origin/main", false)]);
        assert_eq!(
            all.tags,
            vec![item("anotado", false), item("ligero", false)]
        );
        assert_eq!(all.stashes.len(), 1);
        assert!(all.stashes[0].name.starts_with("stash@{0}: "));
        assert!(all.stashes[0].name.ends_with("guardado"));
        assert_eq!(all.worktrees.len(), 2);
        assert!(all.worktrees[0].current);
        assert!(!all.worktrees[1].current);
        assert!(all.worktrees[1].name.ends_with("otro"));
        assert_eq!(all.worktrees[1].target, first);

        // Visto desde el otro worktree, el actual es ese.
        let from_other = refs(&other).unwrap();
        assert!(!from_other.worktrees[0].current);
        assert!(from_other.worktrees[1].current);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn details_trae_mensaje_completo_y_numstat() {
        let (base, repo) = temp_repo("details");
        std::fs::write(repo.join("año.bin"), [0u8, 1, 2]).unwrap();
        add_commit(&repo, "raiz.txt", "uno\ndos\n", "asunto\n\ncuerpo");

        let info = details(&repo, &head(&repo)).unwrap();
        assert_eq!(info.message, "asunto\n\ncuerpo");
        let binary = FileChange {
            path: "año.bin".to_string(),
            added: None,
            removed: None,
        };
        let text = FileChange {
            path: "raiz.txt".to_string(),
            added: Some(2),
            removed: Some(1),
        };
        assert_eq!(info.files, vec![binary, text]);

        // Un merge no falla.
        run(&repo, &["checkout", "-q", "-b", "lateral"]);
        add_commit(&repo, "lateral.txt", "lado\n", "lateral");
        run(&repo, &["checkout", "-q", "main"]);
        run(&repo, &["merge", "--no-ff", "-q", "-m", "merge", "lateral"]);
        assert_eq!(details(&repo, &head(&repo)).unwrap().message, "merge");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn diff_funciona_en_el_primer_commit_y_en_los_siguientes() {
        let (base, repo) = temp_repo("diff");
        let first = head(&repo);
        add_commit(&repo, "raiz.txt", "nueva\n", "cambio");

        let initial = diff(&repo, &first, "raiz.txt").unwrap();
        assert!(initial.contains("+raiz"));
        let next = diff(&repo, &head(&repo), "raiz.txt").unwrap();
        assert!(next.contains("-raiz"));
        assert!(next.contains("+nueva"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn status_path_lee_la_ruta_de_cada_tipo_de_entrada() {
        let changed = "1 .M N... 100644 100644 100644 abc abc mi archivo.txt";
        assert_eq!(status_path(changed), Some("mi archivo.txt"));
        let unmerged = "u UU N... 100644 100644 100644 100644 a b c con flicto.txt";
        assert_eq!(status_path(unmerged), Some("con flicto.txt"));
        assert_eq!(status_path("? nuevo uno.txt"), Some("nuevo uno.txt"));
        assert_eq!(status_path("# branch.head main"), None);
        assert_eq!(status_path(""), None);
    }

    #[test]
    fn fingerprint_cambia_con_commits_ramas_y_ediciones() {
        let (base, repo) = temp_repo("fingerprint");
        let mut seen = vec![fingerprint(&repo).unwrap()];
        assert_eq!(fingerprint(&repo).unwrap(), seen[0]);
        let mut changed = || {
            let now = fingerprint(&repo).unwrap();
            assert!(!seen.contains(&now));
            seen.push(now);
        };

        add_commit(&repo, "otro.txt", "otro\n", "otro");
        changed();
        run(&repo, &["branch", "nueva"]);
        changed();
        run(&repo, &["checkout", "-q", "nueva"]);
        changed();
        std::fs::write(repo.join("raiz.txt"), "editado\n").unwrap();
        changed();
        // Otra edición del mismo archivo, que `status` por sí solo no notaría.
        std::fs::write(repo.join("raiz.txt"), "editado otra vez\n").unwrap();
        changed();
        run(&repo, &["add", "raiz.txt"]);
        changed();
        // Un archivo sin rastrear en una carpeta nueva y con espacios: la ruta se lee entera.
        std::fs::create_dir(repo.join("mi carpeta")).unwrap();
        std::fs::write(repo.join("mi carpeta/a b.txt"), "uno\n").unwrap();
        changed();
        std::fs::write(repo.join("mi carpeta/a b.txt"), "uno y dos\n").unwrap();
        changed();
        // HEAD suelto en el mismo commit.
        run(&repo, &["checkout", "-q", "--detach"]);
        changed();

        let _ = std::fs::remove_dir_all(&base);
    }
}
