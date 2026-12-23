//! La física del mapa de archivos: repulsión (con Barnes-Hut en grafos grandes), resortes y
//! gravedad. No dibuja nada; de egui solo usa los puntos y vectores.

use super::*;

/// Amortiguación de velocidad por paso (0.85 mantiene elasticidad sin oscilar indefinidamente).
pub(super) const DAMPING: f32 = 0.85;
/// Tope de desplazamiento por paso en coordenadas del mundo para evitar inestabilidad numérica.
pub(super) const MAX_SPEED: f32 = 40.0;
/// Distancia mínima al cuadrado en la repulsión para evitar divisiones por cero o fuerzas infinitas.
pub(super) const SOFTENING_SQ: f32 = 64.0;
/// A partir de esta cantidad de nodos visibles se usa Barnes-Hut O(N log N) en lugar de O(N²).
pub(super) const BARNES_HUT_THRESHOLD: usize = 180;
/// Parámetro de apertura de Barnes-Hut (`ancho / distancia < theta`).
pub(super) const BARNES_HUT_THETA: f32 = 0.75;
/// Profundidad máxima del quadtree para evitar recursión infinita con nodos coincidentes.
pub(super) const MAX_QUAD_DEPTH: usize = 24;
/// Energía cinética total por debajo de la cual la simulación entra en reposo (0 % CPU).
pub(super) const REST_ENERGY: f32 = 0.05;
/// Enfriamiento gradual de fuerzas por paso (estilo D3-force/Obsidian): amortigua el ruido
/// residual de la aproximación Barnes-Hut para converger siempre a reposo.
pub(super) const ALPHA_DECAY: f32 = 0.992;

/// Parámetros físicos ajustables desde el menú «Fuerzas».
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Forces {
    /// Atracción suave hacia `(0, 0)` para contener componentes aislados y huérfanos.
    pub(super) center_force: f32,
    /// Intensidad de la repulsión inversa al cuadrado entre pares de nodos.
    pub(super) repel_force: f32,
    /// Separación base deseada entre bordes de dos nodos enlazados.
    pub(super) link_distance: f32,
    /// Rigidez del resorte de Hooke en cada arista.
    pub(super) link_force: f32,
}

impl Default for Forces {
    fn default() -> Self {
        Self {
            center_force: 0.012,
            repel_force: 6000.0,
            link_distance: 55.0,
            link_force: 0.08,
        }
    }
}

/// Vector unitario determinista de desempate cuando dos nodos caen en el mismo punto exacto.
pub(super) fn tie_breaker_dir(i: usize, j: usize) -> Vec2 {
    let seed = (i.wrapping_mul(73_856_093) ^ j.wrapping_mul(19_349_663)) as u32;
    let angle = (seed % 360) as f32 * std::f32::consts::TAU / 360.0;
    vec2(angle.cos(), angle.sin())
}

// ---------------------------------------------------------------------------
// Quadtree Barnes-Hut en Rust puro (arena plana)
// ---------------------------------------------------------------------------

pub(super) enum QuadKind {
    Empty,
    Leaf(usize),
    /// Solo se crea si varios nodos coinciden hasta `MAX_QUAD_DEPTH`.
    Coincident(Vec<usize>),
    Internal([usize; 4]),
}

pub(super) struct QuadNode {
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) half: f32,
    pub(super) com_x: f32,
    pub(super) com_y: f32,
    pub(super) mass: f32,
    pub(super) kind: QuadKind,
}

impl QuadNode {
    pub(super) fn empty(cx: f32, cy: f32, half: f32) -> Self {
        Self {
            cx,
            cy,
            half,
            com_x: 0.0,
            com_y: 0.0,
            mass: 0.0,
            kind: QuadKind::Empty,
        }
    }

    pub(super) fn quadrant(&self, p: Pos2) -> usize {
        let east = usize::from(p.x >= self.cx);
        let south = usize::from(p.y >= self.cy);
        (south << 1) | east
    }
}

pub(super) struct QuadTree {
    pub(super) nodes: Vec<QuadNode>,
}

