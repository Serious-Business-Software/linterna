use super::cuts::Detail;
use super::pipelines::{DRAW_STRIDE, DrawUniform3d};
use super::sight::{Jobs, Sight, vertex_box};
use super::skin::PartMoves;
use super::subsurface;
use super::{BlendDraw, model_and_normal};
use crate::gpu::Gpu;
use assets3d::l3d2_meta::LodRange3d;
use assets3d::l3d2_morph::{SparseMorphDelta, SparseMorphTarget};
use assets3d::l3d2_types::{
    L3dSkinnedUv1Vertex, L3dSkinnedVertex, L3dStaticUv1Vertex, L3dStaticVertex, MipKind,
    VertexFormatId,
};
use assets3d::material::MaterialAsset3d;
use assets3d::model::ModelAsset3d;
use assets3d::morph::MorphTargetAsset3d;
use assets3d::subsurface::Subsurface3d;
use assets3d::verts::L3dVertexWords;
use bytemuck::Zeroable;
use fixed::Fx;
use game::d3::{AlphaMode3d, DrawItem3d, DrawList3d, Material3d, Mesh3dId, Shading3d};
use render_core::clusters3d::{ClusterTree, DetailView};
use render_core::frame3d::{BoneMat3x4, DrawKind3d, Frame3d};
use render_core::palette::srgb_to_linear;
use render_core::view3d::Box3;
use std::collections::{BTreeSet, HashMap};
use std::mem::size_of;
use std::sync::LazyLock;
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupEntry as Bge, BindGroupLayout, Buffer, BufferUsages as Usages,
    PipelineLayoutDescriptor, ShaderStages as Stages, TextureFormat, TextureView,
};

pub const PBR_TEXTURED_WGSL: &str = concat!(
    include_str!("pbr_textured.wgsl"),
    "\n",
    include_str!("visibility.wgsl")
);
pub const ALL_VERTEX_FORMATS: [VertexFormatId; 4] = [
    VertexFormatId::Static32,
    VertexFormatId::StaticUv1_40,
    VertexFormatId::Skinned44,
    VertexFormatId::SkinnedUv1_52,
];
const MIN_QW: f32 = 1.0 / 32767.0;

const fn vattr(
    shader_location: u32,
    offset: wgpu::BufferAddress,
    format: wgpu::VertexFormat,
) -> wgpu::VertexAttribute {
    wgpu::VertexAttribute {
        format,
        offset,
        shader_location,
    }
}

const MODEL_VERT_ATTRS: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4, 4 => Unorm8x4, 5 => Float32x2,
];
// Alias @location(4) (uv1) to uv0's offset on 1-UV formats so one WGSL shader handles both strides.
const STATIC32_ATTRS: [wgpu::VertexAttribute; 5] = [
    vattr(0, 0, wgpu::VertexFormat::Float32x3),
    vattr(1, 12, wgpu::VertexFormat::Snorm16x4),
    vattr(2, 20, wgpu::VertexFormat::Unorm8x4),
    vattr(3, 24, wgpu::VertexFormat::Float32x2),
    vattr(4, 24, wgpu::VertexFormat::Float32x2),
];
const STATIC_UV1_ATTRS: [wgpu::VertexAttribute; 5] = [
    vattr(0, 0, wgpu::VertexFormat::Float32x3),
    vattr(1, 12, wgpu::VertexFormat::Snorm16x4),
    vattr(2, 20, wgpu::VertexFormat::Unorm8x4),
    vattr(3, 24, wgpu::VertexFormat::Float32x2),
    vattr(4, 32, wgpu::VertexFormat::Float32x2),
];
const SKIN44_ATTRS: [wgpu::VertexAttribute; 7] = [
    vattr(0, 0, wgpu::VertexFormat::Float32x3),
    vattr(1, 12, wgpu::VertexFormat::Snorm16x4),
    vattr(2, 20, wgpu::VertexFormat::Unorm8x4),
    vattr(3, 24, wgpu::VertexFormat::Float32x2),
    vattr(4, 24, wgpu::VertexFormat::Float32x2),
    vattr(5, 32, wgpu::VertexFormat::Uint8x4),
    vattr(6, 36, wgpu::VertexFormat::Unorm16x4),
];
const SKIN_UV1_ATTRS: [wgpu::VertexAttribute; 7] = [
    vattr(0, 0, wgpu::VertexFormat::Float32x3),
    vattr(1, 12, wgpu::VertexFormat::Snorm16x4),
    vattr(2, 20, wgpu::VertexFormat::Unorm8x4),
    vattr(3, 24, wgpu::VertexFormat::Float32x2),
    vattr(4, 32, wgpu::VertexFormat::Float32x2),
    vattr(5, 40, wgpu::VertexFormat::Uint8x4),
    vattr(6, 44, wgpu::VertexFormat::Unorm16x4),
];

