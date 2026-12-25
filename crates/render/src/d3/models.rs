use super::pipelines::{DRAW_STRIDE, DrawUniform3d};
use super::{BlendDraw, model_and_normal};
use crate::gpu::Gpu;
use assets3d::material::MaterialAsset3d;
use assets3d::model::ModelAsset3d;
use assets3d::verts::L3dVertexWords;
use game::d3::{AlphaMode3d, DrawItem3d, DrawList3d, Material3d, Mesh3dId, Shading3d};
use render_core::frame3d::{DrawKind3d, Frame3d};
use render_core::palette::srgb_to_linear;
use std::collections::{BTreeSet, HashMap};
use std::mem::size_of;
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupEntry as Bge, BindGroupLayout, Buffer, BufferUsages as Usages,
    PipelineLayoutDescriptor, ShaderStages as Stages, TextureFormat, TextureView,
};

pub const PBR_TEXTURED_WGSL: &str = include_str!("pbr_textured.wgsl");

const MODEL_VERT_ATTRS: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4, 4 => Unorm8x4, 5 => Float32x2,
];

pub fn model_vertex_layout_3d() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<L3dVertexWords>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &MODEL_VERT_ATTRS,
    }
}

pub struct CachedSubmesh3d {
    pub vertex_buffer: Buffer,
    pub index_buffer: Buffer,
    pub edge_buffer: Buffer,
    pub index_count: u32,
    pub edge_count: u32,
    pub material: Option<u16>,
    pub group: u8,
    pub bone_palette: Vec<u16>,
    pub base_vertices: Vec<L3dVertexWords>,
    pub morph_targets: Vec<assets3d::morph::MorphTargetAsset3d>,
}

pub struct CachedMaterial3d {
    pub mat: MaterialAsset3d,
    pub bind_group: BindGroup,
}

pub struct CachedModel3d {
    pub submeshes: Vec<CachedSubmesh3d>,
    pub materials: Vec<CachedMaterial3d>,
}

pub struct ModelPipelines {
    pub mat_layout: BindGroupLayout,
    pub solid_cull: wgpu::RenderPipeline,
    pub solid_nocull: wgpu::RenderPipeline,
    pub blend_cull: wgpu::RenderPipeline,
    pub blend_nocull: wgpu::RenderPipeline,
    pub shadow_pipe: wgpu::RenderPipeline,
    pub default_white: TextureView,
    pub default_normal: TextureView,
    pub sampler: wgpu::Sampler,
    pub default_mat_group: BindGroup,
}

#[derive(Default)]
pub struct ModelCache3d {
    entries: HashMap<(usize, u16), Option<CachedModel3d>>,
}