impl QuadTree {
    /// Construye el quadtree sobre los índices `visible` y calcula centros de masa bottom-up.
    pub(super) fn build(positions: &[Pos2], visible: &[usize]) -> Self {
        let mut max_abs = 0.0_f32;
        for &idx in visible {
            let p = positions[idx];
            if p.x.is_finite() && p.y.is_finite() {
                max_abs = max_abs.max(p.x.abs()).max(p.y.abs());
            }
        }

        // Raíz centrada en `(0, 0)` con semiancho en potencia de dos: evita que los planos de
        // subdivisión tiemblen en cada paso al moverse un nodo del borde.
        let half = if max_abs > 0.0 {
            let exp = (max_abs * 1.1).max(1.0).log2().ceil() as i32;
            2.0_f32.powi(exp.clamp(0, 24))
        } else {
            1.0
        };

        let mut tree = Self {
            nodes: Vec::with_capacity(visible.len() * 2 + 1),
        };
        tree.nodes.push(QuadNode::empty(0.0, 0.0, half));

        for &idx in visible {
            let p = positions[idx];
            if p.x.is_finite() && p.y.is_finite() {
                tree.insert(0, idx, positions, 0);
            }
        }

        // En una arena donde los hijos se empujan después del padre, recorrer al revés garantiza
        // que todos los hijos ya tienen su centro de masa calculado.
        for q in (0..tree.nodes.len()).rev() {
            match &tree.nodes[q].kind {
                QuadKind::Empty => {}
                QuadKind::Leaf(idx) => {
                    let p = positions[*idx];
                    tree.nodes[q].com_x = p.x;
                    tree.nodes[q].com_y = p.y;
                    tree.nodes[q].mass = 1.0;
                }
                QuadKind::Coincident(indices) => {
                    let mut sx = 0.0_f32;
                    let mut sy = 0.0_f32;
                    for &idx in indices {
                        sx += positions[idx].x;
                        sy += positions[idx].y;
                    }
                    let mass = indices.len() as f32;
                    tree.nodes[q].com_x = sx / mass;
                    tree.nodes[q].com_y = sy / mass;
                    tree.nodes[q].mass = mass;
                }
                QuadKind::Internal(children) => {
                    let ch = *children;
                    let mut mass = 0.0_f32;
                    let mut sx = 0.0_f32;
                    let mut sy = 0.0_f32;
                    for c in ch {
                        let m = tree.nodes[c].mass;
                        if m > 0.0 {
                            mass += m;
                            sx += tree.nodes[c].com_x * m;
                            sy += tree.nodes[c].com_y * m;
                        }
                    }
                    if mass > 0.0 {
                        tree.nodes[q].com_x = sx / mass;
                        tree.nodes[q].com_y = sy / mass;
                        tree.nodes[q].mass = mass;
                    }
                }
            }
        }

        tree
    }

    pub(super) fn insert(&mut self, q: usize, idx: usize, positions: &[Pos2], depth: usize) {
        let p = positions[idx];
        let quad = self.nodes[q].quadrant(p);
        match &mut self.nodes[q].kind {
            QuadKind::Empty => {
                self.nodes[q].kind = QuadKind::Leaf(idx);
            }
            QuadKind::Coincident(list) => {
                list.push(idx);
            }
            QuadKind::Internal(children) => {
                let child = children[quad];
                self.insert(child, idx, positions, depth + 1);
            }
            QuadKind::Leaf(existing) => {
                let prev = *existing;
                let prev_pos = positions[prev];
                // Si alcanzamos la profundidad máxima o ambos ocupan casi el mismo punto exacto,
                // se agrupan en una hoja coincidente sin subdividir más.
                if depth >= MAX_QUAD_DEPTH || (p - prev_pos).length_sq() < 1e-6 {
                    self.nodes[q].kind = QuadKind::Coincident(vec![prev, idx]);
                    return;
                }
                let children = self.subdivide(q);
                let c_prev = children[self.nodes[q].quadrant(prev_pos)];
                let c_new = children[self.nodes[q].quadrant(p)];
                self.insert(c_prev, prev, positions, depth + 1);
                self.insert(c_new, idx, positions, depth + 1);
            }
        }
    }