/// Legacy 72-byte `L3dVertexWords` layout kept for compatibility checks.
pub fn model_vertex_layout_3d() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<L3dVertexWords>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &MODEL_VERT_ATTRS,
    }
}

/// Compact Q-tangent layout for static, shadow, and AOV model pipelines.
pub const fn compact_model_vertex_layout(fmt: VertexFormatId) -> wgpu::VertexBufferLayout<'static> {
    let attributes: &'static [wgpu::VertexAttribute] = match fmt {
        VertexFormatId::Static32 | VertexFormatId::Skinned44 => &STATIC32_ATTRS,
        VertexFormatId::StaticUv1_40 | VertexFormatId::SkinnedUv1_52 => &STATIC_UV1_ATTRS,
    };
    wgpu::VertexBufferLayout {
        array_stride: fmt.byte_stride() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes,
    }
}

/// Compact Q-tangent layout for skinned model pipelines (`None` for static formats).
pub const fn compact_skin_vertex_layout(
    fmt: VertexFormatId,
) -> Option<wgpu::VertexBufferLayout<'static>> {
    let attributes: &'static [wgpu::VertexAttribute] = match fmt {
        VertexFormatId::Skinned44 => &SKIN44_ATTRS,
        VertexFormatId::SkinnedUv1_52 => &SKIN_UV1_ATTRS,
        VertexFormatId::Static32 | VertexFormatId::StaticUv1_40 => return None,
    };
    Some(wgpu::VertexBufferLayout {
        array_stride: fmt.byte_stride() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes,
    })
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let f = v.map(|x| if x.is_finite() { x } else { 0.0 });
    let len_sq = dot3(f, f);
    if len_sq.is_finite() && len_sq > 1e-16 {
        let inv = 1.0 / len_sq.sqrt();
        f.map(|c| c * inv)
    } else {
        fallback
    }
}

/// Encodes `(T, B_rh, N)` and handedness (`tangent[3]`) as a `Snorm16x4` Q-tangent matching
/// `devtools::models3d_qtangent::encode_qtangent` and the spec §5.3 WGSL decode.
pub fn encode_qtangent_render(normal: [f32; 3], tangent: [f32; 4]) -> [i16; 4] {
    let n = norm_or(normal, [0.0, 0.0, 1.0]);
    let raw_t = [tangent[0], tangent[1], tangent[2]].map(|x| if x.is_finite() { x } else { 0.0 });
    let proj = dot3(n, raw_t);
    let t_ortho = [
        raw_t[0] - n[0] * proj,
        raw_t[1] - n[1] * proj,
        raw_t[2] - n[2] * proj,
    ];
    let perp = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let t = norm_or(t_ortho, norm_or(cross3(perp, n), [1.0, 0.0, 0.0]));
    let b = cross3(n, t);
    let trace = t[0] + b[1] + n[2];
    let q_raw = if trace > 0.0 {
        [b[2] - n[1], n[0] - t[2], t[1] - b[0], trace + 1.0]
    } else if t[0] >= b[1] && t[0] >= n[2] {
        [
            1.0 + t[0] - b[1] - n[2],
            b[0] + t[1],
            n[0] + t[2],
            b[2] - n[1],
        ]
    } else if b[1] >= n[2] {
        [
            b[0] + t[1],
            1.0 + b[1] - t[0] - n[2],
            n[1] + b[2],
            n[0] - t[2],
        ]
    } else {
        [
            n[0] + t[2],
            n[1] + b[2],
            1.0 + n[2] - t[0] - b[1],
            t[1] - b[0],
        ]
    };
    let len_sq = q_raw.iter().map(|c| c * c).sum::<f32>();
    let mut q = if len_sq > 0.0 {
        q_raw.map(|c| c / len_sq.sqrt())
    } else {
        [0.0, 0.0, 0.0, 1.0]
    };
    let mirrored = tangent[3].is_finite() && tangent[3] < 0.0;
    if (q[3] < 0.0) != mirrored {
        q = q.map(|c| -c);
    }
    if q[3].abs() < MIN_QW {
        let xyz_len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
        let xyz_scale = if xyz_len > 1e-12 {
            (1.0 - MIN_QW * MIN_QW).max(0.0).sqrt() / xyz_len
        } else {
            0.0
        };
        q = [
            q[0] * xyz_scale,
            q[1] * xyz_scale,
            q[2] * xyz_scale,
            if mirrored { -MIN_QW } else { MIN_QW },
        ];
    }
    let mut out = q.map(|c| (c.clamp(-1.0, 1.0) * 32767.0).round() as i16);
    out[3] = if mirrored {
        out[3].min(-1)
    } else {
        out[3].max(1)
    };
    out
}

