//! El pipeline de wgpu de la grilla: un solo shader (`grid.wgsl`) y un solo tipo de instancia
//! para todo lo que tiene la grilla, así cada panel se dibuja con una o dos llamadas.
//!
//! Un pipeline por pasada (fondos, bloques, glifos, líneas) sería lo de manual, pero el orden en
//! que egui dibuja es por fila (fondos, glifos y líneas de la fila 1, después los de la 2…): si
//! la cola de una `g` baja a la fila de abajo, el fondo de esa fila la tapa. Con todo en un mismo
//! buffer y en ese orden, una sola llamada de dibujo da el mismo resultado (la GPU mezcla en el
//! orden de las primitivas) y sin cambiar de pipeline.
//!
//! La mezcla y el formato copian los de `egui_wgpu::Renderer`: `One, OneMinusSrcAlpha` para el
//! color, `OneMinusDstAlpha, One` para el alfa, y la entrada del fragment shader según el destino
//! sea sRGB o no. El sampler es lineal y sin repetir, como el de su atlas de fuentes.
//!
//! Hay dos grupos de bind: el 0, compartido (tamaño del destino, dithering, los dos atlas y el
//! sampler), y el 1, de cada panel (la tabla con la esquina de cada fila).

use super::row::Instance;
use eframe::egui_wgpu::wgpu;

/// Filas (con algo que dibujar) que un panel puede tener a la vez: el tamaño de la tabla de
/// orígenes del shader. 16 KB de uniform, dentro del mínimo que garantiza cualquier GPU.
pub(super) const MAX_SLOTS: u32 = 1024;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    screen: [f32; 2],
    dithering: u32,
    _pad: u32,
}

pub(super) struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    globals_layout: wgpu::BindGroupLayout,
    pub(super) pane_layout: wgpu::BindGroupLayout,
    globals_buffer: wgpu::Buffer,
    globals: Globals,
    sampler: wgpu::Sampler,
    /// Se rehace cuando un atlas cambia de textura (creció).
    bind_group: Option<wgpu::BindGroup>,
}

impl Pipeline {
    pub(super) fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        dithering: bool,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("orion_grilla"),
            source: wgpu::ShaderSource::Wgsl(include_str!("grid.wgsl").into()),
        });
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let uniform = |visibility| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("orion_grilla_globales"),
            entries: &[
                uniform(wgpu::ShaderStages::VERTEX_FRAGMENT),
                texture(1),
                texture(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pane_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("orion_grilla_panel"),
            entries: &[uniform(wgpu::ShaderStages::VERTEX)],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("orion_grilla"),
            bind_group_layouts: &[Some(&globals_layout), Some(&pane_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("orion_grilla"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4, 1 => Float32x4, 2 => Uint32, 3 => Uint32
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(if target_format.is_srgb() {
                    "fs_main_linear_framebuffer"
                } else {
                    "fs_main_gamma_framebuffer"
                }),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::OneMinusDstAlpha,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let globals = Globals {
            screen: [1.0, 1.0],
            dithering: u32::from(dithering),
            _pad: 0,
        };
        let globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("orion_grilla_globales"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("orion_grilla_atlas"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline,
            globals_layout,
            pane_layout,
            globals_buffer,
            globals: Globals {
                screen: [0.0, 0.0],
                ..globals
            },
            sampler,
            bind_group: None,
        }
    }

    /// Escribe el tamaño del destino si cambió. Devuelve los bytes subidos.
    pub(super) fn set_screen(&mut self, queue: &wgpu::Queue, size_px: [u32; 2]) -> usize {
        let screen = [size_px[0] as f32, size_px[1] as f32];
        if self.globals.screen == screen {
            return 0;
        }
        self.globals.screen = screen;
        queue.write_buffer(&self.globals_buffer, 0, bytemuck::bytes_of(&self.globals));
        std::mem::size_of::<Globals>()
    }

    /// Rehace el bind group compartido (los atlas cambiaron de textura).
    pub(super) fn bind_atlases(
        &mut self,
        device: &wgpu::Device,
        mask: &wgpu::TextureView,
        color: &wgpu::TextureView,
    ) {
        self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("orion_grilla_globales"),
            layout: &self.globals_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.globals_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(mask),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(color),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        }));
    }

    pub(super) fn has_atlases(&self) -> bool {
        self.bind_group.is_some()
    }

    /// Deja listo el pase para dibujar instancias: pipeline y bind group compartido.
    /// false si todavía no hay atlas (no se preparó nada).
    pub(super) fn bind(&self, pass: &mut wgpu::RenderPass<'static>) -> bool {
        let Some(bind_group) = &self.bind_group else {
            return false;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        true
    }
}