    pub(super) fn subdivide(&mut self, q: usize) -> [usize; 4] {
        let cx = self.nodes[q].cx;
        let cy = self.nodes[q].cy;
        let qh = self.nodes[q].half * 0.5;
        let base = self.nodes.len();
        self.nodes.push(QuadNode::empty(cx - qh, cy - qh, qh)); // NO
        self.nodes.push(QuadNode::empty(cx + qh, cy - qh, qh)); // NE
        self.nodes.push(QuadNode::empty(cx - qh, cy + qh, qh)); // SO
        self.nodes.push(QuadNode::empty(cx + qh, cy + qh, qh)); // SE
        let children = [base, base + 1, base + 2, base + 3];
        self.nodes[q].kind = QuadKind::Internal(children);
        children
    }

    /// Acumula la fuerza de repulsión aproximada sobre el nodo `idx` usando `theta`.
    pub(super) fn repel(&self, q: usize, idx: usize, positions: &[Pos2], repel_force: f32) -> Vec2 {
        let node = &self.nodes[q];
        if node.mass <= 0.0 {
            return Vec2::ZERO;
        }
        let p = positions[idx];
        match &node.kind {
            QuadKind::Empty => Vec2::ZERO,
            QuadKind::Leaf(other) => {
                if *other == idx {
                    Vec2::ZERO
                } else {
                    pair_repulsion(p, positions[*other], idx, *other, repel_force)
                }
            }
            QuadKind::Coincident(list) => {
                let mut total = Vec2::ZERO;
                for &other in list {
                    if other != idx {
                        total += pair_repulsion(p, positions[other], idx, other, repel_force);
                    }
                }
                total
            }
            QuadKind::Internal(children) => {
                let dx = p.x - node.com_x;
                let dy = p.y - node.com_y;
                let d2 = dx * dx + dy * dy;
                let width = node.half * 2.0;
                if width * width < (BARNES_HUT_THETA * BARNES_HUT_THETA) * d2 {
                    let dist_sq = d2 + SOFTENING_SQ;
                    let dist = dist_sq.sqrt();
                    let scale = (repel_force * node.mass) / (dist_sq * dist);
                    vec2(dx * scale, dy * scale)
                } else {
                    let mut total = Vec2::ZERO;
                    for &c in children {
                        total += self.repel(c, idx, positions, repel_force);
                    }
                    total
                }
            }
        }
    }
}

/// Fuerza de repulsión inversa al cuadrado ejercida sobre `a` por `b`, con amortiguación mínima.
pub(super) fn pair_repulsion(
    a: Pos2,
    b: Pos2,
    idx_a: usize,
    idx_b: usize,
    repel_force: f32,
) -> Vec2 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    let d2 = dx * dx + dy * dy;
    if d2 < 1e-6 {
        let dir = tie_breaker_dir(idx_a, idx_b);
        let mag = repel_force / SOFTENING_SQ;
        return dir * mag;
    }
    let dist_sq = d2 + SOFTENING_SQ;
    let dist = dist_sq.sqrt();
    let scale = repel_force / (dist_sq * dist);
    vec2(dx * scale, dy * scale)
}

// ---------------------------------------------------------------------------
// Simulación física force-directed
// ---------------------------------------------------------------------------

pub(super) struct Simulation {
    pub(super) pos: Vec<Pos2>,
    pub(super) vel: Vec<Vec2>,
    /// Nodos fijados por el usuario (estilo `fx`/`fy` de D3-force): no se mueven con las fuerzas,
    /// pero siguen ejerciendo repulsión y tirando de sus aristas.
    pinned: Vec<bool>,
    /// Búfer reutilizable de fuerzas por paso para evitar asignaciones en cada frame.
    pub(super) acc: Vec<Vec2>,
    /// Temperatura de enfriamiento `(0..=1]` que escala las fuerzas aplicadas en cada paso.
    pub(super) alpha: f32,
    /// Energía cinética total (`Σ |v_i|²`) del último paso ejecutado.
    pub(super) energy: f32,
    /// Cuando es `true`, la simulación está en reposo y no pide repintados.
    pub(super) sleeping: bool,
}

