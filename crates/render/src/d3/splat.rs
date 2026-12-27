//! Relightable PBR 2D/3D Gaussian Splatting (`.lsplat`) cache, 22-bit radix depth sorter,
//! and wgpu shadow + HDR PBR pipelines.

use super::model_and_normal;
use super::pipelines::Renderer3d;
use super::skin::{SKIN_STRIDE, SkinUniform3d, build_skin_uniform};
use crate::gpu::Gpu;
use game::d3::{SplatCloudId, SplatRenderMode};
use render_core::frame3d::{BoneMat3x4, Frame3d, SplatInstance3d};
use render_core::palette::srgb_to_linear;
use std::collections::HashMap;
use std::mem::size_of;
use std::num::NonZeroU64;
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupEntry as Bge, BindGroupLayout, Buffer, BufferUsages as Usages,
    PipelineLayoutDescriptor, ShaderStages as Stages, TextureFormat,
};

pub const SPLAT_WGSL: &str = include_str!("splat.wgsl");
pub const SPLAT_SHADOW_WGSL: &str = include_str!("splat_shadow.wgsl");
pub const LSPLAT_MAGIC: &[u8; 4] = b"LSPL";
pub const LSPLAT_HEADER_BYTES: usize = 24;
pub const SPLAT_DRAW_STRIDE: u64 = 256;