fn linear_to_srgb_u8(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

fn downsample_rgba_2x(
    src: &[u8],
    sw: u32,
    sh: u32,
    srgb: bool,
    is_normal: bool,
) -> (u32, u32, Vec<u8>) {
    let nw = (sw / 2).max(1);
    let nh = (sh / 2).max(1);
    let mut dst = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..nh {
        let sy0 = (y * 2).min(sh - 1);
        let sy1 = (sy0 + 1).min(sh - 1);
        for x in 0..nw {
            let sx0 = (x * 2).min(sw - 1);
            let sx1 = (sx0 + 1).min(sw - 1);
            let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];
            let out_i = ((y * nw + x) * 4) as usize;
            if is_normal {
                let (mut nx, mut ny, mut nz, mut a_sum) = (0.0f32, 0.0f32, 0.0f32, 0u32);
                for (cx, cy) in coords {
                    let i = ((cy * sw + cx) * 4) as usize;
                    nx += f32::from(src[i]) * (2.0 / 255.0) - 1.0;
                    ny += f32::from(src[i + 1]) * (2.0 / 255.0) - 1.0;
                    nz += f32::from(src[i + 2]) * (2.0 / 255.0) - 1.0;
                    a_sum += u32::from(src[i + 3]);
                }
                let len = (nx * nx + ny * ny + nz * nz).sqrt();
                let (rx, ry, rz) = if len > 1e-5 {
                    (nx / len, ny / len, nz / len)
                } else {
                    (0.0, 0.0, 1.0)
                };
                dst[out_i] = ((rx * 0.5 + 0.5) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
                dst[out_i + 1] = ((ry * 0.5 + 0.5) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
                dst[out_i + 2] = ((rz * 0.5 + 0.5) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
                dst[out_i + 3] = ((a_sum + 2) / 4) as u8;
            } else if srgb {
                let (mut r, mut g, mut b, mut a_sum) = (0.0f32, 0.0f32, 0.0f32, 0u32);
                for (cx, cy) in coords {
                    let i = ((cy * sw + cx) * 4) as usize;
                    r += srgb_to_linear(src[i]);
                    g += srgb_to_linear(src[i + 1]);
                    b += srgb_to_linear(src[i + 2]);
                    a_sum += u32::from(src[i + 3]);
                }
                dst[out_i] = linear_to_srgb_u8(r * 0.25);
                dst[out_i + 1] = linear_to_srgb_u8(g * 0.25);
                dst[out_i + 2] = linear_to_srgb_u8(b * 0.25);
                dst[out_i + 3] = ((a_sum + 2) / 4) as u8;
            } else {
                let mut sum = [0u32; 4];
                for (cx, cy) in coords {
                    let i = ((cy * sw + cx) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += u32::from(src[i + c]);
                    }
                }
                for c in 0..4 {
                    dst[out_i + c] = ((sum[c] + 2) / 4) as u8;
                }
            }
        }
    }
    (nw, nh, dst)
}

pub fn upload_tex_2d(gpu: &Gpu, w: u32, h: u32, rgba: &[u8], fmt: TextureFormat) -> TextureView {
    upload_tex_2d_kind(gpu, w, h, rgba, fmt, false)
}

pub fn upload_tex_2d_kind(
    gpu: &Gpu,
    w: u32,
    h: u32,
    rgba: &[u8],
    fmt: TextureFormat,
    is_normal: bool,
) -> TextureView {
    let base_w = w.max(1);
    let base_h = h.max(1);
    let expected = (base_w * base_h * 4) as usize;
    let can_mip = rgba.len() >= expected && (base_w > 1 || base_h > 1);
    let mip_level_count = if can_mip {
        base_w.max(base_h).ilog2() + 1
    } else {
        1
    };
    let size = wgpu::Extent3d {
        width: base_w,
        height: base_h,
        depth_or_array_layers: 1,
    };
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("d3_model_tex"),
        size,
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: fmt,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let srgb = matches!(fmt, TextureFormat::Rgba8UnormSrgb);
    let mut cur_w = base_w;
    let mut cur_h = base_h;
    let mut cur_owned: Option<Vec<u8>> = None;
    for level in 0..mip_level_count {
        let data = cur_owned.as_deref().unwrap_or(rgba);
        let mip_size = wgpu::Extent3d {
            width: cur_w,
            height: cur_h,
            depth_or_array_layers: 1,
        };
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * cur_w),
            rows_per_image: Some(cur_h),
        };
        let mut copy = tex.as_image_copy();
        copy.mip_level = level;
        gpu.queue.write_texture(copy, data, layout, mip_size);
        if level + 1 < mip_level_count {
            let (nw, nh, next_bytes) = downsample_rgba_2x(data, cur_w, cur_h, srgb, is_normal);
            cur_w = nw;
            cur_h = nh;
            cur_owned = Some(next_bytes);
        }
    }
    tex.create_view(&Default::default())
}

pub fn make_mat_group(
    dev: &wgpu::Device,
    layout: &BindGroupLayout,
    vs: [&TextureView; 5],
    samp: &wgpu::Sampler,
) -> BindGroup {
    use wgpu::BindingResource::{Sampler, TextureView as Tv};
    let entries = [
        Bge {
            binding: 0,
            resource: Tv(vs[0]),
        },
        Bge {
            binding: 1,
            resource: Tv(vs[1]),
        },
        Bge {
            binding: 2,
            resource: Tv(vs[2]),
        },
        Bge {
            binding: 3,
            resource: Tv(vs[3]),
        },
        Bge {
            binding: 4,
            resource: Tv(vs[4]),
        },
        Bge {
            binding: 5,
            resource: Sampler(samp),
        },
    ];
    dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("d3_model_mat"),
        layout,
        entries: &entries,
    })
}

