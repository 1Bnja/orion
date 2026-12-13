//! Con qué dibuja Orion. Como Warp: wgpu sobre la API gráfica nativa de cada sistema (DirectX 12
//! en Windows, Metal en macOS), y OpenGL de respaldo si la nativa no arranca.
//!
//! En Windows, OpenGL frenaba el arrastre de la ventana: medido en un monitor de 144 Hz, la
//! ventana se movía 49 veces por segundo; con wgpu, 144.
//!
//! En macOS, Automático usa Metal también con el material translúcido: OpenGL está deprecado ahí,
//! y el renderer de la grilla en la GPU (`app::render::gpu`) solo existe sobre wgpu. Con Metal la
//! ventana transparente funciona sin nada extra: egui-wgpu pide un `CompositeAlphaMode` con
//! transparencia (Metal ofrece `PostMultiplied`), wgpu-hal deja la `CAMetalLayer` con
//! `isOpaque = NO`, y Core Animation compone su contenido como alfa premultiplicado, que es justo
//! lo que pinta egui (y `clear_color` en cero deja ver el `NSVisualEffectView` de `backdrop`).
//!
//! En equipos con dos GPU, la dedicada: `PowerPreference::HighPerformance` en wgpu, y en Windows
//! los símbolos de NVIDIA Optimus y AMD PowerXpress para que el driver la elija también con OpenGL
//! (ver `NvOptimusEnablement`).

use crate::backdrop::Backdrop;
use eframe::egui_wgpu::wgpu;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

/// Un motor que se puede elegir en Configuración o en config.toml (`renderer = ...`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Gpu {
    /// El nativo del sistema, y si no arranca, los demás en orden.
    Auto,
    DirectX12,
    Vulkan,
    Metal,
    OpenGl,
}

/// Los nombres que se escriben en config.toml, en orden.
pub(crate) const GPUS: [(&str, Gpu); 5] = [
    ("Automático", Gpu::Auto),
    ("DirectX 12", Gpu::DirectX12),
    ("Vulkan", Gpu::Vulkan),
    ("Metal", Gpu::Metal),
    ("OpenGL", Gpu::OpenGl),
];

impl Gpu {
    pub(crate) fn name(self) -> &'static str {
        GPUS.iter().find(|g| g.1 == self).map_or("", |g| g.0)
    }

    /// Si existe en este sistema (Metal solo en macOS; DirectX 12 y Vulkan solo en Windows).
    pub(crate) fn available(self) -> bool {
        match self {
            Gpu::Auto | Gpu::OpenGl => true,
            Gpu::DirectX12 | Gpu::Vulkan => cfg!(windows),
            Gpu::Metal => cfg!(target_os = "macos"),
        }
    }

    /// Si con este motor se ve el material de la ventana (Mica, acrílico, vibrancy).
    /// Con DirectX 12 sí, porque Orion lo usa a través de DirectComposition (`options`).
    /// Vulkan en Windows solo presenta opaco.
    fn see_through(self) -> bool {
        self != Gpu::Vulkan
    }

    /// Lo que entiende wgpu; None = OpenGL (y Automático, que no es un motor concreto).
    fn backends(self) -> Option<wgpu::Backends> {
        match self {
            Gpu::DirectX12 => Some(wgpu::Backends::DX12),
            Gpu::Vulkan => Some(wgpu::Backends::VULKAN),
            Gpu::Metal => Some(wgpu::Backends::METAL),
            Gpu::Auto | Gpu::OpenGl => None,
        }
    }
}

/// El motor con ese nombre, sin importar mayúsculas ni tildes ("directx12", "dx12", "opengl", "auto").
pub(crate) fn find_gpu(name: &str) -> Option<Gpu> {
    let fold = |s: &str| {
        s.trim()
            .to_lowercase()
            .replace('á', "a")
            .replace([' ', '-', '_'], "")
    };
    let wanted = fold(name);
    let alias = match wanted.as_str() {
        "auto" | "automatic" => Some(Gpu::Auto),
        "dx12" | "d3d12" => Some(Gpu::DirectX12),
        "gl" => Some(Gpu::OpenGl),
        _ => None,
    };
    alias.or_else(|| GPUS.iter().find(|g| fold(g.0) == wanted).map(|g| g.1))
}

/// En qué orden probar los motores. Automático: el nativo primero, también en macOS con un
/// material transparente (Metal lo muestra detrás del texto igual que OpenGL; ver el encabezado).
/// Siempre termina en OpenGL, que funciona en casi cualquier equipo.
pub(crate) fn attempts(choice: Gpu) -> Vec<Gpu> {
    let mut order = match choice {
        Gpu::Auto if cfg!(target_os = "macos") => vec![Gpu::Metal],
        Gpu::Auto => vec![Gpu::DirectX12, Gpu::Vulkan],
        chosen => vec![chosen],
    };
    if !order.contains(&Gpu::OpenGl) {
        order.push(Gpu::OpenGl);
    }
    order.retain(|g| g.available());
    order
}

