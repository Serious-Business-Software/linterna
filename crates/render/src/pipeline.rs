//! The instanced sprite pipeline: one draw of six vertices per instance, sprites sampled from a texture array. A
//! frame's batches draw in order, world batches through the game's camera and screen batches through the fixed
//! virtual screen in a letterboxed viewport.

use crate::frame::{Batch, Frame, Pipe, letterbox, screen_camera};
use crate::gpu::Gpu;
use crate::instance::SpriteInstance;
use crate::present::Camera;
use crate::readback::{Readback, RgbaImage};
use crate::sprites::{SPRITE_SIZE, generate_all_layers};
use game::Space;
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
    shapes: wgpu::RenderPipeline,
    /// Camera and palette uniforms, world then screen.
    uniforms: [wgpu::Buffer; 2],
    shape_groups: [wgpu::BindGroup; 2],
    instances: wgpu::Buffer,
    capacity: u64,
    /// Pixel size of the target being drawn to; `render_offscreen` sets it and a window sets it on resize. `[0, 0]`
    /// (the default) turns the minimum quad size and the screen letterbox off.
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
        let uniforms = [0, 1].map(|_| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("camera"),
                size: 16 + 16 * 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.queue
                .write_buffer(&buffer, 16, bytemuck::cast_slice(&palette_linear()));
            buffer
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: if binding == 2 {
                wgpu::ShaderStages::FRAGMENT
            } else {
                wgpu::ShaderStages::VERTEX_FRAGMENT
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
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let shapes = make_pipeline(
            device,
            &pipeline_layout,
            &device.create_shader_module(wgpu::include_wgsl!("shaders/sprite.wgsl")),
            INSTANCE_BYTES,
            &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32, 2 => Uint32],
            target_format.into(),
        );
        let shape_groups = bind_groups(device, &layout, &uniforms, &view, &sampler);
        SpriteRenderer {
            shapes,
            uniforms,
            shape_groups,
            instances: instance_buffer(device, INITIAL_CAPACITY),
            capacity: INITIAL_CAPACITY,
            target_size: [0, 0],
        }
    }

    /// Records one clear and one instanced draw of shape instances into `encoder`. Uploads through the queue, so
    /// submit the encoder after.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        camera: &Camera,
        instances: &[SpriteInstance],
        clear: [f64; 4],
    ) {
        let frame = Frame::from_shapes(instances);
        self.draw_frame(gpu, encoder, target, camera, &frame, clear);
    }

    /// Records one clear and the frame's batches, in order, into `encoder`. Uploads through the queue, so submit the
    /// encoder after.
    pub fn draw_frame(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        camera: &Camera,
        frame: &Frame,
        clear: [f64; 4],
    ) {
        let instances = &frame.shapes;
        if instances.len() as u64 > self.capacity {
            self.capacity = (instances.len() as u64).next_power_of_two();
            self.instances = instance_buffer(&gpu.device, self.capacity);
        }
        if !instances.is_empty() {
            gpu.queue
                .write_buffer(&self.instances, 0, bytemuck::cast_slice(instances));
        }
        let size = self.target_size;
        let known = size[0] > 0 && size[1] > 0;
        let boxed = if known { letterbox(size) } else { [0; 4] };
        let screen = screen_camera();
        for (i, (cam, [w, h])) in [(camera, size), (&screen, [boxed[2], boxed[3]])]
            .into_iter()
            .enumerate()
        {
            let [hx, hy] = cam.half_extent_units;
            let [mx, my] = [w, h].map(|n| MIN_QUAD_PIXELS * f32::from(n > 0) / n.max(1) as f32);
            let uniform = [1.0 / hx, 1.0 / hy, mx * hx, my * hy];
            gpu.queue
                .write_buffer(&self.uniforms[i], 0, bytemuck::bytes_of(&uniform));
        }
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
        let mut in_screen = false;
        for Batch { space, pipe, range } in &frame.batches {
            let s = usize::from(*space == Space::Screen);
            if s == 1 && !in_screen && known {
                // Screen batches come last; a target too small for any letterbox shows none of them.
                if boxed[2] == 0 || boxed[3] == 0 {
                    break;
                }
                let [x, y, w, h] = boxed.map(|n| n as f32);
                pass.set_viewport(x, y, w, h, 0.0, 1.0);
                in_screen = true;
            }
            // Atlas sprites get their own pipeline in the next step.
            if *pipe == Pipe::Atlas {
                continue;
            }
            pass.set_pipeline(&self.shapes);
            pass.set_bind_group(0, &self.shape_groups[s], &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..6, range.clone());
        }
    }
}

fn bind_groups(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &[wgpu::Buffer; 2],
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> [wgpu::BindGroup; 2] {
    uniforms.each_ref().map(|u| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: u.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    })
}

fn make_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    stride: u64,
    attributes: &[wgpu::VertexAttribute],
    target: wgpu::ColorTargetState,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sprites"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: stride,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes,
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(target)],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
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
    let frame = Frame::from_shapes(instances);
    render_frame_offscreen(gpu, renderer, size, camera, &frame, clear)
}

/// Renders `frame` into a fresh `Rgba8UnormSrgb` texture of `size` and reads it back. The renderer must have been
/// created with `OFFSCREEN_FORMAT`.
pub fn render_frame_offscreen(
    gpu: &Gpu,
    renderer: &mut SpriteRenderer,
    size: [u32; 2],
    camera: &Camera,
    frame: &Frame,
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
    renderer.draw_frame(gpu, &mut encoder, &view, camera, frame, clear);
    let readback = Readback::new(gpu, size);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    readback.finish(gpu)
}
