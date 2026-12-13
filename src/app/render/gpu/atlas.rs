//! Un atlas de glifos: una textura de la GPU con su copia en la CPU, repartida en estantes.
//!
//! Hay dos: uno de cobertura (`R8Unorm`, un byte por píxel) para el texto normal y otro a color
//! (`Rgba8Unorm`, premultiplicado) para los emoji. Separarlos, como hace Ghostty, hace que el
//! texto (casi todo) ocupe un cuarto de la memoria. Ninguno es sRGB, igual que las texturas de
//! `egui_wgpu`: los valores se guardan y se filtran en espacio gamma, como allá, y así el
//! filtrado de un glifo inclinado o achicado da lo mismo en los dos renderers.
//!
//! El reparto es por estantes, como el `TextureAtlas` de epaint: los glifos se ponen en fila y
//! cuando no caben se abre una fila nueva debajo. Entre glifo y glifo queda un píxel vacío para que
//! el filtrado lineal de un glifo inclinado no lea al vecino.
//!
//! Crecer y vaciar es controlado: el ancho es fijo y el alto se duplica cuando se llena, hasta el
//! máximo de la GPU. Si ni así cabe, `allocate` devuelve `None` y quien llama vacía todo (atlas y
//! filas guardadas) y vuelve a armar el frame: los glifos que de verdad se ven vuelven a entrar.
//!
//! La copia en la CPU es lo que se sube: solo la franja de filas que cambió desde la última subida,
//! o la textura entera si creció.

use eframe::egui_wgpu::wgpu;

/// Píxeles vacíos alrededor de cada glifo.
const PADDING: u32 = 1;

pub(super) struct Atlas {
    label: &'static str,
    format: wgpu::TextureFormat,
    /// Bytes por píxel: 1 (cobertura) o 4 (color).
    bpp: u32,
    width: u32,
    height: u32,
    max_side: u32,
    pixels: Vec<u8>,
    /// Dónde va el próximo glifo y el alto de la fila de estantes actual.
    cursor: (u32, u32),
    row_height: u32,
    /// Filas `[desde, hasta)` escritas desde la última subida.
    dirty: Option<(u32, u32)>,
    texture: Option<(wgpu::Texture, wgpu::TextureView)>,
}

impl Atlas {
    pub(super) fn new(
        label: &'static str,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        max_side: u32,
    ) -> Self {
        let bpp = match format {
            wgpu::TextureFormat::R8Unorm => 1,
            _ => 4,
        };
        let width = width.min(max_side);
        let height = height.min(max_side);
        Self {
            label,
            format,
            bpp,
            width,
            height,
            max_side,
            pixels: vec![0; (width * height * bpp) as usize],
            cursor: (0, 0),
            row_height: 0,
            dirty: None,
            texture: None,
        }
    }

    #[cfg(test)]
    pub(super) fn size(&self) -> [u32; 2] {
        [self.width, self.height]
    }

    /// Un lugar de `w × h` píxeles. Crece si hace falta; None si ya no cabe ni creciendo.
    pub(super) fn allocate(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        if w + PADDING > self.width || h + PADDING > self.max_side {
            return None;
        }
        if self.cursor.0 + w + PADDING > self.width {
            // Fila nueva de estantes.
            self.cursor = (0, self.cursor.1 + self.row_height);
            self.row_height = 0;
        }
        while self.cursor.1 + h + PADDING > self.height {
            if self.height >= self.max_side {
                return None;
            }
            self.grow();
        }
        let pos = (self.cursor.0 + PADDING, self.cursor.1 + PADDING);
        self.cursor.0 += w + PADDING;
        self.row_height = self.row_height.max(h + PADDING);
        Some(pos)
    }

    fn grow(&mut self) {
        let height = (self.height * 2).min(self.max_side);
        self.pixels
            .resize((self.width * height * self.bpp) as usize, 0);
        self.height = height;
        // La textura vieja ya no sirve: en la próxima subida se crea otra y se sube entera.
        self.texture = None;
    }