/// Packs legacy `L3dVertexWords` into compact Q-tangent vertex bytes for `fmt`.
pub fn pack_l3d1_vertices(verts: &[L3dVertexWords], fmt: VertexFormatId) -> Vec<u8> {
    let mut out = Vec::with_capacity(verts.len() * fmt.byte_stride());
    for v in verts {
        let qt =
            encode_qtangent_render(v.normal.map(f32::from_bits), v.tangent.map(f32::from_bits));
        let (color, joints) = (v.color_rgba8.to_le_bytes(), v.joints_u8x4.to_le_bytes());
        let weights = [
            (v.weights_unorm16x4[0] & 0xFFFF) as u16,
            (v.weights_unorm16x4[0] >> 16) as u16,
            (v.weights_unorm16x4[1] & 0xFFFF) as u16,
            (v.weights_unorm16x4[1] >> 16) as u16,
        ];
        match fmt {
            VertexFormatId::Static32 => {
                out.extend_from_slice(bytemuck::bytes_of(&L3dStaticVertex {
                    pos: v.pos,
                    qtangent: qt,
                    color,
                    uv0: v.uv0,
                }))
            }
            VertexFormatId::StaticUv1_40 => {
                out.extend_from_slice(bytemuck::bytes_of(&L3dStaticUv1Vertex {
                    pos: v.pos,
                    qtangent: qt,
                    color,
                    uv0: v.uv0,
                    uv1: v.uv1,
                }))
            }
            VertexFormatId::Skinned44 => {
                out.extend_from_slice(bytemuck::bytes_of(&L3dSkinnedVertex {
                    pos: v.pos,
                    qtangent: qt,
                    color,
                    uv0: v.uv0,
                    joints,
                    weights,
                }))
            }
            VertexFormatId::SkinnedUv1_52 => {
                out.extend_from_slice(bytemuck::bytes_of(&L3dSkinnedUv1Vertex {
                    pos: v.pos,
                    qtangent: qt,
                    color,
                    uv0: v.uv0,
                    uv1: v.uv1,
                    joints,
                    weights,
                }))
            }
        }
    }
    out
}

pub struct MorphBaseVertices {
    pub pos: Vec<[f32; 3]>,
    pub normal: Vec<[f32; 3]>,
    pub tangent: Vec<[f32; 4]>,
    pub base_bytes: Vec<u8>,
}

pub struct CachedSubmesh3d {
    pub vertex_buffer: Buffer,
    pub index_buffer: Buffer,
    pub index_format: wgpu::IndexFormat,
    pub edge_buffer: Option<Buffer>,
    pub vertex_count: u32,
    pub index_count: u32,
    pub lods: Vec<LodRange3d>,
    /// The middle of the part's vertices in the model's own space, where its level of detail is measured.
    pub center: [f32; 3],
    /// Around the part's vertices, before bones and morphs move them.
    pub around: Box3,
    pub edge_count: u32,
    pub vertex_format: VertexFormatId,
    pub material: Option<u16>,
    pub group: u8,
    pub bone_palette: Vec<u16>,
    pub morph_base: Option<MorphBaseVertices>,
    pub morph_targets: Vec<SparseMorphTarget>,
    /// How bones and morphs move the part.
    pub moves: PartMoves,
    /// What picks among the clusters of a large part.
    pub clusters: Option<ClusterTree>,
    /// What of it is loaded only when a camera needs it.
    pub streamed: Option<super::streaming::StreamedPart3d>,
}

pub struct CachedMaterial3d {
    pub mat: MaterialAsset3d,
    pub bind_group: BindGroup,
    pub two_ch_normal: bool,
    pub two_ch_mr: bool,
    /// For a material that light goes into.
    pub inside: Option<Subsurface3d>,
}

pub struct CachedModel3d {
    /// Why its clusters are not used.
    pub(super) damage: Option<String>,
    pub submeshes: Vec<CachedSubmesh3d>,
    pub materials: Vec<CachedMaterial3d>,
}

pub struct ModelPipelines {
    pub mat_layout: BindGroupLayout,
    pub solid_cull: [wgpu::RenderPipeline; 4],
    pub solid_nocull: [wgpu::RenderPipeline; 4],
    pub blend_cull: [wgpu::RenderPipeline; 4],
    pub blend_nocull: [wgpu::RenderPipeline; 4],
    pub shadow_pipe: [wgpu::RenderPipeline; 4],
    pub default_white: TextureView,
    pub default_normal: TextureView,
    pub sampler: wgpu::Sampler,
    pub default_mat_group: BindGroup,
}