const RADIX_BITS: usize = 11;
const RADIX_SIZE: usize = 1 << RADIX_BITS;
const RADIX_MASK: u32 = (RADIX_SIZE as u32) - 1;
const MAX_KEY: u32 = (1 << (RADIX_BITS * 2)) - 1;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuSplat3d {
    pub pos_soft: [f32; 4],
    pub scale_em: [f32; 4],
    pub rot: [f32; 4],
    pub pbr_skin: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SplatDrawUniform3d {
    pub model: [[f32; 4]; 4],
    pub normal_cols: [[f32; 4]; 3],
    pub tint: [f32; 4],
    pub params: [f32; 4],
    pub _pad: [[f32; 4]; 7],
}

#[derive(Clone, Debug)]
pub struct ParsedSplatCloud {
    pub splats: Vec<GpuSplat3d>,
    pub bone_count: u32,
    pub bound_radius: f32,
}

/// Parses a little-endian `.lsplat` v1 binary blob cleanly with `#![forbid(unsafe_code)]`.
pub fn parse_lsplat(bytes: &[u8]) -> Option<ParsedSplatCloud> {
    if bytes.len() < LSPLAT_HEADER_BYTES || &bytes[0..4] != LSPLAT_MAGIC {
        return None;
    }
    let rd_u32 = |off: usize| -> u32 {
        u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
    };
    let rd_f32 = |off: usize| -> f32 { f32::from_bits(rd_u32(off)) };

    let version = rd_u32(4);
    if version != 1 {
        return None;
    }
    let count = rd_u32(8) as usize;
    let bone_count = rd_u32(12);
    let bound_radius = rd_f32(16).max(0.1);
    let expected = LSPLAT_HEADER_BYTES.checked_add(count.checked_mul(size_of::<GpuSplat3d>())?)?;
    if bytes.len() < expected {
        return None;
    }

    let mut splats = Vec::with_capacity(count);
    for i in 0..count {
        let base = LSPLAT_HEADER_BYTES + i * 64;
        splats.push(GpuSplat3d {
            pos_soft: [
                rd_f32(base),
                rd_f32(base + 4),
                rd_f32(base + 8),
                rd_f32(base + 12),
            ],
            scale_em: [
                rd_f32(base + 16),
                rd_f32(base + 20),
                rd_f32(base + 24),
                rd_f32(base + 28),
            ],
            rot: [
                rd_f32(base + 32),
                rd_f32(base + 36),
                rd_f32(base + 40),
                rd_f32(base + 44),
            ],
            pbr_skin: [
                rd_u32(base + 48),
                rd_u32(base + 52),
                rd_u32(base + 56),
                rd_u32(base + 60),
            ],
        });
    }

    Some(ParsedSplatCloud {
        splats,
        bone_count,
        bound_radius,
    })
}

/// Encodes a slice of `GpuSplat3d` records into `.lsplat` v1 bytes (used by tests & tools).
pub fn encode_lsplat(splats: &[GpuSplat3d], bone_count: u32, bound_radius: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity(LSPLAT_HEADER_BYTES + splats.len() * 64);
    out.extend_from_slice(LSPLAT_MAGIC);
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&(splats.len() as u32).to_le_bytes());
    out.extend_from_slice(&bone_count.to_le_bytes());
    out.extend_from_slice(&bound_radius.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for s in splats {
        out.extend_from_slice(bytemuck::bytes_of(s));
    }
    out
}

pub struct CachedSplatCloud {
    pub cpu_positions: Vec<[f32; 3]>,
    pub cpu_bones: Vec<[u8; 4]>,
    pub count: u32,
    pub bound_radius: f32,
    pub cloud_group: BindGroup,
    pub _storage_buf: Buffer,
}

#[derive(Clone, Copy)]
pub(in crate::d3) struct SplatJob {
    pub draw_slot: u32,
    pub skin_slot: u32,
    pub cloud_key: (usize, u16),
    pub index_offset: u32,
    pub instance_count: u32,
    pub cast_shadows: bool,
}

struct RadixScratch {
    depths: Vec<f32>,
    ids: Vec<u32>,
    keys_a: Vec<u32>,
    keys_b: Vec<u32>,
    vals_a: Vec<u32>,
    vals_b: Vec<u32>,
    counts: [u32; RADIX_SIZE],
}

impl RadixScratch {
    fn new() -> Self {
        Self {
            depths: Vec::new(),
            ids: Vec::new(),
            keys_a: Vec::new(),
            keys_b: Vec::new(),
            vals_a: Vec::new(),
            vals_b: Vec::new(),
            counts: [0; RADIX_SIZE],
        }
    }

    fn sort_cloud(
        &mut self,
        cached: &CachedSplatCloud,
        model: &[[f32; 4]; 4],
        skin: Option<&[BoneMat3x4]>,
        view_z_axis: [f32; 3],
        out_indices: &mut Vec<u32>,
    ) -> u32 {
        let total = cached.count as usize;
        if total == 0 {
            return 0;
        }
        self.depths.clear();
        self.ids.clear();
        self.depths.reserve(total);
        self.ids.reserve(total);

        let [vz0, vz1, vz2] = view_z_axis;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;

        // Pre-multiply view_z_axis with model columns for fast depth projection:
        // viewZ = dot(view_z_axis, model * [obj, 1])
        let mz0 = vz0 * model[0][0] + vz1 * model[0][1] + vz2 * model[0][2];
        let mz1 = vz0 * model[1][0] + vz1 * model[1][1] + vz2 * model[1][2];
        let mz2 = vz0 * model[2][0] + vz1 * model[2][1] + vz2 * model[2][2];
        let mz3 = vz0 * model[3][0] + vz1 * model[3][1] + vz2 * model[3][2];

        if let Some(pal) = skin {
            let pal_len = pal.len();
            for i in 0..total {
                let p = cached.cpu_positions[i];
                let b = cached.cpu_bones[i];
                let b0 = (b[0] as usize).min(pal_len.saturating_sub(1));
                let w0 = f32::from(b[2]);
                let w1 = f32::from(b[3]);
                let (ox, oy, oz) = if w1 <= 1.0 || pal_len == 0 {
                    let m = &pal[b0];
                    (
                        m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
                        m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
                        m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
                    )
                } else {
                    let b1 = (b[1] as usize).min(pal_len.saturating_sub(1));
                    let inv = 1.0 / (w0 + w1);
                    let f0 = w0 * inv;
                    let f1 = w1 * inv;
                    let m0 = &pal[b0];
                    let m1 = &pal[b1];
                    (
                        (m0[0][0] * p[0] + m0[0][1] * p[1] + m0[0][2] * p[2] + m0[0][3]) * f0
                            + (m1[0][0] * p[0] + m1[0][1] * p[1] + m1[0][2] * p[2] + m1[0][3]) * f1,
                        (m0[1][0] * p[0] + m0[1][1] * p[1] + m0[1][2] * p[2] + m0[1][3]) * f0
                            + (m1[1][0] * p[0] + m1[1][1] * p[1] + m1[1][2] * p[2] + m1[1][3]) * f1,
                        (m0[2][0] * p[0] + m0[2][1] * p[1] + m0[2][2] * p[2] + m0[2][3]) * f0
                            + (m1[2][0] * p[0] + m1[2][1] * p[1] + m1[2][2] * p[2] + m1[2][3]) * f1,
                    )
                };
                let z = mz0 * ox + mz1 * oy + mz2 * oz + mz3;
                if z > -0.06 {
                    continue;
                }
                if z < min_z {
                    min_z = z;
                }
                if z > max_z {
                    max_z = z;
                }
                self.depths.push(z);
                self.ids.push(i as u32);
            }
        } else {
            for (i, p) in cached.cpu_positions.iter().enumerate() {
                let z = mz0 * p[0] + mz1 * p[1] + mz2 * p[2] + mz3;
                if z > -0.06 {
                    continue;
                }
                if z < min_z {
                    min_z = z;
                }
                if z > max_z {
                    max_z = z;
                }
                self.depths.push(z);
                self.ids.push(i as u32);
            }
        }

        let n = self.ids.len();
        if n == 0 {
            return 0;
        }

        self.keys_a.resize(n, 0);
        self.keys_b.resize(n, 0);
        self.vals_a.resize(n, 0);
        self.vals_b.resize(n, 0);

        let span = max_z - min_z;
        let inv_span = if span > 1e-6 {
            MAX_KEY as f32 / span
        } else {
            0.0
        };
        for i in 0..n {
            let k = ((self.depths[i] - min_z) * inv_span)
                .floor()
                .clamp(0.0, MAX_KEY as f32) as u32;
            self.keys_a[i] = k;
            self.vals_a[i] = self.ids[i];
        }

        // Pass 1: lower 11 bits
        self.counts.fill(0);
        for &k in &self.keys_a[..n] {
            self.counts[(k & RADIX_MASK) as usize] += 1;
        }
        let mut sum = 0u32;
        for c in &mut self.counts {
            let v = *c;
            *c = sum;
            sum += v;
        }
        for i in 0..n {
            let k = self.keys_a[i];
            let slot = (k & RADIX_MASK) as usize;
            let dst = self.counts[slot] as usize;
            self.counts[slot] += 1;
            self.keys_b[dst] = k;
            self.vals_b[dst] = self.vals_a[i];
        }

        // Pass 2: upper 11 bits -> write directly into out_indices
        self.counts.fill(0);
        for &k in &self.keys_b[..n] {
            self.counts[((k >> RADIX_BITS) & RADIX_MASK) as usize] += 1;
        }
        sum = 0;
        for c in &mut self.counts {
            let v = *c;
            *c = sum;
            sum += v;
        }
        let base_out = out_indices.len();
        out_indices.resize(base_out + n, 0);
        for i in 0..n {
            let slot = ((self.keys_b[i] >> RADIX_BITS) & RADIX_MASK) as usize;
            let dst = self.counts[slot] as usize;
            self.counts[slot] += 1;
            out_indices[base_out + dst] = self.vals_b[i];
        }

        n as u32
    }
}

pub struct SplatPipelines {
    draw_layout: BindGroupLayout,
    cloud_layout: BindGroupLayout,
    draw_buf: Buffer,
    draw_cap: usize,
    skin_buf: Buffer,
    skin_cap: usize,
    draw_group: BindGroup,
    index_buf: Buffer,
    index_cap: usize,
    main_pipe: wgpu::RenderPipeline,
    shadow_pipe: wgpu::RenderPipeline,
    cache: HashMap<(usize, u16), CachedSplatCloud>,
    sorter: RadixScratch,
    sorted_indices: Vec<u32>,
    draw_scratch: Vec<SplatDrawUniform3d>,
    skin_scratch: Vec<SkinUniform3d>,
}

const SPLAT_INST_ATTRS: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Uint32];