impl ModelPipelines {
    pub fn new(r: &super::Renderer3d, gpu: &Gpu) -> Self {
        let dev = &gpu.device;
        let tex_ty = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let tex = |b| wgpu::BindGroupLayoutEntry {
            binding: b,
            visibility: Stages::FRAGMENT,
            count: None,
            ty: tex_ty,
        };
        let samp = wgpu::BindGroupLayoutEntry {
            binding: 5,
            visibility: Stages::FRAGMENT,
            count: None,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        };
        let mat_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("d3_model_mat_layout"),
            entries: &[tex(0), tex(1), tex(2), tex(3), tex(4), samp],
        });
        let bgls = [
            Some(&r.frame_layout),
            Some(&r.draw_layout),
            Some(&r.shadow_layout),
            Some(&mat_layout),
        ];
        let pl = dev.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("d3_model_pl"),
            bind_group_layouts: &bgls,
            immediate_size: 0,
        });
        let sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_pbr_textured"),
            source: wgpu::ShaderSource::Wgsl(PBR_TEXTURED_WGSL.into()),
        });
        let sh_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_model_shadow_wgsl"),
            source: wgpu::ShaderSource::Wgsl(super::SHADOW_3D_WGSL.into()),
        });
        let vl = model_vertex_layout_3d();
        let mk = |c, b| super::make_solid_pipeline_v(dev, &pl, &sh, r.hdr_format, c, b, vl.clone());
        let default_white = upload_tex_2d(gpu, 1, 1, &[255; 4], TextureFormat::Rgba8Unorm);
        let default_normal =
            upload_tex_2d(gpu, 1, 1, &[128, 128, 255, 255], TextureFormat::Rgba8Unorm);
        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("d3_model_samp"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let default_mat_group = make_mat_group(dev, &mat_layout, [&default_white; 5], &sampler);
        Self {
            mat_layout,
            solid_cull: mk(Some(wgpu::Face::Back), false),
            solid_nocull: mk(None, false),
            blend_cull: mk(Some(wgpu::Face::Back), true),
            blend_nocull: mk(None, true),
            shadow_pipe: super::make_shadow_pipe_v(dev, &r.pipeline_layout, &sh_sh, vl),
            default_white,
            default_normal,
            sampler,
            default_mat_group,
        }
    }
}