#[derive(Default)]
pub struct ModelCache3d {
    entries: HashMap<(usize, u16), Option<CachedModel3d>>,
    messages: Vec<String>,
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

/// Linear light for each sRGB byte, since making the smaller levels of one texture asks millions of times.
pub(super) static LINEAR: LazyLock<[f32; 256]> =
    LazyLock::new(|| std::array::from_fn(|b| srgb_to_linear(b as u8)));

/// The next smaller version of a texture: each texel is the average of a 2 by 2 block.
pub(super) fn half_size(src: &[u8], w: u32, h: u32, kind: MipKind) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut dst = Vec::with_capacity((nw * nh * 4) as usize);
    let linear = &*LINEAR;
    let byte = |v: f32| (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    for y in 0..nh {
        for x in 0..nw {
            let block = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| {
                let (cx, cy) = ((x * 2 + dx).min(w - 1), (y * 2 + dy).min(h - 1));
                let i = ((cy * w + cx) * 4) as usize;
                [src[i], src[i + 1], src[i + 2], src[i + 3]]
            });
            let alpha: u32 = block.iter().map(|t| u32::from(t[3])).sum();
            let mean = |c: usize| {
                let sum: u32 = block.iter().map(|t| u32::from(t[c])).sum();
                ((sum + 2) / 4) as u8
            };
            let rgb = match kind {
                MipKind::Linear => [0, 1, 2].map(mean),
                MipKind::Normal => {
                    let n = [0, 1, 2].map(|c| {
                        let sum: f32 = block.iter().map(|t| f32::from(t[c])).sum();
                        sum / 510.0 - 1.0
                    });
                    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    if len > 1e-5 {
                        n.map(|v| byte(v / len * 0.5 + 0.5))
                    } else {
                        [128, 128, 255]
                    }
                }
                MipKind::Color | MipKind::CutOut => {
                    let weigh = kind == MipKind::CutOut && alpha > 0;
                    [0, 1, 2].map(|c| {
                        let part = |t: &[u8; 4]| {
                            let share = if weigh {
                                f32::from(t[3]) / alpha as f32
                            } else {
                                0.25
                            };
                            linear[usize::from(t[c])] * share
                        };
                        linear_to_srgb_u8(block.iter().map(part).sum())
                    })
                }
            };
            dst.extend_from_slice(&[rgb[0], rgb[1], rgb[2], mean(3)]);
        }
    }
    (nw, nh, dst)
}

pub fn upload_tex_2d(gpu: &Gpu, w: u32, h: u32, rgba: &[u8], fmt: TextureFormat) -> TextureView {
    upload_mipped(gpu, [w, h], rgba, fmt, MipKind::Linear)
}

fn upload_mipped(
    gpu: &Gpu,
    [w, h]: [u32; 2],
    rgba: &[u8],
    fmt: TextureFormat,
    kind: MipKind,
) -> TextureView {
    let (base_w, base_h) = (w.max(1), h.max(1));
    let mip_level_count = base_w.max(base_h).ilog2() + 1;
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
    let (mut cur_w, mut cur_h) = (base_w, base_h);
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
            let (nw, nh, next) = half_size(data, cur_w, cur_h, kind);
            (cur_w, cur_h, cur_owned) = (nw, nh, Some(next));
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
        let vls = ALL_VERTEX_FORMATS.map(compact_model_vertex_layout);
        let mk = |c, b| {
            vls.clone()
                .map(|vl| super::make_solid_pipeline_v(dev, &pl, &sh, r.hdr_format, c, b, vl))
        };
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
            shadow_pipe: model_shadow_pipes(dev, r, Some(wgpu::Face::Back)),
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

    pub fn get_mut(&mut self, id: Mesh3dId) -> Option<&mut CachedModel3d> {
        let key = (id.pack.blobs.as_ptr() as usize, id.index);
        self.entries.get_mut(&key).and_then(Option::as_mut)
    }

    pub(super) fn say(&mut self, message: String) {
        self.messages.push(message);
    }

    pub(super) fn take_messages(&mut self) -> Vec<String> {
        std::mem::take(&mut self.messages)
    }

    pub fn ensure(
        &mut self,
        gpu: &Gpu,
        pipes: &ModelPipelines,
        id: Mesh3dId,
    ) -> Option<&CachedModel3d> {
        let key = (id.pack.blobs.as_ptr() as usize, id.index);
        let messages = &mut self.messages;
        self.entries
            .entry(key)
            .or_insert_with(|| {
                let b = id.pack.blobs.get(usize::from(id.index))?;
                if b.starts_with(&assets3d::L3D2_MAGIC) {
                    let view = assets3d::L3dView::parse(b).ok()?;
                    let model = super::upload::upload_l3d2_model(gpu, pipes, &view);
                    let damage = model.as_ref().and_then(|m| m.damage.as_ref());
                    messages.extend(damage.map(|e| {
                        let index = id.index;
                        format!("model {index} of a pack {e}")
                    }));
                    model
                } else {
                    ModelAsset3d::decode_l3d(b)
                        .ok()
                        .map(|m| upload_model(gpu, pipes, &m))
                }
            })
            .as_ref()
    }
}

