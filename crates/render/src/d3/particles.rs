//! Clouds of particles: one instanced draw each, among the see-through items.

use super::BlendDraw;
use super::lit::{Of, derive};
use super::pipelines::{DRAW_STRIDE, DrawUniform3d, Renderer3d};
use super::sight::Sight;
use crate::atlas::Page;
use crate::gpu::Gpu;
use bytemuck::Zeroable;
use fixed::mix32;
use game::d3::{DrawItem3d, DrawList3d, ParticleBlend3d};
use render_core::frame3d::Frame3d;
use render_core::particles3d::{FLAMES, PUFFS, ParticleInstance3d, SHAPE_SIZE};
use render_core::view3d::Box3;
use wgpu::vertex_attr_array;

pub const PARTICLES_3D_WGSL: &str = include_str!("particles.wgsl");
const ATTRIBUTES: [wgpu::VertexAttribute; 5] =
    vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Unorm8x4, 3 => Uint16x4, 4 => Uint32];
const INSTANCE: u64 = size_of::<ParticleInstance3d>() as u64;

/// One cloud to draw: its uniform, its instances, and its atlas unless it has a built-in shape.
#[derive(Clone, Copy)]
pub(super) struct ParticleJob {
    draw: u32,
    first: u32,
    pub(super) count: u32,
    atlas: Option<usize>,
}

pub(super) struct ParticlePipes {
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    pipeline: wgpu::RenderPipeline,
    /// For the diagnostic passes, made when one is first drawn.
    diagnostic: Option<wgpu::RenderPipeline>,
    shapes: wgpu::BindGroup,
    buffer: wgpu::Buffer,
    /// Kept from frame to frame, so that a steady effect allocates nothing.
    instances: Vec<ParticleInstance3d>,
}

fn instance_buffer(gpu: &Gpu, count: usize) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("d3_particles"),
        size: count as u64 * INSTANCE,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// A tongue of flame, `h` of the way from its foot to its tip and `x` from -1 to 1 across: round below, bent and thin
/// above, and redder towards its edge.
fn flame(n: u32, h: f32, x: f32) -> [u8; 4] {
    let phase = n as f32 * 1.7;
    let bend = 0.3 * h * (h * 4.5 + phase).sin();
    let foot = ((0.25 - h) / 0.25).max(0.0);
    let tip = ((h - 0.25) / 0.75).max(0.0);
    let ragged = 1.0 + 0.16 * (h * 17.0 + phase * 2.0 + x.signum()).sin();
    let half = 0.66 * (1.0 - foot * foot).max(0.0).sqrt() * (1.0 - tip).powf(0.9) * ragged;
    let inside = (1.0 - (x - bend).abs() / half.max(1e-3)).clamp(0.0, 1.0);
    let soft = inside * inside * (3.0 - 2.0 * inside);
    let alpha = soft * (1.0 - tip * tip);
    [1.0, 0.45 + 0.55 * soft, 0.25 + 0.75 * soft * soft, alpha].map(|v| (v * 255.0).round() as u8)
}

/// The built-in shapes, one to a page: white or shaded a little, with the shape in the alpha.
fn shape_pages() -> Vec<Page> {
    let side = usize::from(SHAPE_SIZE);
    let page = |n: u32| {
        let blob = |i: u32| {
            let pick = |salt: u32| (mix32(n * 977 + i * 31 + salt) >> 16) as f32 / 65_536.0;
            let (turn, out) = (pick(1) * std::f32::consts::TAU, pick(2).sqrt() * 0.5);
            [turn.cos() * out, turn.sin() * out, 0.24 + 0.2 * pick(3)]
        };
        let blobs: Vec<[f32; 3]> = (0..14).map(blob).collect();
        let texel = |i: usize| {
            let at = |v: usize| (v as f32 + 0.5) / side as f32 * 2.0 - 1.0;
            let (x, y) = (at(i % side), at(i / side));
            if n > PUFFS {
                return flame(n - PUFFS, 0.5 - y * 0.5, x);
            }
            let edge = (1.0 - x * x - y * y).max(0.0);
            if n == 0 {
                return [255, 255, 255, (edge * edge * 255.0).round() as u8];
            }
            let near = |b: &[f32; 3]| {
                let away = ((x - b[0]).powi(2) + (y - b[1]).powi(2)) / (b[2] * b[2]);
                (1.0 - away).max(0.0).powi(2)
            };
            let thick = 1.0 - (-1.3 * blobs.iter().map(near).sum::<f32>()).exp();
            let shade = (205.0 + 50.0 * thick) as u8;
            let alpha = thick * edge.sqrt().min(1.0) * 255.0;
            [shade, shade, shade, alpha.round() as u8]
        };
        let size = [u32::from(SHAPE_SIZE); 2];
        let rgba = (0..side * side).flat_map(texel).collect();
        Page { size, rgba }
    };
    (0..=PUFFS + FLAMES).map(page).collect()
}