/// Las opciones de eframe para dibujar con `gpu`.
pub(crate) fn options(gpu: Gpu) -> (eframe::Renderer, eframe::egui_wgpu::WgpuConfiguration) {
    use eframe::egui_wgpu::{SurfaceConfig, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
    let Some(backends) = gpu.backends() else {
        return (eframe::Renderer::Glow, WgpuConfiguration::default());
    };
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = backends;
    // La GPU dedicada en equipos con dos (una RTX junto a la integrada de Intel o AMD): con
    // LowPower, wgpu elegiría la integrada y la grilla en la GPU iría más lenta. Ya es lo que hace
    // egui-wgpu por defecto, pero lo dejamos escrito para que no cambie con una versión nueva.
    // WGPU_POWER_PREF=low sigue sirviendo para probar con la integrada.
    setup.power_preference =
        wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::HighPerformance);
    // DirectComposition en vez del HWND: es lo que deja ver Mica y acrílico detrás de Orion.
    // `with_env` deja probar la otra con WGPU_DX12_PRESENTATION_SYSTEM=hwnd.
    setup
        .instance_descriptor
        .backend_options
        .dx12
        .presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual.with_env();
    let config = WgpuConfiguration {
        // Un frame en cola, no dos: lo que escribes aparece antes. Orion dibuja poco por frame.
        surface: SurfaceConfig::LOW_LATENCY,
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    };
    (eframe::Renderer::Wgpu, config)
}

/// Le pide al driver de NVIDIA (Optimus) la GPU dedicada en laptops con dos tarjetas. El driver
/// busca este símbolo exportado en el .exe al arrancar; sirve también con el respaldo OpenGL,
/// donde wgpu no elige el adaptador. `build.rs` le pide al linker que lo exporte: rustc no
/// exporta símbolos de un ejecutable por su cuenta. `#[used]` evita que el linker lo descarte.
#[cfg(windows)]
#[allow(non_upper_case_globals)] // el nombre lo fija NVIDIA
#[used]
#[unsafe(no_mangle)]
pub static NvOptimusEnablement: u32 = 1;

/// Lo mismo para el driver de AMD (PowerXpress / Switchable Graphics).
#[cfg(windows)]
#[allow(non_upper_case_globals)] // el nombre lo fija AMD
#[used]
#[unsafe(no_mangle)]
pub static AmdPowerXpressRequestHighPerformance: i32 = 1;

/// El motor con el que arrancó la ventana.
static ACTIVE: AtomicU8 = AtomicU8::new(Gpu::OpenGl as u8);
/// La tarjeta gráfica que eligió wgpu ("NVIDIA GeForce RTX 5070"), para mostrarla.
static ADAPTER: Mutex<String> = Mutex::new(String::new());

pub(crate) fn set_active(gpu: Gpu) {
    ACTIVE.store(gpu as u8, Ordering::Relaxed);
}

pub(crate) fn active() -> Gpu {
    let n = ACTIVE.load(Ordering::Relaxed);
    GPUS.iter()
        .map(|g| g.1)
        .find(|&g| g as u8 == n)
        .unwrap_or(Gpu::OpenGl)
}

/// Anota la tarjeta en uso, al crear la app.
pub(crate) fn note_adapter(cc: &eframe::CreationContext<'_>) {
    if let Some(state) = &cc.wgpu_render_state {
        *ADAPTER.lock().unwrap_or_else(|e| e.into_inner()) = state.adapter.get_info().name;
    }
}

/// "DirectX 12 · NVIDIA GeForce RTX 5070", o solo el motor.
pub(crate) fn describe() -> String {
    let adapter = ADAPTER.lock().unwrap_or_else(|e| e.into_inner()).clone();
    match adapter.is_empty() {
        true => active().name().to_string(),
        false => format!("{} · {adapter}", active().name()),
    }
}

/// El material que se puede mostrar con el motor en uso: con Vulkan, ninguno.
pub(crate) fn shown_backdrop(wanted: Backdrop) -> Backdrop {
    if active().see_through() {
        wanted
    } else {
        Backdrop::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_aliases_are_found() {
        assert_eq!(find_gpu("automatico"), Some(Gpu::Auto));
        assert_eq!(find_gpu("DirectX 12"), Some(Gpu::DirectX12));
        assert_eq!(find_gpu("dx12"), Some(Gpu::DirectX12));
        assert_eq!(find_gpu("opengl"), Some(Gpu::OpenGl));
        assert_eq!(find_gpu("metal"), Some(Gpu::Metal));
        assert_eq!(find_gpu("vidrio"), None);
        for (name, gpu) in GPUS {
            assert_eq!(gpu.name(), name);
        }
    }

    #[test]
    fn the_native_api_goes_first_and_opengl_last() {
        let auto = attempts(Gpu::Auto);
        assert_eq!(auto.last(), Some(&Gpu::OpenGl));
        if cfg!(windows) {
            assert_eq!(auto, [Gpu::DirectX12, Gpu::Vulkan, Gpu::OpenGl]);
            assert_eq!(attempts(Gpu::Vulkan), [Gpu::Vulkan, Gpu::OpenGl]);
            // Metal no existe en Windows: queda OpenGL.
            assert_eq!(attempts(Gpu::Metal), [Gpu::OpenGl]);
        }
        if cfg!(target_os = "macos") {
            // Metal primero aunque haya material: OpenGL queda solo de respaldo.
            assert_eq!(auto, [Gpu::Metal, Gpu::OpenGl]);
            assert_eq!(attempts(Gpu::DirectX12), [Gpu::OpenGl]);
        }
        assert_eq!(attempts(Gpu::OpenGl), [Gpu::OpenGl]);
    }
}