impl Simulation {
    /// Inicializa las posiciones en espiral áurea agrupada por `node.folder`, determinista.
    pub(super) fn new(graph: &FileGraph) -> Self {
        let n = graph.nodes.len();
        let mut pos = vec![Pos2::ZERO; n];

        if n > 0 {
            let golden_angle = std::f32::consts::PI * (3.0 - 5.0_f32.sqrt());
            let mut by_folder: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
            for (i, node) in graph.nodes.iter().enumerate() {
                by_folder.entry(node.folder.as_str()).or_default().push(i);
            }
            for list in by_folder.values_mut() {
                list.sort_by(|&a, &b| graph.nodes[a].path.cmp(&graph.nodes[b].path));
            }

            let folder_count = by_folder.len();
            let local_step = 20.0_f32;
            let avg_size = (n as f32 / folder_count.max(1) as f32).sqrt();
            let folder_step = 55.0 + local_step * avg_size;

            for (fi, indices) in by_folder.values().enumerate() {
                let center = if folder_count == 1 {
                    Pos2::ZERO
                } else {
                    let r = folder_step * (fi as f32 + 0.5).sqrt();
                    let angle = fi as f32 * golden_angle;
                    pos2(r * angle.cos(), r * angle.sin())
                };
                for (k, &idx) in indices.iter().enumerate() {
                    let r = local_step * (k as f32).sqrt();
                    let angle = k as f32 * golden_angle;
                    pos[idx] = center + vec2(r * angle.cos(), r * angle.sin());
                }
            }
        }

        Self {
            pos,
            vel: vec![Vec2::ZERO; n],
            pinned: vec![false; n],
            acc: vec![Vec2::ZERO; n],
            alpha: 1.0,
            energy: f32::INFINITY,
            sleeping: n == 0,
        }
    }

    pub(super) fn wake(&mut self) {
        self.alpha = 1.0;
        self.sleeping = false;
    }

    pub(super) fn wake_drag(&mut self) {
        self.alpha = self.alpha.max(0.45);
        self.sleeping = false;
    }

    /// Fija el nodo `idx` en `pos` (velocidad cero) y despierta la simulación para que sus vecinos
    /// terminen de acomodarse a su alrededor.
    pub(super) fn pin(&mut self, idx: usize, pos: Pos2) {
        if idx < self.pos.len() && pos.x.is_finite() && pos.y.is_finite() {
            self.pos[idx] = pos;
            self.vel[idx] = Vec2::ZERO;
            self.pinned[idx] = true;
            self.wake_drag();
        }
    }

    /// Suelta un nodo fijado y despierta la simulación para que vuelva a responder a las fuerzas.
    pub(super) fn unpin(&mut self, idx: usize) {
        if let Some(slot) = self.pinned.get_mut(idx)
            && *slot
        {
            *slot = false;
            self.wake();
        }
    }

    /// Suelta todos los nodos fijados y despierta la simulación si había alguno.
    pub(super) fn unpin_all(&mut self) {
        if self.has_pinned() {
            self.pinned.fill(false);
            self.wake();
        }
    }

    pub(super) fn is_pinned(&self, idx: usize) -> bool {
        self.pinned.get(idx).copied().unwrap_or(false)
    }

    pub(super) fn has_pinned(&self) -> bool {
        self.pinned.iter().any(|&p| p)
    }

    /// Aplica posiciones fijadas guardadas a los nodos cuya ruta exista en `graph`.
    /// Los nodos ausentes en `saved` conservan su posición inicial determinista.
    pub(super) fn apply_pinned(&mut self, graph: &FileGraph, saved: &PinnedPositions) {
        for (i, node) in graph.nodes.iter().enumerate() {
            if let Some(&[x, y]) = saved.get(&node.path)
                && x.is_finite()
                && y.is_finite()
            {
                self.pos[i] = pos2(x, y);
                self.vel[i] = Vec2::ZERO;
                self.pinned[i] = true;
            }
        }
    }

    /// Devuelve un mapa ordenado `ruta -> [x, y]` con todos los nodos fijados actualmente.
    pub(super) fn pinned_positions(&self, graph: &FileGraph) -> PinnedPositions {
        let mut out = PinnedPositions::new();
        for (i, node) in graph.nodes.iter().enumerate() {
            if self.is_pinned(i) {
                let p = self.pos[i];
                if p.x.is_finite() && p.y.is_finite() {
                    out.insert(node.path.clone(), [p.x, p.y]);
                }
            }
        }
        out
    }