/// Draws particles into a picture of format `hdr`, or as solid shapes for the diagnostic passes when there is none.
fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    hdr: Option<wgpu::TextureFormat>,
) -> wgpu::RenderPipeline {
    let (vertex, fragment) = match hdr {
        Some(_) => ("vs_main", "fs_main"),
        None => ("vs_aov", "fs_aov"),
    };
    let targets = [Some(wgpu::ColorTargetState {
        format: hdr.unwrap_or(wgpu::TextureFormat::Rgba8Unorm),
        blend: hdr.map(|_| wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    let buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: INSTANCE,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &ATTRIBUTES,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("d3_particles"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex),
            compilation_options: Default::default(),
            buffers: &buffers,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &targets,
        }),
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth24Plus,
            depth_write_enabled: Some(hdr.is_none()),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// The shader with this source, and the layout of its pipelines with this layout for the camera and lights.
fn shader_and_layout(
    r: &Renderer3d,
    gpu: &Gpu,
    source: String,
    frame: &wgpu::BindGroupLayout,
) -> (wgpu::ShaderModule, wgpu::PipelineLayout) {
    let device = &gpu.device;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("d3_particles"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("d3_particles"),
        bind_group_layouts: &[frame, &r.draw_layout, &r.atlas_layout].map(Some),
        immediate_size: 0,
    });
    (shader, layout)
}

/// The pipeline for scenes with more light.
pub(super) fn lit_pipeline(
    r: &Renderer3d,
    gpu: &Gpu,
    frame: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let source = derive(Of::Particles, PARTICLES_3D_WGSL);
    let (shader, layout) = shader_and_layout(r, gpu, source, frame);
    pipeline(&gpu.device, &shader, &layout, Some(r.hdr_format))
}

impl ParticlePipes {
    fn new(r: &Renderer3d, gpu: &Gpu) -> ParticlePipes {
        let device = &gpu.device;
        let source = PARTICLES_3D_WGSL.to_owned();
        let (shader, layout) = shader_and_layout(r, gpu, source, &r.frame_layout);
        let pipeline = pipeline(device, &shader, &layout, Some(r.hdr_format));
        let view = crate::atlas::upload_pages(gpu, Some(shape_pages()), None);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("d3_particles"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let shapes = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("d3_particles"),
            layout: &r.atlas_layout,
            entries: &[
                entry(0, wgpu::BindingResource::TextureView(&view)),
                entry(1, wgpu::BindingResource::Sampler(&sampler)),
            ],
        });
        ParticlePipes {
            shader,
            layout,
            pipeline,
            diagnostic: None,
            shapes,
            buffer: instance_buffer(gpu, 1024),
            instances: Vec::new(),
        }
    }
}

/// The matrix that changes nothing: particles have their places relative to the camera.
const STILL: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// Around particles however they are turned and stretched.
fn instances_box(particles: &[ParticleInstance3d]) -> Box3 {
    let places = particles.iter().map(|p| [0, 1, 2].map(|k| p.place[k]));
    let room = particles.iter().map(|p| {
        let half = p.place[3];
        let tall = half * f32::from(p.rect[3]) / f32::from(p.rect[2].max(1));
        let along = p.axis[0].hypot(p.axis[1]).hypot(p.axis[2]) + half;
        half.hypot(tall.max(along))
    });
    let room = room.fold(0.0, f32::max);
    Box3::around(places).map_or(Box3::EVERYWHERE, |b| b.grown([room; 3]))
}

impl Renderer3d {
    /// Uploads the particles of `f3d`, and adds a uniform and a see-through draw for each cloud.
    pub(super) fn pack_particles(
        &mut self,
        gpu: &Gpu,
        lists: [&DrawList3d; 2],
        f3d: &Frame3d,
        sight: &mut Sight,
        (draws, blend_draws): (&mut Vec<DrawUniform3d>, &mut Vec<(f32, BlendDraw)>),
    ) {
        if f3d.particles.is_empty() {
            return;
        }
        let pipes = self.particle_pipes.take();
        let mut pipes = pipes.unwrap_or_else(|| ParticlePipes::new(self, gpu));
        pipes.instances.clear();
        let [x, y, z, _] = f3d.camera_rot[2];
        let perspective = f32::from(u8::from(f3d.camera_view_proj[3][3] <= 0.5));
        let keep = super::detail::detail_cost(self.detail).particles as f32 / 100.0;
        for batch in &f3d.particles {
            let DrawItem3d::Particles { cloud } = &lists[1].items()[batch.item_index as usize].2
            else {
                continue;
            };
            let first = pipes.instances.len() as u32;
            let gain = batch.instances(lists, [x, y, z], keep, &mut pipes.instances);
            let count = pipes.instances.len() as u32 - first;
            if count == 0 {
                continue;
            }
            let (atlas, size) = match cloud.sprite {
                Some(sprite) => {
                    let atlas = sprite.atlas();
                    let size = self.ensure_atlas(gpu, atlas);
                    (Some(std::ptr::from_ref(atlas) as usize), size)
                }
                None => (None, [u32::from(SHAPE_SIZE); 2]),
            };
            let place = instances_box(&pipes.instances[first as usize..]).placed(&STILL);
            if !sight.shows(&place, false).seen {
                pipes.instances.truncate(first as usize);
                sight.hidden.push(batch.cam_space_z);
                continue;
            }
            let mut uniform = DrawUniform3d::zeroed();
            let flag = |on: bool| f32::from(u8::from(on));
            let [height, soft] = batch.floor.unwrap_or([0.0, 1.0]);
            // In the order of `CloudUniform` in the shader.
            uniform.model[0] = [size[0] as f32, size[1] as f32, perspective, 0.0];
            uniform.model[1] = [
                gain * cloud.glow.0 as f32 / 65_536.0,
                flag(cloud.blend == ParticleBlend3d::Add),
                flag(cloud.lit),
                0.0,
            ];
            uniform.model[2] = [height, soft, flag(batch.floor.is_some()), 0.0];
            let part = |shift: u32| ((batch.item_index >> shift) & 255) as f32 / 255.0;
            uniform.model[3] = [part(0), part(8), part(16), 1.0];
            let job = ParticleJob {
                draw: draws.len() as u32,
                first,
                count,
                atlas,
            };
            draws.push(uniform);
            blend_draws.push((batch.cam_space_z, BlendDraw::Particles(job)));
        }
        if pipes.instances.len() as u64 * INSTANCE > pipes.buffer.size() {
            pipes.buffer = instance_buffer(gpu, pipes.instances.len().next_power_of_two());
        }
        let bytes = bytemuck::cast_slice(&pipes.instances);
        gpu.queue.write_buffer(&pipes.buffer, 0, bytes);
        self.particle_pipes = Some(pipes);
    }

    /// Makes the pipeline for the diagnostic passes, once there are particles.
    pub(super) fn ensure_particle_diagnostic(&mut self, gpu: &Gpu) {
        if let Some(p) = &mut self.particle_pipes
            && p.diagnostic.is_none()
        {
            p.diagnostic = Some(pipeline(&gpu.device, &p.shader, &p.layout, None));
        }
    }

    /// Draws one cloud, for a diagnostic pass or for the picture.
    pub(super) fn draw_particles(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        job: ParticleJob,
        diagnostic: bool,
    ) {
        let Some(pipes) = &self.particle_pipes else {
            return;
        };
        let shapes = job.atlas.map_or(&pipes.shapes, |key| &self.atlases[&key].0);
        let first = u64::from(job.first) * INSTANCE;
        let solid = pipes.diagnostic.as_ref().filter(|_| diagnostic);
        let picture = self.lit_particles().unwrap_or(&pipes.pipeline);
        pass.set_pipeline(solid.unwrap_or(picture));
        pass.set_bind_group(1, &self.draw_group, &[job.draw * DRAW_STRIDE as u32]);
        pass.set_bind_group(2, shapes, &[]);
        // Sliced rather than drawn from a first instance, which WebGL2 does not have.
        pass.set_vertex_buffer(
            0,
            pipes
                .buffer
                .slice(first..first + u64::from(job.count) * INSTANCE),
        );
        pass.draw(0..6, 0..job.count);
    }
}
