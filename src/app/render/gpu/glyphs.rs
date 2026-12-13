//! De dónde salen los glifos: un `epaint::Fonts` propio, con las mismas fuentes y opciones que el
//! `egui::Context`, y lo que dibuja copiado a los atlas de la GPU.
//!
//! Para que la grilla se vea igual que con egui, cada glifo tiene que tener los mismos píxeles y
//! caer en el mismo lugar. epaint 0.37 rasteriza con skrifa + vello_cpu, con hinting, con la
//! fuente de respaldo que elige su cadena (y su buscador de fuentes del sistema), con el emoji a
//! color de `sbix`/`COLR`, con la curva de cobertura del tema (`FontColorTransferFunction`) y con
//! hasta cuatro versiones de cada glifo corridas un cuarto de píxel (subpixel binning). Copiar
//! todo eso sería reescribir epaint y perseguirlo en cada versión. En cambio se usa epaint mismo:
//! un `Fonts` creado con las `FontDefinitions` y las `TextOptions` del contexto. Su API pública
//! alcanza: `layout_uncached` de un solo carácter da el `Glyph` (posición, métricas, dónde quedó
//! en su atlas) y `texture_atlas().image()` da sus píxeles, que se copian a nuestro atlas una
//! sola vez por glifo. No se usa el atlas del contexto porque solo se puede leer clonándolo
//! entero (decenas de MB) y porque egui lo vacía cuando se llena.
//!
//! Para un subpixel bin distinto de cero, el carácter se arma con `leading_space` de un cuarto,
//! medio o tres cuartos de píxel: epaint lo rasteriza en ese bin exacto. Y para saber si un glifo
//! usa bins (no los usan el CJK, los emoji ni las fuentes que lo apagan) se lo arma a 0,75 px:
//! con bins queda en el píxel 0 (bin 3); sin bins, redondeado al píxel 1.
//!
//! Lo que no es por bin (avance, métricas de la fila) se guarda por fuente y carácter en `Info`;
//! el bitmap, por fuente, carácter y bin en `Bitmap`. El ASCII, que es casi todo, va en tablas
//! en vez de mapas: llenar una pantalla de 4K son decenas de miles de búsquedas por frame.

use super::FastMap;
use super::atlas::Atlas;
use eframe::egui::epaint::text::{FontDefinitions, Fonts, LayoutJob, TextOptions, ViewportKey};
use eframe::egui::{Color32, FontFamily, FontId, Vec2};
use eframe::egui_wgpu::wgpu;
use std::sync::Arc;

/// Lado del atlas de nuestro `Fonts`. Es solo un paso intermedio (de ahí se copian los glifos),
/// así que alcanza con uno chico; epaint lo vacía solo al pasar el 80 %.
const SCRATCH_ATLAS_SIDE: usize = 2048;

/// Las fuentes del contexto, tal como las vio el hilo de la interfaz. `fingerprint` cambia si
/// cambian (otra fuente, otro tamaño de respaldo…), y entonces se rehace el `Fonts` propio.
#[derive(Clone)]
pub(super) struct FontSource {
    pub(super) definitions: Arc<FontDefinitions>,
    pub(super) fingerprint: u64,
}

/// Una huella barata de las fuentes: los nombres, las familias y a qué datos apunta cada una
/// (por puntero: los `Arc<FontData>` se comparten, compararlos byte a byte costaría cientos de MB).
pub(super) fn fingerprint(definitions: &FontDefinitions) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for (name, data) in &definitions.font_data {
        name.hash(&mut h);
        (Arc::as_ptr(data) as usize).hash(&mut h);
    }
    definitions.families.hash(&mut h);
    h.finish()
}

