use super::models::ModelPipelines;
use super::pipelines::DRAW_STRIDE;
use crate::gpu::Gpu;
use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::L3dVertexWords;
use render_core::frame3d::BoneMat3x4;
use std::collections::HashMap;
use std::mem::size_of;
use std::num::NonZeroU64;
use wgpu::{
    BindGroup, BindGroupEntry as Bge, BindGroupLayout, Buffer, BufferUsages as Usages,
    PipelineLayoutDescriptor, ShaderStages as Stages, TextureFormat,
};

pub const SKIN_WGSL: &str = include_str!("skin.wgsl");
pub const MAX_SKIN_BONES: usize = 64;
pub const SKIN_STRIDE: u64 = (MAX_SKIN_BONES * 3 * 16) as u64;

const SKIN_VERT_ATTRS: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Float32x3,
    2 => Float32x2,
    3 => Float32x4,
    4 => Unorm8x4,
    5 => Float32x2,
    6 => Uint8x4,
    7 => Unorm16x4,
];

pub fn skin_vertex_layout_3d() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<L3dVertexWords>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &SKIN_VERT_ATTRS,
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinUniform3d {
    pub bones: [[f32; 4]; MAX_SKIN_BONES * 3],
}

impl Default for SkinUniform3d {
    fn default() -> Self {
        let mut out = Self {
            bones: [[0.0; 4]; MAX_SKIN_BONES * 3],
        };
        for i in 0..MAX_SKIN_BONES {
            out.bones[i * 3][0] = 1.0;
            out.bones[i * 3 + 1][1] = 1.0;
            out.bones[i * 3 + 2][2] = 1.0;
        }
        out
    }
}

pub fn build_skin_uniform(palette: &[BoneMat3x4], bone_palette: &[u16]) -> SkinUniform3d {
    let mut out = SkinUniform3d::default();
    if bone_palette.is_empty() {
        for (slot, rows) in palette.iter().take(MAX_SKIN_BONES).enumerate() {
            out.bones[slot * 3..slot * 3 + 3].copy_from_slice(rows);
        }
        return out;
    }
    for (slot, &joint_idx) in bone_palette.iter().take(MAX_SKIN_BONES).enumerate() {
        if let Some(rows) = palette.get(usize::from(joint_idx)) {
            out.bones[slot * 3..slot * 3 + 3].copy_from_slice(rows);
        }
    }
    out
}

pub fn blend_morph_vertices(
    base: &[L3dVertexWords],
    targets: &[MorphTargetAsset3d],
    active: &[(u16, f32)],
) -> Vec<L3dVertexWords> {
    let mut out = base.to_vec();
    let mut any_applied = false;
    for &(ti, weight) in active {
        if weight.abs() <= 1e-6 {
            continue;
        }
        let Some(mt) = targets.get(usize::from(ti)) else {
            continue;
        };
        any_applied = true;
        for (vi, v) in out.iter_mut().enumerate() {
            if let Some(&d) = mt.pos_deltas.get(vi) {
                add_delta(&mut v.pos, d, weight);
            }
            if let Some(&d) = mt.normal_deltas.get(vi) {
                add_delta(&mut v.normal, d, weight);
            }
            if let Some(&d) = mt.tangent_deltas.get(vi) {
                add_delta(&mut v.tangent[..3], d, weight);
            }
        }
    }
    if any_applied {
        for v in &mut out {
            let n = v.normal.map(f32::from_bits);
            let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if nl > 1e-6 {
                v.normal = [n[0] / nl, n[1] / nl, n[2] / nl].map(f32::to_bits);
            }
        }
    }
    out
}

fn add_delta(dst: &mut [u32], d: [u32; 3], w: f32) {
    for (p, dw) in dst.iter_mut().zip(d) {
        *p = (f32::from_bits(*p) + f32::from_bits(dw) * w).to_bits();
    }
}

pub(super) type MorphVbufCache = HashMap<(u32, u16, usize), (Vec<(u16, u32)>, Buffer)>;

pub struct SkinnedPipelines {
    pub skin_draw_layout: BindGroupLayout,
    pub skin_buf: Buffer,
    pub skin_cap: usize,
    pub bound_draw_cap: usize,
    pub skin_draw_group: BindGroup,
    pub solid_cull: wgpu::RenderPipeline,
    pub solid_nocull: wgpu::RenderPipeline,
    pub blend_cull: wgpu::RenderPipeline,
    pub blend_nocull: wgpu::RenderPipeline,
    pub shadow_pipe: wgpu::RenderPipeline,
    pub morph_vbufs: MorphVbufCache,
}

