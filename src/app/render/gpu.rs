//! La grilla de la terminal dibujada en la GPU, al estilo de Ghostty: una instancia por cosa que
//! se ve en un buffer persistente, un atlas de glifos propio y pocas llamadas de dibujo.
//!
//! Por ahora, la base: el atlas (`atlas`) y los glifos rasterizados por epaint mismo (`glyphs`),
//! para que cada letra salga con los mismos píxeles que dibuja egui.

mod atlas;
mod glyphs;

/// Un mapa con un hash rápido (FxHash): las claves son números y caracteres, y SipHash se nota
/// cuando son decenas de miles de búsquedas por frame.
type FastMap<K, V> = std::collections::HashMap<K, V, std::hash::BuildHasherDefault<FxHasher>>;

#[derive(Default)]
struct FxHasher(u64);

impl std::hash::Hasher for FxHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }

    fn write_u8(&mut self, n: u8) {
        self.write_u64(n as u64);
    }

    fn write_u16(&mut self, n: u16) {
        self.write_u64(n as u64);
    }

    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64);
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}