/// Lo que se sabe de un carácter en una fuente, sea cual sea su bin.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Info {
    /// Avance en puntos (`Glyph::advance_width`) y en píxeles.
    pub(super) advance_pt: f32,
    pub(super) advance_px: f32,
    /// `FontsView::glyph_width`: lo que mide `push_cell` para decidir si cabe en su hueco.
    pub(super) width_pt: f32,
    /// Las métricas del `Glyph` con que epaint ubica la fila (ver `row`).
    pub(super) line_height: f32,
    pub(super) font_ascent: f32,
    pub(super) font_height: f32,
    pub(super) face_ascent: f32,
    pub(super) face_height: f32,
    /// `Glyph::pos.y` cuando el carácter va solo en su galley (los glifos sueltos).
    pub(super) single_y: f32,
    /// Alto del galley de un solo carácter: con eso se centran los glifos achicados.
    pub(super) galley_height: f32,
    /// ¿Se dibuja en cuatro posiciones de subpíxel?
    pub(super) binning: bool,
    /// No hay glifo (un carácter invisible): no avanza ni dibuja.
    pub(super) empty: bool,
}

/// Dónde quedó un glifo en nuestro atlas y cómo se ubica respecto a su origen.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bitmap {
    /// En el atlas a color (emoji) o en el de cobertura.
    pub(super) color: bool,
    /// x, y, ancho y alto en píxeles del atlas.
    pub(super) texel: [u32; 4],
    /// `UvRect::offset`, en puntos.
    pub(super) offset: Vec2,
}

/// El atlas se llenó del todo: hay que vaciarlo y volver a armar el frame.
#[derive(Debug)]
pub(super) struct AtlasFull;

/// Una fuente ya vista, con su número.
pub(super) type FontKey = u16;

/// Bins de subpíxel: 0, ¼, ½ y ¾ de píxel.
const BINS: usize = 4;

pub(super) struct Glyphs {
    fonts: Option<Fonts>,
    fingerprint: u64,
    options: Option<TextOptions>,
    pixels_per_point: f32,
    system_fonts: bool,
    font_keys: FastMap<(FontFamily, u32), FontKey>,
    font_ids: Vec<FontId>,
    infos: FastMap<(FontKey, char), Info>,
    bitmaps: FastMap<(FontKey, char, u8), Option<Bitmap>>,
    /// Lo mismo para el ASCII, en tablas: `[fuente][carácter]` y `[fuente][carácter][bin]`.
    ascii_infos: Vec<[Option<Info>; 128]>,
    ascii_bitmaps: Vec<[[Option<Option<Bitmap>>; BINS]; 128]>,
    pub(super) mask: Atlas,
    pub(super) color: Atlas,
    /// Sube cada vez que lo guardado deja de valer (otras fuentes, otra escala, atlas vaciado):
    /// las filas armadas con una generación vieja se vuelven a armar.
    pub(super) generation: u64,
}

impl Glyphs {
    pub(super) fn new(max_side: u32, system_fonts: bool) -> Self {
        Self {
            fonts: None,
            fingerprint: 0,
            options: None,
            pixels_per_point: 0.0,
            system_fonts,
            font_keys: FastMap::default(),
            font_ids: Vec::new(),
            infos: FastMap::default(),
            bitmaps: FastMap::default(),
            ascii_infos: Vec::new(),
            ascii_bitmaps: Vec::new(),
            // Arrancan chicos (se suben enteros al crear la textura) y crecen a lo alto.
            mask: Atlas::new(
                "orion_grilla_atlas_cobertura",
                wgpu::TextureFormat::R8Unorm,
                1024,
                256,
                max_side,
            ),
            color: Atlas::new(
                "orion_grilla_atlas_color",
                wgpu::TextureFormat::Rgba8Unorm,
                512,
                128,
                max_side,
            ),
            generation: 0,
        }
    }

