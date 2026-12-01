//! The instanced sprite pipeline: one draw of six vertices per instance, sprites sampled from a texture array.

use crate::gpu::Gpu;
use crate::instance::SpriteInstance;
use crate::present::Camera;
use crate::readback::{Readback, RgbaImage};
use crate::sprites::{SPRITE_SIZE, generate_all_layers};
use wgpu::util::DeviceExt;

const INSTANCE_BYTES: u64 = std::mem::size_of::<SpriteInstance>() as u64;
const INITIAL_CAPACITY: u64 = 1024;
/// Offscreen render target format.
pub const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// Background colour, in linear space as wgpu expects for an sRGB target.
pub const CLEAR_COLOR: [f64; 4] = [0.05, 0.05, 0.08, 1.0];
/// A sprite is never drawn smaller than this many pixels per side, so distant enemies do not vanish.
const MIN_QUAD_PIXELS: f32 = 2.0;

pub struct SpriteRenderer {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    instances: wgpu::Buffer,
    capacity: u64,
    /// Pixel size of the target being drawn to; `render_offscreen` sets it and a window sets it on resize. `[0, 0]`
    /// (the default) turns the minimum quad size off.
    pub target_size: [u32; 2],
}

impl SpriteRenderer {
    pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat) -> SpriteRenderer {
        let device = &gpu.device;
        let layers = generate_all_layers();
        let texels: Vec<u8> = layers.iter().flatten().copied().collect();
        let texture = device.create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("sprites"),
                size: wgpu::Extent3d {
                    width: SPRITE_SIZE,
                    height: SPRITE_SIZE,
                    depth_or_array_layers: layers.len() as u32,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &texels,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: 16 + 16 * 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&uniforms, 16, bytemuck::cast_slice(&palette_linear()));
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: if binding == 0 {
                wgpu::ShaderStages::VERTEX_FRAGMENT
            } else {
                wgpu::ShaderStages::FRAGMENT
            },
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/sprite.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprites"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: INSTANCE_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32, 2 => Uint32],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(target_format.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        SpriteRenderer {
            pipeline,
            bind_group,
            uniforms,
            instances: instance_buffer(device, INITIAL_CAPACITY),
            capacity: INITIAL_CAPACITY,
            target_size: [0, 0],
        }
    }

    /// Records one clear and one instanced draw into `encoder`. Uploads through the queue, so submit the encoder after.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        camera: &Camera,
        instances: &[SpriteInstance],
        clear: [f64; 4],
    ) {
        if instances.len() as u64 > self.capacity {
            self.capacity = (instances.len() as u64).next_power_of_two();
            self.instances = instance_buffer(&gpu.device, self.capacity);
        }
        if !instances.is_empty() {
            gpu.queue
                .write_buffer(&self.instances, 0, bytemuck::cast_slice(instances));
        }
        let [hx, hy] = camera.half_extent_units;
        let [w, h] = self
            .target_size
            .map(|n| MIN_QUAD_PIXELS * f32::from(n > 0) / n.max(1) as f32);
        let uniform = [1.0 / hx, 1.0 / hy, w * hx, h * hy];
        gpu.queue
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniform));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sprites"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: clear[0],
                        g: clear[1],
                        b: clear[2],
                        a: clear[3],
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if !instances.is_empty() {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..6, 0..instances.len() as u32);
        }
    }
}

/// The 16 sRGB palette colours, in `game::Color` order (entry 0 is `Clear`, never drawn), as linear RGBA.
const PALETTE_SRGB: [[u8; 3]; 16] = [
    [0, 0, 0],
    [255, 255, 255],
    [140, 140, 150],
    [230, 60, 60],
    [245, 150, 50],
    [245, 220, 70],
    [70, 200, 90],
    [60, 210, 230],
    [70, 110, 235],
    [160, 90, 220],
    [240, 130, 190],
    [10, 10, 12],
    [42, 47, 58],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
];

/// The clear colour for a game's background: `CLEAR_COLOR` for `None`, else the palette entry in linear space.
pub fn clear_color(background: Option<game::Color>) -> [f64; 4] {
    match background {
        None => CLEAR_COLOR,
        Some(c) => palette_linear()[c as usize].map(f64::from),
    }
}

/// The sRGB value the renderer draws `color` with.
pub fn color_srgb(color: game::Color) -> [u8; 3] {
    PALETTE_SRGB[color as usize]
}

fn palette_linear() -> [[f32; 4]; 16] {
    let lin = |b: u8| {
        let s = f32::from(b) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    PALETTE_SRGB.map(|[r, g, b]| [lin(r), lin(g), lin(b), 1.0])
}

fn instance_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instances"),
        size: capacity * INSTANCE_BYTES,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Renders `instances` into a fresh `Rgba8UnormSrgb` texture of `size` and reads it back. The renderer must have been
/// created with `OFFSCREEN_FORMAT`.
pub fn render_offscreen(
    gpu: &Gpu,
    renderer: &mut SpriteRenderer,
    size: [u32; 2],
    camera: &Camera,
    instances: &[SpriteInstance],
) -> anyhow::Result<RgbaImage> {
    render_offscreen_clear(gpu, renderer, size, camera, instances, CLEAR_COLOR)
}

/// `render_offscreen` with a chosen clear colour (linear RGBA).
pub fn render_offscreen_clear(
    gpu: &Gpu,
    renderer: &mut SpriteRenderer,
    size: [u32; 2],
    camera: &Camera,
    instances: &[SpriteInstance],
    clear: [f64; 4],
) -> anyhow::Result<RgbaImage> {
    anyhow::ensure!(
        size[0] > 0 && size[1] > 0,
        "offscreen size must be non-zero"
    );
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    renderer.target_size = size;
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    renderer.draw(gpu, &mut encoder, &view, camera, instances, clear);
    let readback = Readback::new(gpu, size);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    readback.finish(gpu)
}