impl ModelCache3d {
    pub fn len(&self) -> usize {
        self.entries.values().filter(|v| v.is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, id: Mesh3dId) -> Option<&CachedModel3d> {
        let key = (id.pack.blobs.as_ptr() as usize, id.index);
        self.entries.get(&key).and_then(Option::as_ref)
    }

    pub fn ensure(
        &mut self,
        gpu: &Gpu,
        pipes: &ModelPipelines,
        id: Mesh3dId,
    ) -> Option<&CachedModel3d> {
        let key = (id.pack.blobs.as_ptr() as usize, id.index);
        self.entries
            .entry(key)
            .or_insert_with(|| {
                id.pack
                    .blobs
                    .get(usize::from(id.index))
                    .and_then(|b| ModelAsset3d::decode_l3d(b).ok())
                    .map(|m| upload_model(gpu, pipes, &m))
            })
            .as_ref()
    }
}

fn gpu_buf(dev: &wgpu::Device, contents: &[u8], usage: Usages) -> Buffer {
    dev.create_buffer_init(&BufferInitDescriptor {
        label: Some("d3_model"),
        contents,
        usage,
    })
}

fn upload_model(gpu: &Gpu, pipes: &ModelPipelines, m: &ModelAsset3d) -> CachedModel3d {
    let dev = &gpu.device;
    let mut tex_views: HashMap<(u32, bool, bool), TextureView> = HashMap::new();
    let mut tex_for = |idx: Option<u32>, srgb: bool, is_normal: bool| -> Option<TextureView> {
        let i = idx?;
        if let Some(v) = tex_views.get(&(i, srgb, is_normal)) {
            return Some(v.clone());
        }
        let t = m.textures.get(i as usize)?;
        let fmt = if srgb {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        };
        let v = upload_tex_2d_kind(gpu, t.width, t.height, &t.rgba, fmt, is_normal);
        tex_views.insert((i, srgb, is_normal), v.clone());
        Some(v)
    };
    let materials = m
        .materials
        .iter()
        .map(|mat| {
            let bc = tex_for(mat.base_color_tex, true, false)
                .unwrap_or_else(|| pipes.default_white.clone());
            let nm = tex_for(mat.normal_tex, false, true)
                .unwrap_or_else(|| pipes.default_normal.clone());
            let mr = tex_for(mat.metallic_roughness_tex, false, false)
                .unwrap_or_else(|| pipes.default_white.clone());
            let ao = tex_for(mat.occlusion_tex, false, false)
                .unwrap_or_else(|| pipes.default_white.clone());
            let em = tex_for(mat.emissive_tex, true, false)
                .unwrap_or_else(|| pipes.default_white.clone());
            let bind_group = make_mat_group(
                dev,
                &pipes.mat_layout,
                [&bc, &nm, &mr, &ao, &em],
                &pipes.sampler,
            );
            CachedMaterial3d {
                mat: mat.clone(),
                bind_group,
            }
        })
        .collect();
    let submeshes = m
        .submeshes
        .iter()
        .map(|sm| {
            let mut edges = BTreeSet::new();
            for t in sm.indices.chunks_exact(3) {
                for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
                    edges.insert([a.min(b), a.max(b)]);
                }
            }
            let edge_idx: Vec<u32> = edges.into_iter().flat_map(|e| e.into_iter()).collect();
            CachedSubmesh3d {
                vertex_buffer: gpu_buf(dev, bytemuck::cast_slice(&sm.vertices), Usages::VERTEX),
                index_buffer: gpu_buf(dev, bytemuck::cast_slice(&sm.indices), Usages::INDEX),
                edge_buffer: gpu_buf(dev, bytemuck::cast_slice(&edge_idx), Usages::INDEX),
                index_count: sm.indices.len() as u32,
                edge_count: edge_idx.len() as u32,
                material: sm.material,
                group: sm.group,
                bone_palette: sm.bone_palette.clone(),
                base_vertices: sm.vertices.clone(),
                morph_targets: sm.morph_targets.clone(),
            }
        })
        .collect();
    CachedModel3d {
        submeshes,
        materials,
    }
}

#[derive(Clone, Copy)]
pub(super) struct MeshJob {
    pub draw_idx: u32,
    pub mesh: Mesh3dId,
    pub submesh: usize,
    pub mat_idx: Option<usize>,
    pub dbl: bool,
    pub cast: bool,
}

fn lin4(c: game::Rgba, s: f32) -> [f32; 4] {
    let [r, g, b] = [c.r, c.g, c.b].map(srgb_to_linear);
    [r * s, g * s, b * s, f32::from(c.a) / 255.0]
}

pub(super) fn mesh_uniform(
    model_m: [[f32; 4]; 4],
    normal_cols: [[f32; 4]; 3],
    cmat: Option<&CachedMaterial3d>,
    ov: Option<Material3d>,
) -> (DrawUniform3d, bool, bool) {
    let (byte, fx) = (
        |v: u8| f32::from(v) / 255.0,
        |v: fixed::Fx| v.0 as f32 / 65536.0,
    );
    let (base, em, r, m, sh, alpha, dbl, unlit) = if let Some(o) = ov {
        let sh = match o.shading {
            Shading3d::Pbr => 0.0,
            Shading3d::Toon => 1.0,
            Shading3d::Unlit => 2.0,
        };
        (
            lin4(o.base_color.rgba(), 1.0),
            lin4(o.emissive, fx(o.emissive_strength)),
            byte(o.roughness),
            byte(o.metallic),
            sh,
            o.alpha_mode,
            o.double_sided,
            o.shading == Shading3d::Unlit,
        )
    } else if let Some(cm) = cmat.map(|c| &c.mat) {
        (
            lin4(cm.base_color, 1.0),
            lin4(cm.emissive, fx(cm.emissive_strength)),
            byte(cm.roughness),
            byte(cm.metallic),
            0.0,
            cm.alpha_mode,
            cm.double_sided,
            cm.unlit,
        )
    } else {
        (
            [1.0; 4],
            [0.0; 4],
            0.8,
            0.0,
            0.0,
            AlphaMode3d::Opaque,
            false,
            false,
        )
    };
    let uv = cmat.map(|c| c.mat.uv_transform).unwrap_or_default();
    let (sx, sy, (sin_r, cos_r)) = (fx(uv.scale.x), fx(uv.scale.y), fx(uv.rotation).sin_cos());
    let cut = match alpha {
        AlphaMode3d::Mask { cutoff } => byte(cutoff),
        _ => -1.0,
    };
    let du = DrawUniform3d {
        model: model_m,
        normal_cols,
        base_color: base,
        emissive: [em[0], em[1], em[2], 0.0],
        params: [r, m, 0.5, sh],
        uv_mat: [sx * cos_r, -sx * sin_r, sy * sin_r, sy * cos_r],
        uv_off: [fx(uv.offset.x), fx(uv.offset.y), uv.tex_coord as f32, cut],
        tex_flags: [
            f32::from(cmat.is_some_and(|c| c.mat.normal_tex.is_some())),
            f32::from(unlit),
            0.0,
            0.0,
        ],
        _pad: [[0.0; 4]; 3],
    };
    (du, dbl, alpha == AlphaMode3d::Blend)
}