    /// Se pone al día con las fuentes, las opciones de texto y la escala del frame. Si algo
    /// cambió, todo lo guardado se tira.
    pub(super) fn sync(
        &mut self,
        source: &FontSource,
        options: TextOptions,
        pixels_per_point: f32,
    ) {
        let options = TextOptions {
            max_texture_side: SCRATCH_ATLAS_SIDE,
            ..options
        };
        let fonts_changed = self.fonts.is_none() || self.fingerprint != source.fingerprint;
        if fonts_changed
            || self.options != Some(options)
            || self.pixels_per_point != pixels_per_point
        {
            if fonts_changed {
                let mut fonts = Fonts::new(options, (*source.definitions).clone());
                if self.system_fonts {
                    // El mismo buscador de respaldos que instala eframe en el contexto.
                    let provider: Arc<dyn eframe::egui::epaint::text::FontProvider> =
                        Arc::new(egui_system_font_provider::SystemFontProvider::new());
                    fonts = fonts.with_font_providers(vec![provider]);
                }
                self.fonts = Some(fonts);
                self.fingerprint = source.fingerprint;
            }
            self.options = Some(options);
            self.pixels_per_point = pixels_per_point;
            self.forget();
        }
        if let Some(fonts) = &mut self.fonts {
            // Aplica las opciones nuevas y vacía su atlas intermedio si pasó el 80 %: lo que ya
            // copiamos al nuestro sigue valiendo.
            fonts.begin_pass(options, ViewportKey::default());
        }
    }

    /// Olvida todos los glifos y vacía los atlas.
    pub(super) fn forget(&mut self) {
        self.font_keys.clear();
        self.font_ids.clear();
        self.infos.clear();
        self.bitmaps.clear();
        self.ascii_infos.clear();
        self.ascii_bitmaps.clear();
        self.mask.clear();
        self.color.clear();
        self.generation += 1;
    }

    /// El número de una fuente (familia y tamaño).
    pub(super) fn font(&mut self, id: &FontId) -> FontKey {
        let key = (id.family.clone(), id.size.to_bits());
        if let Some(&k) = self.font_keys.get(&key) {
            return k;
        }
        let k = self.font_ids.len() as FontKey;
        self.font_ids.push(id.clone());
        self.ascii_infos.push([None; 128]);
        self.ascii_bitmaps.push([[None; BINS]; 128]);
        self.font_keys.insert(key, k);
        k
    }

    pub(super) fn info(&mut self, font: FontKey, c: char) -> Result<Info, AtlasFull> {
        if c.is_ascii() {
            if let Some(info) = self.ascii_infos[font as usize][c as usize] {
                return Ok(info);
            }
        } else if let Some(info) = self.infos.get(&(font, c)) {
            return Ok(*info);
        }
        let info = self.load(font, c)?;
        if c.is_ascii() {
            self.ascii_infos[font as usize][c as usize] = Some(info);
        } else {
            self.infos.insert((font, c), info);
        }
        Ok(info)
    }

    /// El bitmap de un carácter en un bin (0..4). None si no dibuja nada (un espacio).
    pub(super) fn bitmap(
        &mut self,
        font: FontKey,
        c: char,
        bin: u8,
    ) -> Result<Option<Bitmap>, AtlasFull> {
        if c.is_ascii() {
            if let Some(b) = self.ascii_bitmaps[font as usize][c as usize][bin as usize] {
                return Ok(b);
            }
        } else if let Some(b) = self.bitmaps.get(&(font, c, bin)) {
            return Ok(*b);
        }
        let galley = self.layout(font, c, bin as f32 * 0.25);
        let bitmap = match galley.rows.first().and_then(|row| row.glyphs.first()) {
            Some(glyph) => self.place(glyph)?,
            None => None,
        };
        self.remember(font, c, bin, bitmap);
        Ok(bitmap)
    }

    fn remember(&mut self, font: FontKey, c: char, bin: u8, bitmap: Option<Bitmap>) {
        if c.is_ascii() {
            self.ascii_bitmaps[font as usize][c as usize][bin as usize] = Some(bitmap);
        } else {
            self.bitmaps.insert((font, c, bin), bitmap);
        }
    }

