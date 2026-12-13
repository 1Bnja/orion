//! Lo que la GPU guarda de un panel (un split): las instancias de cada fila en un buffer
//! persistente, y qué subir en cada frame.
//!
//! Cada fila se arma una vez y queda en el buffer mientras siga a la vista, como `painted_rows`
//! en el camino de egui. Se la reconoce por su `RowView::key` (que no depende de su altura) y la
//! parte fraccionaria de su esquina en píxeles (el redondeo de epaint sí depende de eso). Así:
//!
//! - **Pantalla quieta**: todas las filas se reusan; no se sube nada.
//! - **Salida continua**: la pantalla sube, pero cada fila ya está en el buffer con su contenido:
//!   solo cambia su esquina, que vive aparte, en una tabla de orígenes (16 bytes por fila). Se
//!   arman y suben solo las filas nuevas de abajo.
//! - **Todo cambia** (una TUI): se arma y sube cada fila; nunca más que eso.
//!
//! Si cambia `style_key` (fuente, tamaño, escala, tema) o se vació el atlas, nada de lo guardado
//! sirve y se arma todo de nuevo.
//!
//! El buffer se reparte con una lista de huecos libres (el primero que alcance). Si ninguno
//! alcanza, se compacta: un buffer nuevo, más grande si hace falta, con las filas vivas una tras
//! otra en el orden de la pantalla (las copias en la CPU de cada fila sirven para eso). Al dibujar,
//! las filas que quedaron seguidas en el buffer van en una sola llamada.

use super::super::grid_frame::GridFrame;
use super::FastMap;
use super::glyphs::{AtlasFull, Glyphs};
use super::pipeline::MAX_SLOTS;
use super::row::{self, Instance, SLOT_SHIFT};
use eframe::egui_wgpu::wgpu;
use std::ops::Range;

const INSTANCE: u64 = std::mem::size_of::<Instance>() as u64;

/// Por qué no se pudo preparar un panel.
#[derive(Debug)]
pub(super) enum PaneError {
    /// El atlas se llenó: se vacía y se vuelve a intentar.
    AtlasFull,
    /// Más filas con algo que dibujar que lugares en la tabla de orígenes.
    TooManyRows,
}

impl From<AtlasFull> for PaneError {
    fn from(_: AtlasFull) -> Self {
        PaneError::AtlasFull
    }
}

/// Una fila en la GPU.
struct Slot {
    /// Su lugar en la tabla de orígenes (sin sentido si no tiene instancias).
    id: u32,
    /// Dónde están sus instancias en el buffer (vacío: todavía no se subieron).
    range: Range<u32>,
    /// Su copia en la CPU, para compactar sin volver a armarla.
    instances: Vec<Instance>,
}

pub(super) struct Pane {
    style_key: u64,
    generation: u64,
    /// Las filas del último frame, por clave (puede haber filas repetidas: líneas en blanco,
    /// bordes de una TUI). En el orden en que se vieron.
    slots: FastMap<u64, Vec<Slot>>,
    buffer: Option<wgpu::Buffer>,
    /// Capacidad del buffer, en instancias.
    capacity: u32,
    /// Huecos libres del buffer, ordenados.
    free: Vec<Range<u32>>,
    free_ids: Vec<u32>,
    next_id: u32,
    /// La tabla de orígenes, en la CPU (para subir solo lo que cambia) y en la GPU.
    origins: Vec<[f32; 4]>,
    origins_buffer: wgpu::Buffer,
    pub(super) bind_group: wgpu::BindGroup,
    /// Las filas nuevas que van seguidas en el buffer, antes de subirlas juntas (se guarda para
    /// no pedir memoria en cada frame).
    pending: Vec<Instance>,
    /// Tramos del buffer a dibujar, en el orden de la pantalla.
    pub(super) draws: Vec<Range<u32>>,
    /// El último pase de egui en que se dibujó: los paneles que dejan de verse se liberan.
    pub(super) last_pass: u64,
    /// El último frame preparado: si después se vacía el atlas en ese mismo frame, se vuelve a
    /// preparar con esto.
    pub(super) last_frame: Option<GridFrame>,
}