pub(super) fn gpu_buf(dev: &wgpu::Device, contents: &[u8], usage: Usages) -> Buffer {
    dev.create_buffer_init(&BufferInitDescriptor {
        label: Some("d3_model"),
        contents,
        usage,
    })
}

fn dense_to_sparse_morphs(targets: &[MorphTargetAsset3d], vcount: usize) -> Vec<SparseMorphTarget> {
    const EPS: f32 = 1e-5;
    let fin = |w: u32| {
        let v = f32::from_bits(w);
        if v.is_finite() { v } else { 0.0 }
    };
    let read = |arr: &[[u32; 3]], vi: usize| arr.get(vi).map_or([0.0; 3], |w| w.map(fin));
    let scale_of = |arr: &[[u32; 3]]| {
        let mut mx = [0.0f32; 3];
        for words in arr.iter().take(vcount) {
            for a in 0..3 {
                mx[a] = mx[a].max(fin(words[a]).abs());
            }
        }
        mx.map(|m| if m > EPS { m / 32767.0 } else { 0.0 })
    };
    let q3 = |v: [f32; 3], s: [f32; 3]| {
        [0, 1, 2].map(|a| {
            if s[a] == 0.0 {
                0
            } else {
                (v[a] / s[a]).round().clamp(-32767.0, 32767.0) as i16
            }
        })
    };
    targets
        .iter()
        .map(|mt| {
            let (ps, ns, ts) = (
                scale_of(&mt.pos_deltas),
                scale_of(&mt.normal_deltas),
                scale_of(&mt.tangent_deltas),
            );
            let mut entries = Vec::new();
            for vi in 0..vcount {
                let (dp, dn, dt) = (
                    read(&mt.pos_deltas, vi),
                    read(&mt.normal_deltas, vi),
                    read(&mt.tangent_deltas, vi),
                );
                if dp.into_iter().chain(dn).chain(dt).any(|c| c.abs() > EPS) {
                    entries.push(SparseMorphDelta {
                        vertex_index: vi as u32,
                        dpos: q3(dp, ps),
                        dnrm: (ns != [0.0; 3]).then(|| q3(dn, ns)),
                        dtan: (ts != [0.0; 3]).then(|| q3(dt, ts)),
                    });
                }
            }
            let sw = |s: [f32; 3]| {
                if entries.is_empty() {
                    [0; 3]
                } else {
                    s.map(f32::to_bits)
                }
            };
            SparseMorphTarget {
                name: mt.name.clone(),
                pos_scale: sw(ps),
                nrm_scale: sw(ns),
                tan_scale: sw(ts),
                entries,
            }
        })
        .collect()
}