    /// Un carácter solo, con `lead_px` píxeles antes: así epaint lo pone en ese subpixel bin.
    fn layout(&mut self, font: FontKey, c: char, lead_px: f32) -> eframe::egui::Galley {
        let ppp = self.pixels_per_point;
        let id = self.font_ids[font as usize].clone();
        // El mismo trabajo que `layout_no_wrap`, que es como egui arma los glifos sueltos.
        let mut job = LayoutJob::simple(c.to_string(), id, Color32::WHITE, f32::INFINITY);
        job.sections[0].leading_space = lead_px / ppp;
        let fonts = self.fonts.as_mut().expect("sync antes de pedir glifos");
        fonts.layout_uncached(ppp, Arc::new(job))
    }

    /// Mide un carácter (bin 0) y averigua si usa bins (a 0,75 px). De paso guarda los bitmaps de
    /// esos dos bins, que ya se rasterizaron.
    fn load(&mut self, font: FontKey, c: char) -> Result<Info, AtlasFull> {
        let ppp = self.pixels_per_point;
        let galley = self.layout(font, c, 0.0);
        let id = self.font_ids[font as usize].clone();
        let width_pt = self
            .fonts
            .as_mut()
            .expect("sync antes de pedir glifos")
            .with_pixels_per_point(ppp)
            .glyph_width(&id, c);
        let Some(glyph) = galley.rows.first().and_then(|row| row.glyphs.first()) else {
            return Ok(Info {
                width_pt,
                empty: true,
                ..Default::default()
            });
        };
        let bitmap = self.place(glyph)?;
        self.remember(font, c, 0, bitmap);

        let probe = self.layout(font, c, 0.75);
        let binning = match probe.rows.first().and_then(|row| row.glyphs.first()) {
            Some(shifted) if (shifted.pos.x * ppp).round() == 0.0 => {
                let bitmap = self.place(shifted)?;
                self.remember(font, c, 3, bitmap);
                true
            }
            _ => false,
        };
        Ok(Info {
            advance_pt: glyph.advance_width,
            advance_px: glyph.advance_width * ppp,
            width_pt,
            line_height: glyph.line_height,
            font_ascent: glyph.font_ascent,
            font_height: glyph.font_height,
            face_ascent: glyph.font_face_ascent,
            face_height: glyph.font_face_height,
            single_y: glyph.pos.y,
            galley_height: galley.size().y,
            binning,
            empty: false,
        })
    }

    /// Copia los píxeles de un glifo del atlas de epaint al nuestro.
    fn place(
        &mut self,
        glyph: &eframe::egui::epaint::text::Glyph,
    ) -> Result<Option<Bitmap>, AtlasFull> {
        let uv = glyph.uv_rect;
        if uv.is_nothing() {
            return Ok(None);
        }
        let Self {
            fonts, mask, color, ..
        } = self;
        let image = fonts
            .as_ref()
            .expect("sync antes de pedir glifos")
            .texture_atlas()
            .image();
        let (x0, y0) = (uv.min[0] as usize, uv.min[1] as usize);
        let (w, h) = (
            (uv.max[0] - uv.min[0]) as u32,
            (uv.max[1] - uv.min[1]) as u32,
        );
        let atlas = if glyph.is_color { color } else { mask };
        let pos = atlas.allocate(w, h).ok_or(AtlasFull)?;
        let mut data = Vec::with_capacity((w * h * if glyph.is_color { 4 } else { 1 }) as usize);
        for y in 0..h as usize {
            for x in 0..w as usize {
                let px = image[(x0 + x, y0 + y)];
                if glyph.is_color {
                    data.extend_from_slice(&px.to_array());
                } else {
                    // Blanco premultiplicado: los cuatro canales valen la cobertura (ya pasada por
                    // la curva del tema), así que alcanza con uno.
                    data.push(px.a());
                }
            }
        }
        atlas.write(pos, w, h, &data);
        Ok(Some(Bitmap {
            color: glyph.is_color,
            texel: [pos.0, pos.1, w, h],
            offset: uv.offset,
        }))
    }
}