    /// Ejecuta un paso de integración física; duerme automáticamente si la energía cae bajo
    /// `REST_ENERGY` y no hay ningún nodo siendo arrastrado.
    pub(super) fn step(
        &mut self,
        graph: &FileGraph,
        forces: &Forces,
        show_orphans: bool,
        dragged: Option<usize>,
    ) {
        if self.sleeping && dragged.is_none() {
            return;
        }
        let n = graph.nodes.len();
        if n == 0 || self.pos.len() != n || self.pinned.len() != n {
            self.energy = 0.0;
            self.sleeping = true;
            return;
        }

        let mut visible = Vec::with_capacity(n);
        for (i, node) in graph.nodes.iter().enumerate() {
            if node_visible(node, show_orphans) {
                visible.push(i);
            }
        }
        if visible.is_empty() {
            self.energy = 0.0;
            self.sleeping = true;
            return;
        }

        self.acc.fill(Vec2::ZERO);

        // 1. Gravedad central hacia `(0, 0)` para contener componentes aislados y huérfanos.
        for &i in &visible {
            let p = self.pos[i];
            self.acc[i].x -= p.x * forces.center_force;
            self.acc[i].y -= p.y * forces.center_force;
        }

        // 2. Repulsión entre nodos: directa O(N²) para grafos chicos, Barnes-Hut para > 180 nodos.
        if visible.len() > BARNES_HUT_THRESHOLD {
            let tree = QuadTree::build(&self.pos, &visible);
            for &i in &visible {
                self.acc[i] += tree.repel(0, i, &self.pos, forces.repel_force);
            }
        } else {
            for a in 0..visible.len() {
                let i = visible[a];
                let pi = self.pos[i];
                for &j in &visible[a + 1..] {
                    let f = pair_repulsion(pi, self.pos[j], i, j, forces.repel_force);
                    self.acc[i] += f;
                    self.acc[j] -= f;
                }
            }
        }

        // 3. Atracción por aristas (resorte de Hooke) hacia `link_distance + r_from + r_to`.
        // Para nodos hub de grado alto se acota la rigidez por arista para evitar oscilación.
        for edge in &graph.edges {
            if edge.from == edge.to {
                continue;
            }
            let (from_node, to_node) = (&graph.nodes[edge.from], &graph.nodes[edge.to]);
            if !node_visible(from_node, show_orphans) || !node_visible(to_node, show_orphans) {
                continue;
            }
            let r_from = node_radius(from_node.degree());
            let r_to = node_radius(to_node.degree());
            let target = forces.link_distance + r_from + r_to;

            let delta = self.pos[edge.to] - self.pos[edge.from];
            let dist = delta.length();
            if dist > 1e-4 && dist.is_finite() {
                let dir = delta / dist;
                let stretch = dist - target;
                // Constante simétrica para respetar acción y reacción sin empujar clusters.
                let max_deg = from_node.degree().max(to_node.degree()).max(1) as f32;
                let k = forces.link_force.min(0.45 / max_deg);
                let f = dir * (k * stretch);
                self.acc[edge.from] += f;
                self.acc[edge.to] -= f;
            }
        }

        // 4. Enfriamiento, amortiguación, recorte de velocidad máxima y energía cinética total.
        if dragged.is_some() {
            self.alpha = self.alpha.max(0.45);
        }
        let scale = self.alpha;
        let mut energy = 0.0_f32;
        for &i in &visible {
            if Some(i) == dragged || self.is_pinned(i) {
                self.vel[i] = Vec2::ZERO;
                continue;
            }
            let acc = if self.acc[i].x.is_finite() && self.acc[i].y.is_finite() {
                self.acc[i] * scale
            } else {
                Vec2::ZERO
            };
            let mut v = (self.vel[i] + acc) * DAMPING;
            if !v.x.is_finite() || !v.y.is_finite() {
                v = Vec2::ZERO;
            }
            let speed_sq = v.length_sq();
            if speed_sq > MAX_SPEED * MAX_SPEED {
                v *= MAX_SPEED / speed_sq.sqrt();
            }
            self.vel[i] = v;
            let next = self.pos[i] + v;
            if next.x.is_finite() && next.y.is_finite() {
                self.pos[i] = next;
            } else {
                self.pos[i] = Pos2::ZERO;
                self.vel[i] = Vec2::ZERO;
            }
            energy += self.vel[i].length_sq();
        }

        if dragged.is_none() {
            self.alpha *= ALPHA_DECAY;
        }
        self.energy = energy;
        if dragged.is_none() && energy < REST_ENERGY {
            self.sleeping = true;
            for &i in &visible {
                self.vel[i] = Vec2::ZERO;
            }
        }
    }
}