fn upload_model(gpu: &Gpu, pipes: &ModelPipelines, m: &ModelAsset3d) -> CachedModel3d {
    let dev = &gpu.device;
    let mut tex_views: HashMap<(u32, MipKind), TextureView> = HashMap::new();
    let mut tex_for = |idx: Option<u32>, kind: MipKind| -> Option<TextureView> {
        let i = idx?;
        if let Some(v) = tex_views.get(&(i, kind)) {
            return Some(v.clone());
        }
        let t = m.textures.get(i as usize)?;
        let fmt = if matches!(kind, MipKind::Color | MipKind::CutOut) {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        };
        let v = upload_mipped(gpu, [t.width, t.height], &t.rgba, fmt, kind);
        tex_views.insert((i, kind), v.clone());
        Some(v)
    };
    let materials = m
        .materials
        .iter()
        .map(|mat| {
            let base_kind = if mat.alpha_mode == AlphaMode3d::Opaque {
                MipKind::Color
            } else {
                MipKind::CutOut
            };
            let bc = tex_for(mat.base_color_tex, base_kind)
                .unwrap_or_else(|| pipes.default_white.clone());
            let nm = tex_for(mat.normal_tex, MipKind::Normal)
                .unwrap_or_else(|| pipes.default_normal.clone());
            let mr = tex_for(mat.metallic_roughness_tex, MipKind::Linear)
                .unwrap_or_else(|| pipes.default_white.clone());
            let ao = tex_for(mat.occlusion_tex, MipKind::Linear)
                .unwrap_or_else(|| pipes.default_white.clone());
            let em = tex_for(mat.emissive_tex, MipKind::Color)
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
                two_ch_normal: false,
                two_ch_mr: false,
                inside: None,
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
            let is_skinned = sm.skin.is_some()
                || !sm.bone_palette.is_empty()
                || !sm.morph_targets.is_empty()
                || sm.vertices.iter().any(|v| v.weights_unorm16x4 != [0, 0]);
            let vertex_format = if is_skinned {
                VertexFormatId::SkinnedUv1_52
            } else {
                VertexFormatId::StaticUv1_40
            };
            let packed = pack_l3d1_vertices(&sm.vertices, vertex_format);
            let morph_targets = dense_to_sparse_morphs(&sm.morph_targets, sm.vertices.len());
            let morph_base = (!morph_targets.is_empty()).then(|| MorphBaseVertices {
                pos: sm
                    .vertices
                    .iter()
                    .map(|v| v.pos.map(f32::from_bits))
                    .collect(),
                normal: sm
                    .vertices
                    .iter()
                    .map(|v| v.normal.map(f32::from_bits))
                    .collect(),
                tangent: sm
                    .vertices
                    .iter()
                    .map(|v| v.tangent.map(f32::from_bits))
                    .collect(),
                base_bytes: packed.clone(),
            });
            CachedSubmesh3d {
                vertex_buffer: gpu_buf(dev, &packed, Usages::VERTEX),
                index_buffer: gpu_buf(dev, bytemuck::cast_slice(&sm.indices), Usages::INDEX),
                index_format: wgpu::IndexFormat::Uint32,
                // Keep L3D1 edge buffers eager for legacy d3_model_cache_upload parity.
                edge_buffer: Some(gpu_buf(dev, bytemuck::cast_slice(&edge_idx), Usages::INDEX)),
                vertex_count: sm.vertices.len() as u32,
                index_count: sm.indices.len() as u32,
                lods: vec![LodRange3d {
                    index_offset: 0,
                    index_count: sm.indices.len() as u32,
                    max_screen_error_px: 0,
                    min_distance_fx: Fx::ZERO,
                }],
                center: [0.0; 3],
                around: vertex_box(&packed, vertex_format.byte_stride()),
                edge_count: edge_idx.len() as u32,
                vertex_format,
                material: sm.material,
                group: sm.group,
                bone_palette: sm.bone_palette.clone(),
                morph_base,
                moves: PartMoves::new(&packed, vertex_format, &morph_targets),
                morph_targets,
                clusters: None,
                streamed: None,
            }
        })
        .collect();
    CachedModel3d {
        damage: None,
        submeshes,
        materials,
    }
}

/// Selects the coarsest non-empty LOD whose distance threshold is met at the current projection.
///
/// `proj_scale_px` is the camera focal length in pixels (`0.5 * viewport_h / tan(fov_y / 2)`),
/// normalized against a 720 px reference height; when `reduced_quality` is `true`, distance
/// thresholds scale by `0.6` so coarser LODs engage earlier.
pub fn select_lod_index(
    lods: &[LodRange3d],
    cam_dist: f32,
    proj_scale_px: f32,
    reduced_quality: bool,
) -> usize {
    if lods.len() <= 1 {
        return 0;
    }
    let scale = if proj_scale_px.is_finite() && proj_scale_px > 0.0 {
        720.0 / proj_scale_px.max(1.0)
    } else {
        1.0
    };
    let eff_dist = if cam_dist.is_finite() {
        cam_dist.abs().max(1e-3) * scale
    } else {
        0.0
    };
    let thresh_scale = if reduced_quality { 0.6 } else { 1.0 };
    let mut best = 0usize;
    for (i, lod) in lods.iter().enumerate() {
        if lod.index_count == 0 {
            continue;
        }
        let threshold = (lod.min_distance_fx.0 as f32 / 65536.0).max(0.0) * thresh_scale;
        if eff_dist >= threshold {
            best = i;
        }
    }
    best
}

/// What a frame's camera needs to choose levels of detail by size on screen.
#[derive(Clone, Copy)]
pub(super) struct LodView {
    proj_scale_px: f32,
    /// Under an orthographic camera, the distance at which a 720 px perspective camera shows things at the same size.
    /// The real distance changes nothing there.
    fixed_dist: Option<f32>,
    reduced_quality: bool,
    /// What clusters are picked by.
    pub(super) errors: DetailView,
}

impl LodView {
    pub fn new(f3d: &Frame3d, reduced_quality: bool) -> Self {
        let (cvp, crot) = (f3d.camera_view_proj, f3d.camera_rot);
        let p11: f32 = (0..4).map(|k| cvp[k][1] * crot[1][k]).sum();
        // Pixels per unit: at distance 1 in perspective, at any distance when orthographic.
        let px = 0.5 * f3d.viewport_px[3] as f32 * p11.abs();
        let orthographic = cvp[3][3] > 0.5;
        Self {
            proj_scale_px: if orthographic || px <= 0.0 { 720.0 } else { px },
            fixed_dist: orthographic.then_some(720.0 / px),
            reduced_quality,
            errors: DetailView::new(
                &cvp,
                [f3d.viewport_px[2], f3d.viewport_px[3]].map(|v| v as f32),
                // As for whole versions, whose distances shrink to this share.
                if reduced_quality { 1.0 / 0.6 } else { 1.0 },
            ),
        }
    }