fn make_skin_draw_group(
    dev: &wgpu::Device,
    layout: &BindGroupLayout,
    draw_buf: &Buffer,
    skin_buf: &Buffer,
) -> BindGroup {
    let bind = |buf, size| {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: buf,
            offset: 0,
            size: NonZeroU64::new(size),
        })
    };
    dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("d3_skin_draw_bg"),
        layout,
        entries: &[
            Bge {
                binding: 0,
                resource: bind(draw_buf, DRAW_STRIDE),
            },
            Bge {
                binding: 1,
                resource: bind(skin_buf, SKIN_STRIDE),
            },
        ],
    })
}

impl SkinnedPipelines {
    fn new(r: &super::Renderer3d, gpu: &Gpu, mat_layout: &BindGroupLayout) -> Self {
        let dev = &gpu.device;
        let ent = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: Stages::VERTEX_FRAGMENT,
            count: None,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: None,
            },
        };
        let skin_draw_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("d3_skin_draw_layout"),
            entries: &[ent(0), ent(1)],
        });
        let skin_cap = 16;
        let skin_buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("d3_skins"),
            size: skin_cap as u64 * SKIN_STRIDE,
            usage: Usages::UNIFORM | Usages::COPY_DST,
            mapped_at_creation: false,
        });
        let skin_draw_group = make_skin_draw_group(dev, &skin_draw_layout, &r.draw_buf, &skin_buf);
        let sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_skin_wgsl"),
            source: wgpu::ShaderSource::Wgsl(SKIN_WGSL.into()),
        });
        let pl = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("d3_skin_pl"),
            bind_group_layouts: &[
                Some(&r.frame_layout),
                Some(&skin_draw_layout),
                Some(&r.shadow_layout),
                Some(mat_layout),
            ],
            immediate_size: 0,
        });
        let sh_pl = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("d3_skin_sh_pl"),
            bind_group_layouts: &[Some(&r.frame_layout), Some(&skin_draw_layout)],
            immediate_size: 0,
        });
        let vl = skin_vertex_layout_3d();
        let mk = |c, b| super::make_solid_pipeline_v(dev, &pl, &sh, r.hdr_format, c, b, vl.clone());
        let ds = wgpu::DepthStencilState {
            format: TextureFormat::Depth24Plus,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 2.0,
                clamp: 0.0,
            },
        };
        let bufs = [Some(vl.clone())];
        let shadow_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("d3_skin_shadow"),
            layout: Some(&sh_pl),
            vertex: wgpu::VertexState {
                module: &sh,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &bufs,
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(ds),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            skin_draw_layout,
            skin_buf,
            skin_cap,
            bound_draw_cap: r.draw_capacity,
            skin_draw_group,
            solid_cull: mk(Some(wgpu::Face::Back), false),
            solid_nocull: mk(None, false),
            blend_cull: mk(Some(wgpu::Face::Back), true),
            blend_nocull: mk(None, true),
            shadow_pipe,
            morph_vbufs: HashMap::new(),
        }
    }
}

impl super::Renderer3d {
    pub fn has_skin_pipelines(&self) -> bool {
        self.skin_pipes.is_some()
    }

    pub fn skin_pipelines(&self) -> Option<&SkinnedPipelines> {
        self.skin_pipes.as_ref()
    }

    pub fn ensure_skin_pipelines(&mut self, gpu: &Gpu) {
        if self.model_pipes.is_none() {
            self.model_pipes = Some(ModelPipelines::new(self, gpu));
        }
        if self.skin_pipes.is_none()
            && let Some(mp) = &self.model_pipes
        {
            self.skin_pipes = Some(SkinnedPipelines::new(self, gpu, &mp.mat_layout));
        }
    }

    pub fn sync_skin_buffers(&mut self, gpu: &Gpu, skins: &[SkinUniform3d]) {
        let Some(sp) = self.skin_pipes.as_mut() else {
            return;
        };
        let needed = skins.len().max(1);
        let resized = needed > sp.skin_cap;
        if resized {
            sp.skin_cap = needed.next_power_of_two();
            sp.skin_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("d3_skins"),
                size: sp.skin_cap as u64 * SKIN_STRIDE,
                usage: Usages::UNIFORM | Usages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if resized || sp.bound_draw_cap != self.draw_capacity {
            sp.skin_draw_group = make_skin_draw_group(
                &gpu.device,
                &sp.skin_draw_layout,
                &self.draw_buf,
                &sp.skin_buf,
            );
            sp.bound_draw_cap = self.draw_capacity;
        }
        if !skins.is_empty() {
            gpu.queue
                .write_buffer(&sp.skin_buf, 0, bytemuck::cast_slice(skins));
        }
    }
}
