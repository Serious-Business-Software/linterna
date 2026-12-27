//! Real-Time Signed Distance Field (SDF) Raymarching GPU Pipeline.
//! Evaluates articulated smooth-blended CSG characters, analytical canyon terrain, real-time
//! interactive sculpt/carve stamps, IQ/Aaltonen soft shadows, and 5-tap SDF ambient occlusion
//! with zero triangle meshes. `#![forbid(unsafe_code)]`.

use crate::gpu::Gpu;
use fixed::{Fx, WorldPos3};
use game::d3::{SdfDebugMode3d, SdfScene3d};
use render_core::frame3d::SdfFrame3d;
use render_core::palette::srgb_to_linear;
use std::mem::size_of;
use wgpu::{
    BindGroup, BindGroupEntry as Bge, BindGroupLayout, Buffer, BufferUsages as Usages,
    PipelineLayoutDescriptor, ShaderStages as Stages, TextureFormat,
};

pub const SDF_MARCH_WGSL: &str = include_str!("sdf_march.wgsl");

const MAX_SDF_GROUPS: usize = 64;
const MAX_SDF_PRIMS: usize = 1024;
const MAX_SDF_SCULPTS: usize = 256;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SdfSceneUniformGpu {
    pub eye_world: [f32; 4],
    pub counts: [u32; 4],
    pub brush_pos_rad: [f32; 4],
    pub brush_col_mode: [f32; 4],
    pub sculpt_bound: [f32; 4],
    pub env_params: [f32; 4],
    pub shrine_states: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SdfGroupGpu {
    pub bound: [f32; 4],
    pub meta: [u32; 4],
    pub tint: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SdfPrimGpu {
    pub a_r0: [f32; 4],
    pub b_r1: [f32; 4],
    pub col_rough: [f32; 4],
    pub em_k: [f32; 4],
    pub flags: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SdfSculptGpu {
    pub a_r: [f32; 4],
    pub b_k: [f32; 4],
    pub col_rough: [f32; 4],
    pub em_flags: [f32; 4],
}

pub struct SdfPipes3d {
    pub pipe: wgpu::RenderPipeline,
    pub bind_group: BindGroup,
    hdr_buf: Buffer,
    groups_buf: Buffer,
    prims_buf: Buffer,
    sculpts_buf: Buffer,
    scratch_groups: Vec<SdfGroupGpu>,
    scratch_prims: Vec<SdfPrimGpu>,
    scratch_sculpts: Vec<SdfSculptGpu>,
}

fn fx_f(v: Fx) -> f32 {
    v.0 as f32 / 65536.0
}

fn wp_f(p: WorldPos3) -> [f32; 3] {
    let raw = WorldPos3::default().delta_raw(p);
    [
        raw[0] as f32 / 65536.0,
        raw[1] as f32 / 65536.0,
        raw[2] as f32 / 65536.0,
    ]
}

fn lin_rgb(r: game::Rgba) -> [f32; 3] {
    [
        srgb_to_linear(r.r),
        srgb_to_linear(r.g),
        srgb_to_linear(r.b),
    ]
}

impl SdfPipes3d {
    pub fn new(gpu: &Gpu, frame_layout: &BindGroupLayout, hdr_format: TextureFormat) -> Self {
        let dev = &gpu.device;
        let sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sdf_march_wgsl"),
            source: wgpu::ShaderSource::Wgsl(SDF_MARCH_WGSL.into()),
        });

        let ro_storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: Stages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let sdf_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sdf_march_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: Stages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                ro_storage(1),
                ro_storage(2),
                ro_storage(3),
            ],
        });

        let pl = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("sdf_march_pl"),
            bind_group_layouts: &[Some(frame_layout), Some(&sdf_layout)],
            immediate_size: 0,
        });

        let pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sdf_march_pipe"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &sh,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sh,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: TextureFormat::Depth24Plus,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let mk_buf = |label, size, usage| {
            dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage,
                mapped_at_creation: false,
            })
        };
        let hdr_buf = mk_buf(
            "sdf_hdr_ubo",
            size_of::<SdfSceneUniformGpu>(),
            Usages::UNIFORM | Usages::COPY_DST,
        );
        let groups_buf = mk_buf(
            "sdf_groups_ssbo",
            MAX_SDF_GROUPS * size_of::<SdfGroupGpu>(),
            Usages::STORAGE | Usages::COPY_DST,
        );
        let prims_buf = mk_buf(
            "sdf_prims_ssbo",
            MAX_SDF_PRIMS * size_of::<SdfPrimGpu>(),
            Usages::STORAGE | Usages::COPY_DST,
        );
        let sculpts_buf = mk_buf(
            "sdf_sculpts_ssbo",
            MAX_SDF_SCULPTS * size_of::<SdfSculptGpu>(),
            Usages::STORAGE | Usages::COPY_DST,
        );

        let bind_group = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sdf_march_bg"),
            layout: &sdf_layout,
            entries: &[
                Bge {
                    binding: 0,
                    resource: hdr_buf.as_entire_binding(),
                },
                Bge {
                    binding: 1,
                    resource: groups_buf.as_entire_binding(),
                },
                Bge {
                    binding: 2,
                    resource: prims_buf.as_entire_binding(),
                },
                Bge {
                    binding: 3,
                    resource: sculpts_buf.as_entire_binding(),
                },
            ],
        });

        Self {
            pipe,
            bind_group,
            hdr_buf,
            groups_buf,
            prims_buf,
            sculpts_buf,
            scratch_groups: Vec::with_capacity(MAX_SDF_GROUPS),
            scratch_prims: Vec::with_capacity(MAX_SDF_PRIMS),
            scratch_sculpts: Vec::with_capacity(MAX_SDF_SCULPTS),
        }
    }

    pub fn upload(&mut self, gpu: &Gpu, sdf_frame: &SdfFrame3d) {
        let sc: &SdfScene3d = &sdf_frame.scene;
        self.scratch_groups.clear();
        self.scratch_prims.clear();
        self.scratch_sculpts.clear();

        let p_cap = sc.prims.len().min(MAX_SDF_PRIMS);
        for pr in &sc.prims[..p_cap] {
            let a = wp_f(pr.a);
            let b = wp_f(pr.b);
            let c = lin_rgb(pr.color.rgba());
            let em = lin_rgb(pr.emissive);
            let em_s = fx_f(pr.emissive_strength).max(0.0);
            self.scratch_prims.push(SdfPrimGpu {
                a_r0: [a[0], a[1], a[2], fx_f(pr.r0).max(0.005)],
                b_r1: [b[0], b[1], b[2], fx_f(pr.r1).max(0.0)],
                col_rough: [c[0], c[1], c[2], f32::from(pr.roughness) / 255.0],
                em_k: [
                    em[0] * em_s,
                    em[1] * em_s,
                    em[2] * em_s,
                    fx_f(pr.smooth_k).max(0.005),
                ],
                flags: [pr.kind as u32, pr.op as u32, pr.mat_class as u32, 0],
            });
        }

        let g_cap = sc.groups.len().min(MAX_SDF_GROUPS);
        for g in &sc.groups[..g_cap] {
            let bc = wp_f(g.bound_center);
            let t = lin_rgb(g.tint.rgba());
            let first = usize::from(g.first_prim).min(p_cap);
            let cnt = usize::from(g.prim_count).min(p_cap - first);
            if cnt == 0 {
                continue;
            }
            self.scratch_groups.push(SdfGroupGpu {
                bound: [bc[0], bc[1], bc[2], fx_f(g.bound_radius).max(0.1)],
                meta: [first as u32, cnt as u32, u32::from(g.role), 0],
                tint: [t[0], t[1], t[2], f32::from(g.tint.rgba().a) / 255.0],
            });
        }

        let s_cap = sc.sculpt_edits.len().min(MAX_SDF_SCULPTS);
        let mut s_min = [f32::INFINITY; 3];
        let mut s_max = [f32::NEG_INFINITY; 3];
        for ed in &sc.sculpt_edits[..s_cap] {
            let a = wp_f(ed.a);
            let b = wp_f(ed.b);
            let rad = fx_f(ed.radius).max(0.05);
            let k = fx_f(ed.smooth_k).max(0.04);
            let pad = rad + k + 0.5;
            for ax in 0..3 {
                s_min[ax] = s_min[ax].min(a[ax].min(b[ax]) - pad);
                s_max[ax] = s_max[ax].max(a[ax].max(b[ax]) + pad);
            }
            let c = lin_rgb(ed.color.rgba());
            let em = lin_rgb(ed.emissive);
            let em_s = fx_f(ed.emissive_strength).max(0.0);
            let packed = (ed.kind as u32) | ((ed.op as u32) << 4) | ((ed.mat_class as u32) << 8);
            self.scratch_sculpts.push(SdfSculptGpu {
                a_r: [a[0], a[1], a[2], rad],
                b_k: [b[0], b[1], b[2], k],
                col_rough: [c[0], c[1], c[2], f32::from(ed.roughness) / 255.0],
                em_flags: [em[0] * em_s, em[1] * em_s, em[2] * em_s, packed as f32],
            });
        }

        let sculpt_bound = if !self.scratch_sculpts.is_empty() {
            let ctr = [0, 1, 2].map(|i| 0.5 * (s_min[i] + s_max[i]));
            let ext = [0, 1, 2].map(|i| 0.5 * (s_max[i] - s_min[i]));
            let rad = (ext[0] * ext[0] + ext[1] * ext[1] + ext[2] * ext[2]).sqrt() + 0.5;
            [ctr[0], ctr[1], ctr[2], rad]
        } else {
            [0.0; 4]
        };

        let (brush_pos_rad, brush_col_mode) = match sc.brush_preview {
            Some(bp) => {
                let p = wp_f(bp.pos);
                let c = lin_rgb(bp.color.rgba());
                (
                    [p[0], p[1], p[2], fx_f(bp.radius).max(0.05)],
                    [c[0], c[1], c[2], f32::from(bp.mode)],
                )
            }
            None => ([0.0; 4], [0.0; 4]),
        };

        let dbg_u = match sc.debug_mode {
            SdfDebugMode3d::Pbr => 0u32,
            SdfDebugMode3d::StepHeatmap => 1u32,
            SdfDebugMode3d::IsoContours => 2u32,
        };
        let hdr = SdfSceneUniformGpu {
            eye_world: [
                sdf_frame.eye_world[0],
                sdf_frame.eye_world[1],
                sdf_frame.eye_world[2],
                fx_f(sc.time_sec),
            ],
            counts: [
                self.scratch_groups.len() as u32,
                self.scratch_prims.len() as u32,
                self.scratch_sculpts.len() as u32,
                dbg_u,
            ],
            brush_pos_rad,
            brush_col_mode,
            sculpt_bound,
            env_params: [
                sc.env_flags as f32,
                sdf_frame.near_far[0],
                sdf_frame.near_far[1],
                0.0,
            ],
            shrine_states: sc.shrine_states.map(f32::from),
        };

        gpu.queue
            .write_buffer(&self.hdr_buf, 0, bytemuck::bytes_of(&hdr));
        if !self.scratch_groups.is_empty() {
            gpu.queue.write_buffer(
                &self.groups_buf,
                0,
                bytemuck::cast_slice(&self.scratch_groups),
            );
        }
        if !self.scratch_prims.is_empty() {
            gpu.queue.write_buffer(
                &self.prims_buf,
                0,
                bytemuck::cast_slice(&self.scratch_prims),
            );
        }
        if !self.scratch_sculpts.is_empty() {
            gpu.queue.write_buffer(
                &self.sculpts_buf,
                0,
                bytemuck::cast_slice(&self.scratch_sculpts),
            );
        }
    }
}