    /// Copia `data` (`w × h` píxeles de `bpp` bytes, fila tras fila) a `(x, y)`.
    pub(super) fn write(&mut self, (x, y): (u32, u32), w: u32, h: u32, data: &[u8]) {
        let bpp = self.bpp as usize;
        let stride = self.width as usize * bpp;
        let row = w as usize * bpp;
        for line in 0..h as usize {
            let at = (y as usize + line) * stride + x as usize * bpp;
            self.pixels[at..at + row].copy_from_slice(&data[line * row..(line + 1) * row]);
        }
        let (from, to) = self.dirty.unwrap_or((y, y + h));
        self.dirty = Some((from.min(y), to.max(y + h)));
    }

    /// Vacía el atlas sin achicarlo: lo que había deja de existir.
    pub(super) fn clear(&mut self) {
        self.pixels.fill(0);
        self.cursor = (0, 0);
        self.row_height = 0;
        self.dirty = Some((0, self.height));
    }

    /// Sube lo que cambió. Devuelve los bytes subidos y si la textura es nueva (hay que rehacer el
    /// bind group que la usa).
    pub(super) fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> (usize, bool) {
        let created = self.texture.is_none();
        if created {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(self.label),
                size: wgpu::Extent3d {
                    width: self.width,
                    height: self.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            self.texture = Some((texture, view));
            self.dirty = Some((0, self.height));
        }
        let Some((from, to)) = self.dirty.take() else {
            return (0, created);
        };
        let Some((texture, _)) = &self.texture else {
            return (0, created);
        };
        let stride = self.width * self.bpp;
        let bytes = &self.pixels[(from * stride) as usize..(to * stride) as usize];
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: from,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(to - from),
            },
            wgpu::Extent3d {
                width: self.width,
                height: to - from,
                depth_or_array_layers: 1,
            },
        );
        (bytes.len(), created)
    }

    /// La vista de la textura, si ya se subió alguna vez.
    pub(super) fn view(&self) -> Option<&wgpu::TextureView> {
        self.texture.as_ref().map(|(_, view)| view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_go_in_shelves_and_the_atlas_grows_until_its_limit() {
        let mut atlas = Atlas::new("prueba", wgpu::TextureFormat::R8Unorm, 32, 8, 32);
        // Dos de 10 entran en la primera fila (con su píxel de aire); el tercero baja.
        assert_eq!(atlas.allocate(10, 5), Some((1, 1)));
        assert_eq!(atlas.allocate(10, 3), Some((12, 1)));
        // No entra a lo alto (8): crece a 16.
        assert_eq!(atlas.allocate(10, 5), Some((1, 7)));
        assert_eq!(atlas.size(), [32, 16]);
        // Un glifo más ancho que el atlas no entra nunca.
        assert_eq!(atlas.allocate(40, 5), None);
        // Se llena hasta el máximo (32) y después no hay lugar.
        while atlas.allocate(10, 5).is_some() {}
        assert_eq!(atlas.size(), [32, 32]);
        // Vaciado, vuelve a empezar arriba sin achicarse.
        atlas.clear();
        assert_eq!(atlas.allocate(10, 5), Some((1, 1)));
        assert_eq!(atlas.size(), [32, 32]);
    }

    #[test]
    fn writes_land_in_place_and_mark_their_rows() {
        let mut atlas = Atlas::new("prueba", wgpu::TextureFormat::R8Unorm, 8, 8, 8);
        atlas.dirty = None;
        atlas.write((2, 3), 2, 2, &[1, 2, 3, 4]);
        assert_eq!(&atlas.pixels[3 * 8 + 2..3 * 8 + 4], &[1, 2]);
        assert_eq!(&atlas.pixels[4 * 8 + 2..4 * 8 + 4], &[3, 4]);
        assert_eq!(atlas.dirty, Some((3, 5)));
    }
}