impl Pane {
    pub(super) fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        let origins_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("orion_grilla_origenes"),
            size: MAX_SLOTS as u64 * 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("orion_grilla_panel"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: origins_buffer.as_entire_binding(),
            }],
        });
        Self {
            style_key: 0,
            generation: u64::MAX,
            slots: FastMap::default(),
            buffer: None,
            capacity: 0,
            free: Vec::new(),
            free_ids: Vec::new(),
            next_id: 0,
            // NaN: la primera escritura de cada lugar siempre se sube.
            origins: vec![[f32::NAN; 4]; MAX_SLOTS as usize],
            origins_buffer,
            bind_group,
            pending: Vec::new(),
            draws: Vec::new(),
            last_pass: 0,
            last_frame: None,
        }
    }

    pub(super) fn buffer(&self) -> Option<&wgpu::Buffer> {
        self.buffer.as_ref()
    }

    pub(super) fn generation(&self) -> u64 {
        self.generation
    }

    /// Olvida todas las filas (el buffer queda, vacío).
    fn reset(&mut self) {
        self.slots.clear();
        self.free = if self.capacity > 0 {
            std::iter::once(0..self.capacity).collect()
        } else {
            Vec::new()
        };
        self.free_ids.clear();
        self.next_id = 0;
        self.draws.clear();
    }

    /// Pone al día el buffer con las filas de `frame`. Devuelve los bytes subidos.
    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        glyphs: &mut Glyphs,
        frame: &GridFrame,
    ) -> Result<usize, PaneError> {
        if self.style_key != frame.style_key || self.generation != glyphs.generation {
            self.reset();
            self.style_key = frame.style_key;
            self.generation = glyphs.generation;
        }
        let result = self.update(device, queue, glyphs, frame);
        if result.is_err() {
            // A medio armar no sirve: la próxima vez, de cero.
            self.reset();
            self.generation = u64::MAX;
        }
        result
    }

    fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        glyphs: &mut Glyphs,
        frame: &GridFrame,
    ) -> Result<usize, PaneError> {
        let mut uploaded = 0;
        let mut old = std::mem::take(&mut self.slots);
        // Las filas de este frame, en orden, con su clave.
        let mut live: Vec<(u64, Slot)> = Vec::with_capacity(frame.rows.len());
        // Filas armadas en este frame, por clave: una repetida se copia en vez de armarse.
        let mut built: FastMap<u64, usize> = FastMap::default();
        let mut origins_dirty: Option<(u32, u32)> = None;
        for row in &frame.rows {
            let (origin, frac) = row::origin(frame, row);
            let key = row.key
                ^ (frac[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (frac[1] as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
            let slot = match old.get_mut(&key).and_then(Vec::pop) {
                Some(slot) => slot,
                None => {
                    // El lugar en la tabla se toma antes de armar, para escribirlo en cada
                    // instancia de una vez; si la fila sale vacía, se devuelve.
                    let mut id = self.take_id().ok_or(PaneError::TooManyRows)?;
                    let tag = id << SLOT_SHIFT;
                    let instances = match built.get(&key) {
                        Some(&i) => {
                            let mut copy = live[i].1.instances.clone();
                            for i in &mut copy {
                                i.kind = (i.kind & ((1 << SLOT_SHIFT) - 1)) | tag;
                            }
                            copy
                        }
                        None => {
                            let mut instances = Vec::new();
                            row::build(glyphs, frame, row, origin, id, &mut instances)?;
                            built.insert(key, live.len());
                            instances
                        }
                    };
                    if instances.is_empty() {
                        self.free_ids.push(id);
                        id = u32::MAX;
                    }
                    Slot {
                        id,
                        range: 0..0,
                        instances,
                    }
                }
            };
            if !slot.instances.is_empty() {
                let entry = [origin[0], origin[1], 0.0, 0.0];
                let at = slot.id as usize;
                if self.origins[at] != entry {
                    self.origins[at] = entry;
                    let (from, to) = origins_dirty.unwrap_or((slot.id, slot.id + 1));
                    origins_dirty = Some((from.min(slot.id), to.max(slot.id + 1)));
                }
            }
            live.push((key, slot));
        }
        // Lo que no se volvió a ver se libera.
        for slot in old.into_values().flatten() {
            self.release(slot);
        }

        // Las filas nuevas, a un hueco del buffer; si alguna no entra, se compacta todo.
        // Cada `write_buffer` le cuesta a wgpu su propio búfer intermedio: las filas que quedan
        // seguidas en el buffer (lo normal cuando cambia todo) se juntan en una sola escritura.
        let mut compact = self.buffer.is_none();
        let mut pending = std::mem::take(&mut self.pending);
        let mut pending_at = 0;
        pending.clear();
        for (_, slot) in &mut live {
            if compact {
                break;
            }
            if slot.instances.is_empty() || !slot.range.is_empty() {
                continue;
            }
            let Some(range) = allocate(&mut self.free, slot.instances.len() as u32) else {
                compact = true;
                break;
            };
            if pending_at + pending.len() as u32 != range.start {
                uploaded += self.write(queue, pending_at, &pending);
                pending.clear();
                pending_at = range.start;
            }
            pending.extend_from_slice(&slot.instances);
            slot.range = range;
        }
        if compact {
            uploaded += self.compact(device, queue, &mut live);
        } else {
            uploaded += self.write(queue, pending_at, &pending);
        }
        self.pending = pending;

        if let Some((from, to)) = origins_dirty {
            let bytes = bytemuck::cast_slice(&self.origins[from as usize..to as usize]);
            queue.write_buffer(&self.origins_buffer, from as u64 * 16, bytes);
            uploaded += bytes.len();
        }

        // Las filas seguidas en el buffer van en una sola llamada.
        self.draws.clear();
        for (_, slot) in &live {
            if slot.instances.is_empty() {
                continue;
            }
            match self.draws.last_mut() {
                Some(last) if last.end == slot.range.start => last.end = slot.range.end,
                _ => self.draws.push(slot.range.clone()),
            }
        }
        for (key, slot) in live {
            self.slots.entry(key).or_default().push(slot);
        }
        // `Vec::pop` toma las repetidas desde el final: se dan vuelta para reusarlas en orden.
        for slots in self.slots.values_mut() {
            slots.reverse();
        }
        Ok(uploaded)
    }

    fn write(&self, queue: &wgpu::Queue, at: u32, instances: &[Instance]) -> usize {
        let Some(buffer) = &self.buffer else {
            return 0;
        };
        if instances.is_empty() {
            return 0;
        }
        let bytes = bytemuck::cast_slice(instances);
        queue.write_buffer(buffer, at as u64 * INSTANCE, bytes);
        bytes.len()
    }

    fn take_id(&mut self) -> Option<u32> {
        if let Some(id) = self.free_ids.pop() {
            return Some(id);
        }
        (self.next_id < MAX_SLOTS).then(|| {
            self.next_id += 1;
            self.next_id - 1
        })
    }

    fn release(&mut self, slot: Slot) {
        if slot.instances.is_empty() {
            return;
        }
        self.free_ids.push(slot.id);
        if !slot.range.is_empty() {
            free(&mut self.free, slot.range);
        }
    }

    /// Un buffer nuevo con todas las filas vivas, seguidas y en orden. Crece al doble de lo
    /// necesario, para que la próxima compactación tarde. Devuelve los bytes subidos.
    fn compact(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        live: &mut [(u64, Slot)],
    ) -> usize {
        let total: u32 = live.iter().map(|(_, s)| s.instances.len() as u32).sum();
        let wanted = (total * 2).max(4096);
        if self.buffer.is_none() || wanted > self.capacity {
            self.capacity = wanted.next_power_of_two();
            self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("orion_grilla_instancias"),
                size: self.capacity as u64 * INSTANCE,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let mut all = Vec::with_capacity(total as usize);
        for (_, slot) in live.iter_mut() {
            let start = all.len() as u32;
            all.extend_from_slice(&slot.instances);
            slot.range = start..all.len() as u32;
        }
        self.free = std::iter::once(total..self.capacity).collect();
        let Some(buffer) = &self.buffer else {
            return 0;
        };
        if all.is_empty() {
            return 0;
        }
        let bytes = bytemuck::cast_slice(&all);
        queue.write_buffer(buffer, 0, bytes);
        bytes.len()
    }
}

/// El primer hueco libre donde entren `n` instancias.
fn allocate(free: &mut Vec<Range<u32>>, n: u32) -> Option<Range<u32>> {
    let i = free.iter().position(|r| r.end - r.start >= n)?;
    let start = free[i].start;
    free[i].start += n;
    if free[i].is_empty() {
        free.remove(i);
    }
    Some(start..start + n)
}

/// Devuelve un tramo a la lista de huecos, juntándolo con sus vecinos.
fn free(free: &mut Vec<Range<u32>>, range: Range<u32>) {
    let i = free.partition_point(|r| r.start < range.start);
    free.insert(i, range);
    if i + 1 < free.len() && free[i].end == free[i + 1].start {
        free[i].end = free[i + 1].end;
        free.remove(i + 1);
    }
    if i > 0 && free[i - 1].end == free[i].start {
        free[i - 1].end = free[i].end;
        free.remove(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_space_is_reused_and_merged() {
        let mut list: Vec<Range<u32>> = std::iter::once(0..100).collect();
        assert_eq!(allocate(&mut list, 30), Some(0..30));
        assert_eq!(allocate(&mut list, 30), Some(30..60));
        assert_eq!(allocate(&mut list, 50), None); // quedan 40
        free(&mut list, 0..30);
        assert_eq!(list, vec![0..30, 60..100]);
        free(&mut list, 30..60);
        assert_eq!(list, vec![0..100]); // los tres se juntan
        assert_eq!(allocate(&mut list, 100), Some(0..100));
        assert!(list.is_empty());
    }
}
