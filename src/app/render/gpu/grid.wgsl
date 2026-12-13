// La grilla de la terminal: un rectángulo por instancia, liso (fondos, bloques, líneas) o con un
// glifo del atlas. Ver `gpu/pipeline.rs`.
//
// El color y la mezcla son los de `egui_wgpu` (egui.wgsl) a propósito, para que los píxeles
// coincidan: el color de la instancia es un Color32 premultiplicado en espacio gamma, la textura
// también está en gamma (no es sRGB), se multiplican en gamma, se aplica el mismo dithering y solo
// al final, si el destino es sRGB, se pasa a lineal.

struct Globals {
    // Tamaño del destino en píxeles.
    screen: vec2<f32>,
    // 1 si egui_wgpu hace dithering (eframe lo hace por defecto).
    dithering: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var mask_atlas: texture_2d<f32>;
@group(0) @binding(2) var color_atlas: texture_2d<f32>;
@group(0) @binding(3) var atlas_sampler: sampler;

// Esquina (en píxeles enteros) de cada fila del panel: las instancias son relativas a ella.
@group(1) @binding(0) var<uniform> origins: array<vec4<f32>, 1024>;

const KIND_RECT: u32 = 0u;
const KIND_MASK: u32 = 1u;
const KIND_COLOR: u32 = 2u;
const KIND_ITALIC: u32 = 4u;
const SLOT_SHIFT: u32 = 16u;

struct Instance {
    @location(0) rect: vec4<f32>,
    @location(1) inner: vec4<f32>,
    @location(2) color: u32,
    @location(3) kind: u32,
};

struct Varyings {
    @builtin(position) position: vec4<f32>,
    // Gamma, premultiplicado, 0-1.
    @location(0) color: vec4<f32>,
    // Glifo: texeles del atlas.
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) kind: u32,
    // Rectángulo: borde exterior e interior de la rampa de suavizado, en píxeles del destino.
    @location(3) @interpolate(flat) outer: vec4<f32>,
    @location(4) @interpolate(flat) inner: vec4<f32>,
};

// [u8; 4] sRGB empaquetado en un u32 -> [r, g, b, a] en 0-1 (igual que egui.wgsl).
fn unpack_color(color: u32) -> vec4<f32> {
    return vec4<f32>(
        f32(color & 255u),
        f32((color >> 8u) & 255u),
        f32((color >> 16u) & 255u),
        f32((color >> 24u) & 255u),
    ) / 255.0;
}

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, instance: Instance) -> Varyings {
    // Tira de triángulos: 0 = arriba a la izquierda, 1 = arriba a la derecha, 2 y 3 abajo.
    let corner = vec2<f32>(f32(vertex & 1u), f32(vertex >> 1u));
    let origin = origins[instance.kind >> SLOT_SHIFT].xy;
    var pos = mix(instance.rect.xy, instance.rect.zw, corner);
    if (instance.kind & KIND_ITALIC) != 0u {
        // Como epaint: la arista de arriba se corre un cuarto del alto del glifo.
        pos.x += (1.0 - corner.y) * (instance.rect.w - instance.rect.y) * 0.25;
    }
    pos += origin;

    var out: Varyings;
    out.position = vec4<f32>(
        2.0 * pos.x / globals.screen.x - 1.0,
        1.0 - 2.0 * pos.y / globals.screen.y,
        0.0,
        1.0,
    );
    out.color = unpack_color(instance.color);
    out.uv = mix(instance.inner.xy, instance.inner.zw, corner);
    out.kind = instance.kind & 3u;
    out.outer = instance.rect + origin.xyxy;
    out.inner = instance.inner + origin.xyxy;
    return out;
}

// Opacidad en un eje: plena entre `i0` e `i1`, cero fuera de `o0`..`o1` y lineal en el medio, como
// interpola egui el anillo de suavizado. Si un borde no tiene rampa (`i == o`), es un corte neto.
fn ramp(p: f32, o0: f32, i0: f32, i1: f32, o1: f32) -> f32 {
    var a = 1.0;
    if i0 > o0 {
        a = min(a, (p - o0) / (i0 - o0));
    } else if p < o0 {
        a = 0.0;
    }
    if o1 > i1 {
        a = min(a, (o1 - p) / (o1 - i1));
    } else if p > o1 {
        a = 0.0;
    }
    return clamp(a, 0.0, 1.0);
}

fn coverage(in: Varyings) -> vec4<f32> {
    // `textureSampleLevel` y no `textureSample`: se puede llamar dentro de un `if` que depende de
    // la instancia. Los atlas tienen un solo nivel, así que da lo mismo.
    if in.kind == KIND_MASK {
        let size = vec2<f32>(textureDimensions(mask_atlas));
        let a = textureSampleLevel(mask_atlas, atlas_sampler, in.uv / size, 0.0).r;
        // En egui el glifo es blanco premultiplicado: los cuatro canales valen la cobertura.
        return vec4<f32>(a);
    }
    if in.kind == KIND_COLOR {
        let size = vec2<f32>(textureDimensions(color_atlas));
        return textureSampleLevel(color_atlas, atlas_sampler, in.uv / size, 0.0);
    }
    let p = in.position.xy;
    let a = ramp(p.x, in.outer.x, in.inner.x, in.inner.z, in.outer.z)
        * ramp(p.y, in.outer.y, in.inner.y, in.inner.w, in.outer.w);
    return vec4<f32>(a);
}

// --- Lo que sigue es copia de egui.wgsl (egui_wgpu 0.37) ---

fn interleaved_gradient_noise(n: vec2<f32>) -> f32 {
    let f = 0.06711056 * n.x + 0.00583715 * n.y;
    return fract(52.9829189 * fract(f));
}

fn dither_interleaved(rgb: vec3<f32>, levels: f32, frag_coord: vec4<f32>) -> vec3<f32> {
    var noise = interleaved_gradient_noise(frag_coord.xy);
    noise = (noise - 0.5) * 0.95;
    return rgb + noise / (levels - 1.0);
}

fn linear_from_gamma_rgb(srgb: vec3<f32>) -> vec3<f32> {
    let cutoff = srgb < vec3<f32>(0.04045);
    let lower = srgb / vec3<f32>(12.92);
    let higher = pow((srgb + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
    return select(higher, lower, cutoff);
}

fn shade(in: Varyings) -> vec4<f32> {
    var out_color_gamma = in.color * coverage(in);
    if globals.dithering == 1u {
        let rgb = dither_interleaved(out_color_gamma.rgb, 256.0, in.position);
        out_color_gamma = vec4<f32>(rgb, out_color_gamma.a);
    }
    return out_color_gamma;
}

@fragment
fn fs_main_gamma_framebuffer(in: Varyings) -> @location(0) vec4<f32> {
    return shade(in);
}

@fragment
fn fs_main_linear_framebuffer(in: Varyings) -> @location(0) vec4<f32> {
    let out_color_gamma = shade(in);
    return vec4<f32>(linear_from_gamma_rgb(out_color_gamma.rgb), out_color_gamma.a);
}
