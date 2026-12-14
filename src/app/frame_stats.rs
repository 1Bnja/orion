//! Diagnóstico de frames en la app real: con `ORION_FRAME_STATS=1`, cada 5 segundos Orion imprime
//! cuántos frames dibujó y cuánta CPU le costaron, y si la grilla iba en la GPU o con egui.
//!
//! El costo es el que mide eframe (`IntegrationInfo::cpu_usage`): `ui`, teselar y dibujar, sin la
//! espera del vsync. Completa a `render::frame_cost`, que mide sin ventana: acá entra todo lo que
//! hace un frame de verdad (la barra lateral, los bloques, el cursor) y lo que la ventana realmente
//! se repintó. Como la grilla se cambia en vivo (Configuración → Avanzado), se comparan las dos
//! formas con la misma salida y en la misma ventana.

use std::time::{Duration, Instant};

/// Cada cuánto se imprime.
const EVERY: Duration = Duration::from_secs(5);

pub(super) struct FrameStats {
    enabled: bool,
    since: Instant,
    /// CPU de cada frame desde la última impresión, en segundos.
    samples: Vec<f32>,
    /// Frames en que la grilla fue en la GPU.
    on_gpu: usize,
}

impl FrameStats {
    pub(super) fn from_env() -> Self {
        Self {
            enabled: std::env::var_os("ORION_FRAME_STATS").is_some_and(|v| v != "0"),
            since: Instant::now(),
            samples: Vec::new(),
            on_gpu: 0,
        }
    }

    /// Anota el frame anterior (eframe da su costo al empezar el siguiente).
    pub(super) fn record(&mut self, frame: &eframe::Frame) {
        if !self.enabled {
            return;
        }
        if let Some(cpu) = frame.info().cpu_usage {
            self.samples.push(cpu);
            if crate::renderer::grid_wants_gpu() && super::render::gpu::healthy() {
                self.on_gpu += 1;
            }
        }
        let elapsed = self.since.elapsed();
        if elapsed < EVERY || self.samples.is_empty() {
            return;
        }
        eprintln!("{}", self.summary(elapsed));
        self.samples.clear();
        self.on_gpu = 0;
        self.since = Instant::now();
    }

    fn summary(&mut self, elapsed: Duration) -> String {
        self.samples.sort_by(f32::total_cmp);
        let n = self.samples.len();
        let ms = |s: f32| s * 1000.0;
        let p50 = ms(self.samples[(n - 1) / 2]);
        let p95 = ms(self.samples[(n - 1) * 95 / 100]);
        let total: f32 = self.samples.iter().sum();
        let secs = elapsed.as_secs_f32();
        let grid = match self.on_gpu {
            0 => "egui",
            g if g == n => "GPU",
            _ => "mixta",
        };
        format!(
            "orion: grilla {grid} · {n} frames en {secs:.1} s ({:.0}/s) · CPU por frame p50 {p50:.2} ms, \
             p95 {p95:.2} ms · {:.0} ms de CPU por segundo",
            n as f32 / secs,
            ms(total) / secs,
        )
    }
}