    pub(super) fn orthographic(&self) -> bool {
        self.fixed_dist.is_some()
    }

    /// The level of `sm` to draw with the camera-relative `model` matrix, its bones posed by `palette`.
    pub fn pick(
        &self,
        sm: &CachedSubmesh3d,
        model: &[[f32; 4]; 4],
        palette: &[BoneMat3x4],
    ) -> usize {
        self.pick_with_stretch(sm, model, palette, &mut None)
    }

    /// The caller may share the stretch across instances of this exact
    /// part and pose within one view. Model scale remains per instance.
    pub(super) fn pick_with_stretch(
        &self,
        sm: &CachedSubmesh3d,
        model: &[[f32; 4]; 4],
        palette: &[BoneMat3x4],
        cached: &mut Option<f32>,
    ) -> usize {
        if sm.lods.len() <= 1 {
            return 0;
        }
        let len = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let longest = |f: &dyn Fn(usize) -> [f32; 3]| (0..3).map(|c| len(f(c))).fold(0.0, f32::max);
        let (mut at, mut scale) = (sm.center, longest(&|c| [0, 1, 2].map(|r| model[c][r])));
        // Keep the original accumulation order without allocating a bone list per part.
        let direct = sm.bone_palette.is_empty();
        let used = palette
            .iter()
            .take(if direct { palette.len() } else { 0 })
            .chain(
                sm.bone_palette
                    .iter()
                    .filter_map(|&b| palette.get(usize::from(b))),
            );
        // Orthographic distance ignores translations. Only the largest bone
        // stretch matters, so avoid averaging 12 matrix lanes per bone.
        if let Some(dist) = self.fixed_dist {
            let stretch = *cached.get_or_insert_with(|| {
                used.map(|bone| longest(&|c| [0, 1, 2].map(|r| bone[r][c])))
                    .reduce(f32::max)
                    .unwrap_or(1.0)
            });
            return select_lod_index(
                &sm.lods,
                dist / (scale * stretch),
                self.proj_scale_px,
                self.reduced_quality,
            );
        }
        let count = used.clone().count();
        if count != 0 {
            let mut m = [[0.0f32; 4]; 3];
            let mut stretch = 0.0f32;
            for bone in used {
                for (sum, v) in m.iter_mut().flatten().zip(bone.iter().flatten()) {
                    *sum += v / count as f32;
                }
                stretch = stretch.max(longest(&|c| [0, 1, 2].map(|r| bone[r][c])));
            }
            scale *= stretch;
            at = m.map(|r| r[0] * at[0] + r[1] * at[1] + r[2] * at[2] + r[3]);
        }
        let p = [0, 1, 2]
            .map(|r| model[0][r] * at[0] + model[1][r] * at[1] + model[2][r] * at[2] + model[3][r]);
        let dist = self.fixed_dist.unwrap_or_else(|| len(p)) / scale;
        select_lod_index(&sm.lods, dist, self.proj_scale_px, self.reduced_quality)
    }
}

pub(super) fn lod_draw_range(sm: &CachedSubmesh3d, lod_idx: usize) -> Option<std::ops::Range<u32>> {
    let (start, count) = match sm.lods.get(lod_idx) {
        Some(l) if l.index_count > 0 => (l.index_offset, l.index_count),
        _ => (0, sm.index_count),
    };
    if count == 0 {
        return None;
    }
    Some(start..start.checked_add(count)?)
}

/// Which uploaded model a draw is of.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum ModelKey {
    Packed(Mesh3dId),
    Generated(super::generated::GeneratedKey),
    Field(super::fields::FieldKey, [u32; 3]),
    Blob(super::blobs::BlobKey),
}

