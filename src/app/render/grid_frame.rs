//! Lo que muestra la grilla de la terminal en un frame, ya resuelto: el contrato entre quien lee el
//! `Term` y quien lo dibuja.
//!
//! Hay dos formas de dibujar la grilla y las dos consumen exactamente esto:
//!
//! - **egui** (`render::build_row`): formas de egui que egui tesela en la CPU en cada frame. Es el
//!   camino de siempre y el de respaldo cuando no hay wgpu (OpenGL) o la GPU falla.
//! - **GPU** (`render::gpu`): una instancia por celda en un buffer persistente y un atlas de glifos
//!   propio, dibujado con un callback de `egui_wgpu`. Solo sube las filas que cambiaron.
//!
//! Que los dos lean el mismo `GridFrame` es lo que permite compararlos: para una misma foto, las
//! dos imágenes tienen que coincidir (con tolerancia de suavizado), y la medición de
//! `render::frame_cost` mide el costo de cada uno sobre las mismas pantallas.
//!
//! Qué tiene que dibujar cada renderer, en este orden y recortado a `clip`:
//!
//! 1. **Fondos**: cada celda con `bg != default_bg` rellena su hueco: `cell.x` de ancho, o el doble
//!    si es `WIDE`, por `cell.y` de alto, desde `(left + col * cell.x, top)`.
//! 2. **Elementos de bloque** (U+2580–U+259F, `▀▄█▌▐░▒▓` y los cuartos): rectángulos del color del
//!    frente alineados a píxeles enteros, no el glifo de la fuente (ver `render::block_rects`).
//! 3. **Glifos**: desde `(left + col * cell.x, top + text_dy)`, con `bold_font` si es `BOLD` y
//!    `font` si no; inclinados si es `ITALIC`. Las celdas `SPACER` (la mitad derecha de un
//!    carácter ancho) no dibujan glifo. Un glifo que no mide lo que su hueco (respaldo, emoji, CJK)
//!    se achica hasta caber, o se centra si sobra lugar (ver `render::glyph_fit`).
//! 4. **Líneas**: `UNDERLINE` y `STRIKE`, de 1 punto y del color del frente.
//!
//! La selección ya viene aplicada en `fg` y `bg`. El cursor, el subrayado de links, los bloques de
//! comandos y todo lo demás lo sigue dibujando egui encima: no es parte de la grilla.

use eframe::egui::{Color32, FontId, Rect, Vec2};
use std::sync::Arc;

/// Cómo se dibuja una celda, además de sus colores.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) struct CellStyle(u8);

impl CellStyle {
    pub(crate) const BOLD: Self = Self(1);
    pub(crate) const ITALIC: Self = Self(1 << 1);
    /// Cualquiera de los subrayados: por ahora todos se dibujan como uno simple.
    pub(crate) const UNDERLINE: Self = Self(1 << 2);
    pub(crate) const STRIKE: Self = Self(1 << 3);
    /// Carácter que ocupa dos columnas (CJK, muchos emoji): su hueco mide `2 * cell.x`.
    pub(crate) const WIDE: Self = Self(1 << 4);
    /// La mitad derecha de un carácter ancho: pinta su fondo, pero no glifo.
    pub(crate) const SPACER: Self = Self(1 << 5);

    pub(crate) const fn empty() -> Self {
        Self(0)
    }

    pub(crate) const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub(crate) fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub(crate) const fn bits(self) -> u8 {
        self.0
    }
}

impl std::ops::BitOr for CellStyle {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// Una celda tal como se ve: el carácter, sus colores ya resueltos (tema, paleta, inverso,
/// contraste mínimo y selección) y su estilo.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct CellView {
    pub(crate) c: char,
    pub(crate) fg: Color32,
    pub(crate) bg: Color32,
    pub(crate) style: CellStyle,
}

/// Una fila visible de la grilla.
#[derive(Clone, Debug)]
pub(crate) struct RowView {
    /// Borde de arriba, en puntos de pantalla (ya incluye el aire antes de cada bloque).
    pub(crate) top: f32,
    /// Hash de todo lo que cambia cómo se ve la fila: sus celdas y el estilo de la grilla
    /// (`GridFrame::style_key`). Dos filas con la misma clave se dibujan igual, en cualquier altura.
    pub(crate) key: u64,
    /// Una por columna, incluidas las `SPACER`. Compartidas: una fila que no cambió entre frames
    /// se reusa sin copiarla.
    pub(crate) cells: Arc<[CellView]>,
}

/// La grilla de un frame, lista para dibujar.
#[derive(Clone, Debug)]
pub(crate) struct GridFrame {
    /// Borde izquierdo de la columna 0, en puntos de pantalla.
    pub(crate) left: f32,
    /// Medida de una celda en puntos, ya redondeada a píxeles enteros.
    pub(crate) cell: Vec2,
    /// Desde el borde de arriba de la fila hasta el de arriba del texto.
    pub(crate) text_dy: f32,
    /// Píxeles por punto de la pantalla.
    pub(crate) pixels_per_point: f32,
    pub(crate) font: FontId,
    pub(crate) bold_font: FontId,
    /// El fondo del tema: las celdas con este fondo no lo pintan (deja ver Mica o vibrancy).
    pub(crate) default_bg: Color32,
    /// Lo que cambia cómo se dibuja cualquier fila (fuente, tamaño, escala, celda, tema): si cambia,
    /// todo lo guardado por fila deja de servir.
    pub(crate) style_key: u64,
    /// Fuera de esto no se dibuja nada.
    pub(crate) clip: Rect,
    /// Las filas visibles, de arriba a abajo. Las de un bloque colapsado no están.
    pub(crate) rows: Vec<RowView>,
}