impl super::Renderer3d {
    pub(super) fn pack_meshes(
        &mut self,
        gpu: &Gpu,
        curr_3d: &DrawList3d,
        f3d: &Frame3d,
        draws: &mut Vec<DrawUniform3d>,
        blend_draws: &mut Vec<(f32, BlendDraw)>,
    ) -> Vec<MeshJob> {
        let mut jobs = Vec::new();
        for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
            if let DrawKind3d::Mesh { mesh, .. } = inst.kind {
                self.ensure_model(gpu, mesh);
            }
        }
        for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
            let DrawKind3d::Mesh { mesh, submesh } = inst.kind else {
                continue;
            };
            let Some(cm) = self.model_cache.get(mesh) else {
                continue;
            };
            let ov = match curr_3d.items()[inst.item_index as usize].2 {
                DrawItem3d::Mesh {
                    material_override, ..
                } => material_override,
                _ => None,
            };
            let (mm, nc) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
            let rng = submesh.map_or(0..cm.submeshes.len(), |s| {
                let i = usize::from(s).min(cm.submeshes.len());
                i..(i + usize::from(i < cm.submeshes.len()))
            });
            for si in rng {
                let mi = cm.submeshes[si].material.map(usize::from);
                let (du, dbl, is_blend) =
                    mesh_uniform(mm, nc, mi.and_then(|i| cm.materials.get(i)), ov);
                let job = MeshJob {
                    draw_idx: draws.len() as u32,
                    mesh,
                    submesh: si,
                    mat_idx: mi,
                    dbl,
                    cast: inst.cast_shadows && !is_blend,
                };
                draws.push(du);
                if is_blend {
                    blend_draws.push((inst.cam_space_z, BlendDraw::Mesh(job)));
                } else {
                    jobs.push(job);
                }
            }
        }
        jobs
    }
}

pub(super) fn draw_mesh_pass(
    r: &super::Renderer3d,
    pass: &mut wgpu::RenderPass<'_>,
    job: MeshJob,
    pipes: [&wgpu::RenderPipeline; 2],
    with_mat: bool,
) {
    let (Some(cm), Some(mp)) = (r.model_cache.get(job.mesh), r.model_pipes.as_ref()) else {
        return;
    };
    let sm = &cm.submeshes[job.submesh];
    let bg = job
        .mat_idx
        .and_then(|i| cm.materials.get(i))
        .map_or(&mp.default_mat_group, |c| &c.bind_group);
    pass.set_pipeline(pipes[usize::from(job.dbl)]);
    pass.set_bind_group(1, &r.draw_group, &[job.draw_idx * DRAW_STRIDE as u32]);
    if with_mat {
        pass.set_bind_group(3, bg, &[]);
    }
    pass.set_vertex_buffer(0, sm.vertex_buffer.slice(..));
    pass.set_index_buffer(sm.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..sm.index_count, 0, 0..1);
}