#[derive(Clone, Copy)]
pub(super) struct MeshJob {
    pub draw_idx: u32,
    pub mesh: ModelKey,
    pub submesh: usize,
    pub detail: Detail,
    /// The packed model whose material it has, and which of its materials.
    pub mat: Option<(Mesh3dId, usize)>,
    pub dbl: bool,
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
    linear_factors: bool,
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
        // GLB and L3D store linear factors as UNORM8. Game overrides and legacy
        // assets use sRGB. Texture sampling handles its own conversion.
        let factor = |c: game::Rgba, strength: f32| {
            if !linear_factors {
                return lin4(c, strength);
            }
            [
                byte(c.r) * strength,
                byte(c.g) * strength,
                byte(c.b) * strength,
                byte(c.a),
            ]
        };
        (
            factor(cm.base_color, 1.0),
            factor(cm.emissive, fx(cm.emissive_strength)),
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
    let mut du = DrawUniform3d {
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
            f32::from(cmat.is_some_and(|c| c.mat.normal_tex.is_some() && c.two_ch_normal)),
            f32::from(cmat.is_some_and(|c| c.mat.metallic_roughness_tex.is_some() && c.two_ch_mr)),
        ],
        ..DrawUniform3d::zeroed()
    };
    // Another material in its place is not this one.
    if let (None, Some(inside)) = (ov, cmat.and_then(|c| c.inside)) {
        subsurface::into_uniform(&mut du, &inside);
    }
    (du, dbl, alpha == AlphaMode3d::Blend)
}

impl super::Renderer3d {
    pub(super) fn uploaded(&self, key: ModelKey) -> Option<&CachedModel3d> {
        match key {
            ModelKey::Packed(id) => self.model_cache.get(id),
            ModelKey::Generated(key) => self.generated.get(key),
            ModelKey::Field(key, block) => self.fields.get(key, block),
            ModelKey::Blob(key) => self.blobs.get(key),
        }
    }

    pub(super) fn pack_meshes(
        &mut self,
        gpu: &Gpu,
        curr_3d: &DrawList3d,
        f3d: &Frame3d,
        reduced_quality: bool,
        sight: &mut Sight,
        (draws, blend_draws): (&mut Vec<DrawUniform3d>, &mut Vec<(f32, BlendDraw)>),
    ) -> Jobs<MeshJob> {
        let mut jobs = Jobs::new();
        let lod_view = LodView::new(f3d, reduced_quality);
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
                let sm = &cm.submeshes[si];
                let mi = sm.material.map(usize::from);
                let (du, dbl, is_blend) = mesh_uniform(
                    mm,
                    nc,
                    mi.and_then(|i| cm.materials.get(i)),
                    ov,
                    curr_3d.linear_model_factors(),
                );
                let mut shown = sight.shows(&sm.around.placed(&mm), inst.cast_shadows && !is_blend);
                if is_blend && !shown.seen {
                    sight.hidden.push(inst.cam_space_z);
                }
                if shown.nowhere() {
                    continue;
                }
                let choice = (&mut self.cuts, &self.streaming);
                let detail = lod_view.detail((sm, is_blend), &mm, choice, |place| {
                    shown.seen && sight.sees(place)
                });
                shown.seen &= !detail.is_empty();
                if let Detail::Level(_) = detail {
                    shown = shown.of(inst.item_index);
                }
                let job = MeshJob {
                    draw_idx: draws.len() as u32,
                    mesh: ModelKey::Packed(mesh),
                    submesh: si,
                    detail,
                    mat: mi.map(|i| (mesh, i)),
                    dbl,
                };
                draws.push(du);
                if is_blend {
                    blend_draws.push((inst.cam_space_z, BlendDraw::Mesh(job)));
                } else {
                    jobs.add(job, shown);
                }
            }
        }
        jobs
    }
}

/// The pipelines that draw models into a shadow map.
pub(super) fn model_shadow_pipes(
    dev: &wgpu::Device,
    r: &super::Renderer3d,
    cull: Option<wgpu::Face>,
) -> [wgpu::RenderPipeline; 4] {
    let shader = super::pipelines::shadow_shader(dev);
    ALL_VERTEX_FORMATS.map(|format| {
        let (layout, from) = (&r.pipeline_layout, compact_model_vertex_layout(format));
        super::make_shadow_pipe_v(dev, layout, (&shader, "vs_main"), from, cull)
    })
}

pub(super) fn draw_mesh_pass(
    r: &super::Renderer3d,
    pass: &mut wgpu::RenderPass<'_>,
    job: MeshJob,
    pipes: [&[wgpu::RenderPipeline; 4]; 2],
    with_mat: bool,
) {
    let (Some(cm), Some(mp)) = (r.uploaded(job.mesh), r.model_pipes.as_ref()) else {
        return;
    };
    let sm = &cm.submeshes[job.submesh];
    let bg = job
        .mat
        .and_then(|(id, i)| r.model_cache.get(id)?.materials.get(i))
        .map_or(&mp.default_mat_group, |c| &c.bind_group);
    pass.set_pipeline(&pipes[usize::from(job.dbl)][sm.vertex_format as usize]);
    pass.set_bind_group(1, &r.draw_group, &[job.draw_idx * DRAW_STRIDE as u32]);
    if with_mat {
        pass.set_bind_group(3, bg, &[]);
    }
    r.draw_part(pass, sm, job.detail);
}