fn make_splat_draw_group(
    dev: &wgpu::Device,
    layout: &BindGroupLayout,
    draw_buf: &Buffer,
    skin_buf: &Buffer,
) -> BindGroup {
    let bind = |buffer, size| {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer,
            offset: 0,
            size: NonZeroU64::new(size),
        })
    };
    dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("d3_splat_draw_bg"),
        layout,
        entries: &[
            Bge {
                binding: 0,
                resource: bind(draw_buf, SPLAT_DRAW_STRIDE),
            },
            Bge {
                binding: 1,
                resource: bind(skin_buf, SKIN_STRIDE),
            },
        ],
    })
}

impl SplatPipelines {
    pub fn new(r: &Renderer3d, gpu: &Gpu) -> Self {
        let dev = &gpu.device;
        let vf = Stages::VERTEX_FRAGMENT;

        let draw_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("d3_splat_draw_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: vf,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: Stages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let cloud_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("d3_splat_cloud_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: Stages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let draw_cap = 32;
        let skin_cap = 16;
        let index_cap = 65_536;

        let draw_buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("d3_splat_draws"),
            size: draw_cap as u64 * SPLAT_DRAW_STRIDE,
            usage: Usages::UNIFORM | Usages::COPY_DST,
            mapped_at_creation: false,
        });
        let skin_buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("d3_splat_skins"),
            size: skin_cap as u64 * SKIN_STRIDE,
            usage: Usages::UNIFORM | Usages::COPY_DST,
            mapped_at_creation: false,
        });
        let index_buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("d3_splat_sorted_indices"),
            size: (index_cap * size_of::<u32>()) as u64,
            usage: Usages::VERTEX | Usages::COPY_DST,
            mapped_at_creation: false,
        });

        let draw_group = make_splat_draw_group(dev, &draw_layout, &draw_buf, &skin_buf);

        let main_shader = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_splat_wgsl"),
            source: wgpu::ShaderSource::Wgsl(SPLAT_WGSL.into()),
        });
        let shadow_shader = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_splat_shadow_wgsl"),
            source: wgpu::ShaderSource::Wgsl(SPLAT_SHADOW_WGSL.into()),
        });

        let inst_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<u32>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &SPLAT_INST_ATTRS,
        };

        let main_pl = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("d3_splat_pl"),
            bind_group_layouts: &[
                Some(&r.frame_layout),
                Some(&draw_layout),
                Some(&r.shadow_layout),
                Some(&cloud_layout),
            ],
            immediate_size: 0,
        });

        let main_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("d3_splat_pipe"),
            layout: Some(&main_pl),
            vertex: wgpu::VertexState {
                module: &main_shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(inst_layout.clone())],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: TextureFormat::Depth24Plus,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &main_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: r.hdr_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        let shadow_pl = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("d3_splat_shadow_pl"),
            bind_group_layouts: &[
                Some(&r.frame_layout),
                Some(&draw_layout),
                Some(&cloud_layout),
            ],
            immediate_size: 0,
        });

        let shadow_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("d3_splat_shadow_pipe"),
            layout: Some(&shadow_pl),
            vertex: wgpu::VertexState {
                module: &shadow_shader,
                entry_point: Some("vs_shadow"),
                buffers: &[Some(inst_layout)],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: TextureFormat::Depth24Plus,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.0,
                    clamp: 0.0,
                },
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shadow_shader,
                entry_point: Some("fs_shadow"),
                targets: &[],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        Self {
            draw_layout,
            cloud_layout,
            draw_buf,
            draw_cap,
            skin_buf,
            skin_cap,
            draw_group,
            index_buf,
            index_cap,
            main_pipe,
            shadow_pipe,
            cache: HashMap::new(),
            sorter: RadixScratch::new(),
            sorted_indices: Vec::new(),
            draw_scratch: Vec::new(),
            skin_scratch: Vec::new(),
        }
    }

    fn ensure_cloud(&mut self, gpu: &Gpu, id: SplatCloudId) -> Option<(usize, u16)> {
        let key = (id.pack as *const _ as usize, id.index);
        if self.cache.contains_key(&key) {
            return Some(key);
        }
        let blob = *id.pack.blobs.get(usize::from(id.index))?;
        let parsed = parse_lsplat(blob)?;
        if parsed.splats.is_empty() {
            return None;
        }

        let cpu_positions = parsed
            .splats
            .iter()
            .map(|s| [s.pos_soft[0], s.pos_soft[1], s.pos_soft[2]])
            .collect();
        let cpu_bones = parsed
            .splats
            .iter()
            .map(|s| s.pbr_skin[2].to_le_bytes())
            .collect();

        let storage_buf = gpu.device.create_buffer_init(&BufferInitDescriptor {
            label: Some("d3_splat_cloud_buf"),
            contents: bytemuck::cast_slice(&parsed.splats),
            usage: Usages::STORAGE,
        });
        let cloud_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("d3_splat_cloud_bg"),
            layout: &self.cloud_layout,
            entries: &[Bge {
                binding: 0,
                resource: storage_buf.as_entire_binding(),
            }],
        });

        self.cache.insert(
            key,
            CachedSplatCloud {
                cpu_positions,
                cpu_bones,
                count: parsed.splats.len() as u32,
                bound_radius: parsed.bound_radius,
                cloud_group,
                _storage_buf: storage_buf,
            },
        );
        Some(key)
    }

    fn ensure_buffers(&mut self, gpu: &Gpu, draws: usize, skins: usize, indices: usize) {
        let mut rebuild_bg = false;
        if draws > self.draw_cap {
            self.draw_cap = draws.next_power_of_two();
            self.draw_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("d3_splat_draws"),
                size: self.draw_cap as u64 * SPLAT_DRAW_STRIDE,
                usage: Usages::UNIFORM | Usages::COPY_DST,
                mapped_at_creation: false,
            });
            rebuild_bg = true;
        }
        if skins > self.skin_cap {
            self.skin_cap = skins.next_power_of_two();
            self.skin_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("d3_splat_skins"),
                size: self.skin_cap as u64 * SKIN_STRIDE,
                usage: Usages::UNIFORM | Usages::COPY_DST,
                mapped_at_creation: false,
            });
            rebuild_bg = true;
        }
        if rebuild_bg {
            self.draw_group = make_splat_draw_group(
                &gpu.device,
                &self.draw_layout,
                &self.draw_buf,
                &self.skin_buf,
            );
        }
        if indices > self.index_cap {
            self.index_cap = indices.next_power_of_two();
            self.index_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("d3_splat_sorted_indices"),
                size: (self.index_cap * size_of::<u32>()) as u64,
                usage: Usages::VERTEX | Usages::COPY_DST,
                mapped_at_creation: false,
            });
        }
    }

    pub(in crate::d3) fn prepare(
        &mut self,
        gpu: &Gpu,
        f3d: &Frame3d,
        shadow_bounds: &mut Vec<([f32; 3], f32)>,
    ) -> Vec<SplatJob> {
        self.sorted_indices.clear();
        self.draw_scratch.clear();
        self.skin_scratch.clear();
        // Slot 0 is always identity skin palette for rigid splat clouds
        self.skin_scratch.push(SkinUniform3d::default());

        // View-space Z axis is column 2 of camera_rot (world forward is -view_z_axis)
        let view_z_axis = [
            f3d.camera_rot[2][0],
            f3d.camera_rot[2][1],
            f3d.camera_rot[2][2],
        ];
        let mut jobs = Vec::with_capacity(f3d.splats.len());

        for inst in &f3d.splats {
            let Some(cloud_key) = self.ensure_cloud(gpu, inst.cloud) else {
                continue;
            };
            let (model, normal_cols) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
            let skin_pal = inst
                .palette_index
                .and_then(|pi| f3d.skin_palettes.get(pi as usize))
                .map(|v| v.as_slice());

            let skin_slot = if let Some(pal) = skin_pal {
                let slot = self.skin_scratch.len() as u32;
                self.skin_scratch.push(build_skin_uniform(pal, &[]));
                slot
            } else {
                0
            };

            let index_offset = self.sorted_indices.len() as u32;
            let cached = &self.cache[&cloud_key];
            if inst.cast_shadows {
                let max_sc = inst.scale[0]
                    .abs()
                    .max(inst.scale[1].abs())
                    .max(inst.scale[2].abs());
                shadow_bounds.push((inst.cam_rel_pos, cached.bound_radius * max_sc));
            }

            let visible = self.sorter.sort_cloud(
                cached,
                &model,
                skin_pal,
                view_z_axis,
                &mut self.sorted_indices,
            );
            if visible == 0 {
                continue;
            }

            let rgba = inst.tint.rgba();
            let tint = [
                srgb_to_linear(rgba.r),
                srgb_to_linear(rgba.g),
                srgb_to_linear(rgba.b),
                f32::from(rgba.a) / 255.0,
            ];
            let mode_f = match inst.mode {
                SplatRenderMode::Pbr => 0.0,
                SplatRenderMode::Unlit => 1.0,
                SplatRenderMode::PointCenters => 2.0,
            };

            let draw_slot = self.draw_scratch.len() as u32;
            self.draw_scratch.push(SplatDrawUniform3d {
                model,
                normal_cols,
                tint,
                params: [
                    inst.scale_mul,
                    inst.softness_mul,
                    mode_f,
                    f32::from(skin_pal.is_some()),
                ],
                _pad: [[0.0; 4]; 7],
            });

            jobs.push(SplatJob {
                draw_slot,
                skin_slot,
                cloud_key,
                index_offset,
                instance_count: visible,
                cast_shadows: inst.cast_shadows,
            });
        }

        if jobs.is_empty() {
            return jobs;
        }

        self.ensure_buffers(
            gpu,
            self.draw_scratch.len(),
            self.skin_scratch.len(),
            self.sorted_indices.len(),
        );
        gpu.queue
            .write_buffer(&self.draw_buf, 0, bytemuck::cast_slice(&self.draw_scratch));
        gpu.queue
            .write_buffer(&self.skin_buf, 0, bytemuck::cast_slice(&self.skin_scratch));
        gpu.queue.write_buffer(
            &self.index_buf,
            0,
            bytemuck::cast_slice(&self.sorted_indices),
        );

        jobs
    }

    pub(in crate::d3) fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>, jobs: &[SplatJob]) {
        if jobs.is_empty() {
            return;
        }
        pass.set_pipeline(&self.shadow_pipe);
        pass.set_vertex_buffer(0, self.index_buf.slice(..));
        for job in jobs {
            if !job.cast_shadows {
                continue;
            }
            let cached = &self.cache[&job.cloud_key];
            pass.set_bind_group(
                1,
                &self.draw_group,
                &[
                    job.draw_slot * SPLAT_DRAW_STRIDE as u32,
                    job.skin_slot * SKIN_STRIDE as u32,
                ],
            );
            pass.set_bind_group(2, &cached.cloud_group, &[]);
            pass.draw(
                0..6,
                job.index_offset..(job.index_offset + job.instance_count),
            );
        }
    }

    pub(in crate::d3) fn draw_main(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        shadow_group: &BindGroup,
        jobs: &[SplatJob],
    ) {
        if jobs.is_empty() {
            return;
        }
        pass.set_pipeline(&self.main_pipe);
        pass.set_bind_group(2, shadow_group, &[]);
        pass.set_vertex_buffer(0, self.index_buf.slice(..));
        for job in jobs {
            let cached = &self.cache[&job.cloud_key];
            pass.set_bind_group(
                1,
                &self.draw_group,
                &[
                    job.draw_slot * SPLAT_DRAW_STRIDE as u32,
                    job.skin_slot * SKIN_STRIDE as u32,
                ],
            );
            pass.set_bind_group(3, &cached.cloud_group, &[]);
            pass.draw(
                0..6,
                job.index_offset..(job.index_offset + job.instance_count),
            );
        }
    }
}

/// Ensures `splat_pipes` is lazily initialized on `Renderer3d` only when a frame draws splats.
pub(in crate::d3) fn prepare_splats(
    r: &mut Renderer3d,
    gpu: &Gpu,
    f3d: &Frame3d,
    shadow_bounds: &mut Vec<([f32; 3], f32)>,
) -> Vec<SplatJob> {
    if f3d.splats.is_empty() {
        return Vec::new();
    }
    if r.splat_pipes.is_none() {
        r.splat_pipes = Some(SplatPipelines::new(r, gpu));
    }
    r.splat_pipes
        .as_mut()
        .expect("just initialized")
        .prepare(gpu, f3d, shadow_bounds)
}

#[allow(dead_code)]
fn _assert_splat_instance_copy(_: SplatInstance3d) {}
