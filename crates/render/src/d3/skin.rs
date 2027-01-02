use super::aov::CapturePass3d;
use super::cuts::Detail;
use super::models::{
    CachedMaterial3d, CachedSubmesh3d, LodView, MeshJob, ModelKey, ModelPipelines,
    MorphBaseVertices, compact_skin_vertex_layout, encode_qtangent_render, lod_draw_range,
    mesh_uniform,
};
use super::pieces::{PartJob, is_blended};
use super::pipelines::{DRAW_STRIDE, DrawUniform3d};
use super::sight::{Jobs, Sight};
use super::{BlendDraw, model_and_normal};
use crate::gpu::Gpu;
use assets3d::l3d2_morph::SparseMorphTarget;
use assets3d::l3d2_types::VertexFormatId;
use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::L3dVertexWords;
use game::d3::{DrawItem3d, DrawList3d, Mesh3dId};
use render_core::frame3d::{BoneMat3x4, DrawKind3d, Frame3d};
use render_core::view3d::{Box3, PosedBounds};
use std::collections::HashMap;
use std::mem::size_of;
use std::num::NonZeroU64;
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupEntry as Bge, BindGroupLayout, Buffer, BufferUsages as Usages,
    PipelineLayoutDescriptor, ShaderStages as Stages, TextureFormat,
};

pub const SKIN_WGSL: &str = concat!(
    include_str!("skin.wgsl"),
    "\n",
    include_str!("visibility.wgsl")
);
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

/// Blends sparse quantized morph targets into packed compact vertex bytes,
/// touching only `mt.entries` and re-encoding `qtangent` only for dirty vertices.
pub fn blend_sparse_morphs(
    base: &MorphBaseVertices,
    stride: usize,
    targets: &[SparseMorphTarget],
    active: &[(u16, f32)],
) -> Vec<u8> {
    let mut out = base.base_bytes.clone();
    let vcount = base.pos.len();
    if vcount == 0
        || stride < 20
        || out.len() < vcount * stride
        || base.normal.len() < vcount
        || base.tangent.len() < vcount
    {
        return out;
    }
    let mut dirty_bits = Vec::new();
    let mut frame_slot = Vec::new();
    let mut dirty_list = Vec::new();
    let mut dirty_frames: Vec<([f32; 3], [f32; 4])> = Vec::new();
    for &(ti, weight) in active {
        if !weight.is_finite() || weight.abs() <= 1e-6 {
            continue;
        }
        let Some(mt) = targets.get(usize::from(ti)) else {
            continue;
        };
        let finite_scale = |w: u32| {
            let v = f32::from_bits(w);
            if v.is_finite() { v } else { 0.0 }
        };
        let (ps, ns, ts) = (
            mt.pos_scale.map(finite_scale),
            mt.nrm_scale.map(finite_scale),
            mt.tan_scale.map(finite_scale),
        );
        let has_frame = ns != [0.0; 3] || ts != [0.0; 3];
        if has_frame && dirty_bits.is_empty() {
            dirty_bits.resize(vcount.div_ceil(64), 0u64);
            frame_slot.resize(vcount, u32::MAX);
        }
        for d in &mt.entries {
            let vi = d.vertex_index as usize;
            if vi >= vcount {
                continue;
            }
            let off = vi * stride;
            for (a, &scale) in ps.iter().enumerate() {
                if scale == 0.0 {
                    continue;
                }
                let p_off = off + a * 4;
                let cur = f32::from_le_bytes(out[p_off..p_off + 4].try_into().expect("4B pos"));
                let next = cur + f32::from(d.dpos[a]) * scale * weight;
                out[p_off..p_off + 4].copy_from_slice(&next.to_le_bytes());
            }
            let has_nrm = d.dnrm.is_some() && ns != [0.0; 3];
            let has_tan = d.dtan.is_some() && ts != [0.0; 3];
            if has_nrm || has_tan {
                let (word, mask) = (vi / 64, 1u64 << (vi % 64));
                let slot = if (dirty_bits[word] & mask) == 0 {
                    dirty_bits[word] |= mask;
                    let s = dirty_frames.len();
                    dirty_list.push(vi);
                    dirty_frames.push((base.normal[vi], base.tangent[vi]));
                    frame_slot[vi] = s as u32;
                    s
                } else {
                    frame_slot[vi] as usize
                };
                if has_nrm && let Some(dn) = d.dnrm {
                    for a in 0..3 {
                        dirty_frames[slot].0[a] += f32::from(dn[a]) * ns[a] * weight;
                    }
                }
                if has_tan && let Some(dt) = d.dtan {
                    for a in 0..3 {
                        dirty_frames[slot].1[a] += f32::from(dt[a]) * ts[a] * weight;
                    }
                }
            }
        }
    }
    for (slot, &vi) in dirty_list.iter().enumerate() {
        let (mut n, t) = dirty_frames[slot];
        let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if nl > 1e-6 {
            n = [n[0] / nl, n[1] / nl, n[2] / nl];
        }
        let qt = encode_qtangent_render(n, t);
        let q_off = vi * stride + 12;
        for (a, c) in qt.into_iter().enumerate() {
            out[q_off + a * 2..q_off + a * 2 + 2].copy_from_slice(&c.to_le_bytes());
        }
    }
    out
}

pub type MorphKey = (u32, usize, u16, usize);

pub struct MorphVbufEntry {
    pub weights: Vec<(u16, u32)>,
    pub buf: Buffer,
    pub last_used: u64,
}

pub type MorphVbufCache = HashMap<MorphKey, MorphVbufEntry>;

pub struct SkinnedPipelines {
    pub(super) crowd: super::crowd::Crowd,
    pub skin_draw_layout: BindGroupLayout,
    pub skin_buf: Buffer,
    pub skin_cap: usize,
    pub bound_draw_cap: usize,
    pub skin_draw_group: BindGroup,
    pub solid_cull: [wgpu::RenderPipeline; 2],
    pub solid_nocull: [wgpu::RenderPipeline; 2],
    pub blend_cull: [wgpu::RenderPipeline; 2],
    pub blend_nocull: [wgpu::RenderPipeline; 2],
    pub shadow_pipe: [wgpu::RenderPipeline; 2],
    pub aov_cull: [wgpu::RenderPipeline; 2],
    pub aov_nocull: [wgpu::RenderPipeline; 2],
    pub aov_wire: [wgpu::RenderPipeline; 2],
    pub morph_vbufs: MorphVbufCache,
    pub morph_epoch: u64,
}

pub(super) const SKIN_VERTEX_FORMATS: [VertexFormatId; 2] =
    [VertexFormatId::Skinned44, VertexFormatId::SkinnedUv1_52];

const fn skin_fmt_idx(fmt: VertexFormatId) -> Option<usize> {
    match fmt {
        VertexFormatId::Skinned44 => Some(0),
        VertexFormatId::SkinnedUv1_52 => Some(1),
        VertexFormatId::Static32 | VertexFormatId::StaticUv1_40 => None,
    }
}

/// How bones and morphs can move a part's vertices, from which comes a box around the part however it is posed.
#[derive(Clone, Debug, Default)]
pub struct PartMoves {
    bones: PosedBounds,
    /// How far each morph target moves any vertex along each axis at a weight of 1.
    morphs: Vec<[f32; 3]>,
}

impl PartMoves {
    pub(super) fn new(
        vertices: &[u8],
        format: VertexFormatId,
        morphs: &[SparseMorphTarget],
    ) -> PartMoves {
        let joints = match format {
            VertexFormatId::Skinned44 => 32,
            VertexFormatId::SkinnedUv1_52 => 40,
            VertexFormatId::Static32 | VertexFormatId::StaticUv1_40 => {
                return PartMoves::default();
            }
        };
        let vertices = vertices.chunks_exact(format.byte_stride()).map(|v| {
            let place = [0, 4, 8].map(|o| f32::from_le_bytes([v[o], v[o + 1], v[o + 2], v[o + 3]]));
            // The shader looks no further than the last bone it has.
            let joint = |k: usize| v[joints + k].min(MAX_SKIN_BONES as u8 - 1);
            let weight =
                |k: usize| u16::from_le_bytes([v[joints + 4 + 2 * k], v[joints + 5 + 2 * k]]);
            let weights = [0, 1, 2, 3].map(|k| f32::from(weight(k)) / 65_535.0);
            (place, [0, 1, 2, 3].map(joint), weights)
        });
        let far = |m: &SparseMorphTarget| {
            [0, 1, 2].map(|k| {
                let most = m.entries.iter().map(|e| f32::from(e.dpos[k]).abs());
                most.fold(0.0, f32::max) * f32::from_bits(m.pos_scale[k]).abs()
            })
        };
        PartMoves {
            bones: PosedBounds::new(vertices),
            morphs: morphs.iter().map(far).collect(),
        }
    }

    /// A box around the part in this pose, in the model's own space.
    pub(super) fn posed(&self, skin: &SkinUniform3d, active: &[(u16, f32)]) -> Box3 {
        let mut far = [0.0; 3];
        for &(target, weight) in active {
            let Some(most) = self.morphs.get(usize::from(target)) else {
                continue;
            };
            for k in 0..3 {
                // With room for the rounding of each step.
                far[k] += most[k] * weight.abs() * 1.0001;
            }
        }
        let bone = |joint: u8| {
            let at = usize::from(joint) * 3;
            [skin.bones[at], skin.bones[at + 1], skin.bones[at + 2]]
        };
        self.bones.posed(bone, far)
    }
}

/// One camera pass. A palette's remapping and bounds depend on the exact part.
/// Morph displacement varies independently, so only unmorphed draws share bounds.
type PoseKey = (ModelKey, usize, u32);
// Palette indices are dense within a frame. Store the first part for each
// common index directly. Sparse indices and other parts sharing that palette
// keep the full map key, so different meshes never reuse each other's bounds.
#[derive(Default)]
pub(super) struct PoseCache<T> {
    slots: Vec<Option<(ModelKey, usize, T)>>,
    other: HashMap<PoseKey, T>,
}

impl<T: Default> PoseCache<T> {
    pub(super) fn slot(&mut self, key: PoseKey) -> &mut T {
        let (mesh, part, palette) = key;
        let i = palette as usize;
        if i < 64 {
            if i >= self.slots.len() {
                self.slots.resize_with(i + 1, || None);
            }
            let entry = self.slots[i].get_or_insert_with(|| (mesh, part, T::default()));
            if (entry.0, entry.1) == (mesh, part) {
                return &mut entry.2;
            }
        }
        self.other.entry(key).or_default()
    }
}

#[derive(Default)]
pub(super) struct SkinBatch {
    // Generated entries cannot be evicted during this view. Retain the
    // last mesh to avoid an Arc clone and hash lookup on every actor.
    pub(super) last_rig: Option<(game::d3::RiggedMesh3d, ModelKey)>,
    // A hidden pose needs only its bounds. Promote it on first submission.
    poses: PoseCache<Option<(Option<u32>, Box3)>>,
    scratch: SkinUniform3d,
}

pub(super) struct PreparedSkin<'a> {
    pub around: Box3,
    source: SkinSource<'a>,
}

enum SkinSource<'a> {
    Uploaded(u32),
    Bounds(&'a mut SkinBatch, PoseKey, &'a [BoneMat3x4], &'a [u16]),
    Pending(&'a mut SkinBatch, Option<PoseKey>),
}

impl SkinBatch {
    /// Generated rigs have a single part and no morph targets. The same
    /// palette on another mesh can have completely different bounds.
    pub(super) fn rig_bounds(
        &mut self,
        mesh: &game::d3::RiggedMesh3d,
        palette: u32,
    ) -> Option<Box3> {
        let (previous, key) = self.last_rig.as_ref()?;
        if previous != mesh {
            return None;
        }
        self.poses
            .slot((*key, 0, palette))
            .map(|(_, bounds)| bounds)
    }

    pub fn prepare<'a>(
        &'a mut self,
        frame: &'a Frame3d,
        key: PoseKey,
        part: &'a CachedSubmesh3d,
        active: &[(u16, f32)],
    ) -> PreparedSkin<'a> {
        // Skeleton3d pads its morph list with zero weights even for an idle face.
        let share = frame.shared_skin_palettes
            && (part.morph_targets.is_empty() || active.iter().all(|&(_, w)| w == 0.0));
        if share && let Some((idx, around)) = *self.poses.slot(key) {
            #[cfg(feature = "crowd-profile")]
            crate::crowd_profile::record(|c| {
                c.hits += 1;
            });
            return PreparedSkin {
                around,
                source: match idx {
                    Some(i) => SkinSource::Uploaded(i),
                    None => SkinSource::Bounds(
                        self,
                        key,
                        frame
                            .skin_palettes
                            .get(key.2 as usize)
                            .map_or(&[], Vec::as_slice),
                        &part.bone_palette,
                    ),
                },
            };
        }
        let bones = frame
            .skin_palettes
            .get(key.2 as usize)
            .map_or(&[][..], Vec::as_slice);
        #[cfg(feature = "crowd-profile")]
        crate::crowd_profile::record(|c| {
            c.evaluations += 1;
            c.transforms += if part.bone_palette.is_empty() {
                bones.len()
            } else {
                part.bone_palette.len()
            }
            .min(MAX_SKIN_BONES);
        });
        self.scratch = build_skin_uniform(bones, &part.bone_palette);
        PreparedSkin {
            around: part.moves.posed(&self.scratch, active),
            source: SkinSource::Pending(self, share.then_some(key)),
        }
    }
}

impl PreparedSkin<'_> {
    pub fn hidden(self) {
        if let SkinSource::Pending(batch, Some(key)) = self.source {
            *batch.poses.slot(key) = Some((None, self.around));
        }
    }

    /// Only reserve GPU space after visibility is known. Culled draws drop the borrow.
    pub fn submit(self, skins: &mut Vec<SkinUniform3d>) -> u32 {
        match self.source {
            SkinSource::Uploaded(index) => index,
            SkinSource::Bounds(batch, key, bones, joints) => {
                let index = skins.len() as u32;
                skins.push(build_skin_uniform(bones, joints));
                *batch.poses.slot(key) = Some((Some(index), self.around));
                index
            }
            SkinSource::Pending(batch, key) => {
                let index = skins.len() as u32;
                if let Some(key) = key {
                    *batch.poses.slot(key) = Some((Some(index), self.around));
                }
                skins.push(batch.scratch);
                index
            }
        }
    }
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
            usage: super::crowd::usage(gpu),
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
        let vls = SKIN_VERTEX_FORMATS.map(|f| compact_skin_vertex_layout(f).expect("skinned fmt"));
        let mk = |c, b| {
            vls.clone()
                .map(|vl| super::make_solid_pipeline_v(dev, &pl, &sh, r.hdr_format, c, b, vl))
        };
        let sh_pl = depth_layout(dev, r, &skin_draw_layout);
        let back = Some(wgpu::Face::Back);
        let shadow_pipe = skin_shadow_pipes(dev, r, &skin_draw_layout, back);
        let mk_aov_one = |vs, topo, cull, cmp, dw, vl: wgpu::VertexBufferLayout<'static>| {
            let bufs = [Some(vl)];
            let aov_ds = wgpu::DepthStencilState {
                format: TextureFormat::Depth24Plus,
                depth_write_enabled: Some(dw),
                depth_compare: Some(cmp),
                stencil: Default::default(),
                bias: Default::default(),
            };
            let tgts = [Some(TextureFormat::Rgba8Unorm.into())];
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("d3_skin_aov"),
                layout: Some(&sh_pl),
                vertex: wgpu::VertexState {
                    module: &sh,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &bufs,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &sh,
                    entry_point: Some("fs_aov"),
                    compilation_options: Default::default(),
                    targets: &tgts,
                }),
                primitive: wgpu::PrimitiveState {
                    topology: topo,
                    cull_mode: cull,
                    front_face: wgpu::FrontFace::Ccw,
                    ..Default::default()
                },
                depth_stencil: Some(aov_ds),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let mk_aov = |vs, topo, cull, cmp, dw| {
            vls.clone()
                .map(|vl| mk_aov_one(vs, topo, cull, cmp, dw, vl))
        };
        use {wgpu::CompareFunction as Cf, wgpu::Face, wgpu::PrimitiveTopology as Pt};
        Self {
            crowd: Default::default(),
            skin_draw_layout,
            skin_buf,
            skin_cap,
            bound_draw_cap: r.draw_capacity,
            skin_draw_group,
            solid_cull: mk(Some(Face::Back), false),
            solid_nocull: mk(None, false),
            blend_cull: mk(Some(Face::Back), true),
            blend_nocull: mk(None, true),
            shadow_pipe,
            aov_cull: mk_aov("vs_aov", Pt::TriangleList, Some(Face::Back), Cf::Less, true),
            aov_nocull: mk_aov("vs_aov", Pt::TriangleList, None, Cf::Less, true),
            aov_wire: mk_aov("vs_aov_wire", Pt::LineList, None, Cf::LessEqual, false),
            morph_vbufs: HashMap::new(),
            morph_epoch: 1,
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
                usage: super::crowd::usage(gpu),
                mapped_at_creation: false,
            });
        }
        if resized || sp.bound_draw_cap != self.draw_capacity {
            sp.crowd.group = None;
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

    pub(super) fn pack_skinned(
        &mut self,
        gpu: &Gpu,
        curr_3d: &DrawList3d,
        f3d: &Frame3d,
        reduced_quality: bool,
        sight: &mut Sight,
        out: (
            &mut Vec<DrawUniform3d>,
            &mut Vec<(f32, BlendDraw)>,
            &mut Jobs<MeshJob>,
        ),
    ) -> (Jobs<SkinnedJob>, Vec<SkinUniform3d>) {
        let (draws, blend_draws, mesh_jobs) = out;
        let (mut jobs, mut skins) = (Jobs::new(), Vec::new());
        let mut batch = SkinBatch::default();
        let lod_view = LodView::new(f3d, reduced_quality);
        for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
            if let DrawKind3d::SkinnedMesh { mesh, .. } = inst.kind {
                self.ensure_model(gpu, mesh);
                self.ensure_skin_pipelines(gpu);
            }
        }
        for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
            let DrawKind3d::SkinnedMesh {
                mesh,
                group_mask,
                palette_index,
                morph_index,
            } = inst.kind
            else {
                continue;
            };
            let (Some(cm), Some(sp)) = (self.model_cache.get(mesh), self.skin_pipes.as_mut())
            else {
                continue;
            };
            let ov = match curr_3d.items()[inst.item_index as usize].2 {
                DrawItem3d::SkinnedMesh {
                    material_override, ..
                } => material_override,
                _ => None,
            };
            let (mm, nc) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
            let pal = f3d
                .skin_palettes
                .get(palette_index as usize)
                .map_or(&[][..], Vec::as_slice);
            let active_m = f3d
                .morph_batches
                .get(morph_index as usize)
                .map_or(&[][..], Vec::as_slice);
            for (si, sm) in cm.submeshes.iter().enumerate() {
                if sm.group < 64 && (group_mask & (1u64 << sm.group)) == 0 {
                    continue;
                }
                let mi = sm.material.map(usize::from);
                let cmat: Option<&CachedMaterial3d> = mi.and_then(|i| cm.materials.get(i));
                let (du, dbl, is_blend) =
                    mesh_uniform(mm, nc, cmat, ov, curr_3d.linear_model_factors());
                let bones = skin_fmt_idx(sm.vertex_format).map(|_| {
                    batch.prepare(
                        f3d,
                        (ModelKey::Packed(mesh), si, palette_index),
                        sm,
                        active_m,
                    )
                });
                let around = bones.as_ref().map_or(sm.around, |skin| skin.around);
                let mut shown = sight.shows(&around.placed(&mm), inst.cast_shadows && !is_blend);
                if is_blend && !shown.seen {
                    sight.hidden.push(inst.cam_space_z);
                }
                if shown.nowhere() {
                    continue;
                }
                let draw_idx = draws.len() as u32;
                draws.push(du);
                let Some(bones) = bones else {
                    let cuts = (&mut self.cuts, &self.streaming);
                    let detail = lod_view.detail((sm, is_blend), &mm, cuts, |place| {
                        shown.seen && sight.sees(place)
                    });
                    shown.seen &= !detail.is_empty();
                    let mj = MeshJob {
                        draw_idx,
                        mesh: ModelKey::Packed(mesh),
                        submesh: si,
                        detail,
                        mat: mi.map(|i| (mesh, i)),
                        dbl,
                    };
                    if is_blend {
                        blend_draws.push((inst.cam_space_z, BlendDraw::Mesh(mj)));
                    } else {
                        mesh_jobs.add(mj, shown);
                    }
                    continue;
                };
                let skin_idx = bones.submit(&mut skins);
                let morph_key = ensure_morph_vb(gpu, sp, inst.item_index, mesh, si, sm, active_m);
                let job = SkinnedJob {
                    draw_idx,
                    skin_idx,
                    morph_key,
                    mesh: ModelKey::Packed(mesh),
                    submesh: si,
                    lod_idx: lod_view.pick(sm, &mm, pal),
                    mat: mi.map(|i| (mesh, i)),
                    dbl,
                };
                if is_blend {
                    blend_draws.push((inst.cam_space_z, BlendDraw::Skinned(job)));
                } else {
                    jobs.add(job, shown);
                }
            }
        }
        (jobs, skins)
    }

    pub(super) fn finish_skin_frame(&mut self) {
        if let Some(sp) = self.skin_pipes.as_mut() {
            let epoch = sp.morph_epoch;
            sp.morph_vbufs.retain(|_, e| e.last_used == epoch);
            sp.morph_epoch = epoch.wrapping_add(1);
        }
    }

    #[expect(clippy::too_many_arguments)]
    pub(super) fn pack_skinned_aov(
        &mut self,
        gpu: &Gpu,
        curr_3d: &DrawList3d,
        f3d: &Frame3d,
        inst: &render_core::frame3d::Instance3d,
        du_base: DrawUniform3d,
        pass: CapturePass3d,
        sight: &mut Sight,
        draws: &mut Vec<DrawUniform3d>,
        skins: &mut Vec<SkinUniform3d>,
        m_jobs: &mut Vec<PartJob>,
        s_jobs: &mut Vec<SkinnedJob>,
    ) {
        let DrawKind3d::SkinnedMesh {
            mesh,
            group_mask,
            palette_index,
            morph_index,
        } = inst.kind
        else {
            return;
        };
        let (Some(cm), Some(sp)) = (self.model_cache.get(mesh), self.skin_pipes.as_mut()) else {
            return;
        };
        let ov = match curr_3d.items()[inst.item_index as usize].2 {
            DrawItem3d::SkinnedMesh {
                material_override, ..
            } => material_override,
            _ => None,
        };
        let lod_view = LodView::new(f3d, false);
        let force_lod0 = pass == CapturePass3d::Wireframe;
        let (mm, _) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
        let pal = f3d
            .skin_palettes
            .get(palette_index as usize)
            .map_or(&[][..], Vec::as_slice);
        let active_m = f3d
            .morph_batches
            .get(morph_index as usize)
            .map_or(&[][..], Vec::as_slice);
        for (si, sm) in cm.submeshes.iter().enumerate() {
            if sm.group < 64 && (group_mask & (1u64 << sm.group)) == 0 {
                continue;
            }
            let bones =
                skin_fmt_idx(sm.vertex_format).map(|_| build_skin_uniform(pal, &sm.bone_palette));
            let around = bones
                .as_ref()
                .map_or(sm.around, |skin| sm.moves.posed(skin, active_m));
            if !sight.shows(&around.placed(&mm), false).seen {
                continue;
            }
            let dbl = ov.map_or_else(
                || {
                    sm.material
                        .and_then(|mi| cm.materials.get(usize::from(mi)))
                        .is_some_and(|m| m.mat.double_sided)
                },
                |m| m.double_sided,
            );
            let draw_idx = draws.len() as u32;
            draws.push(du_base);
            let Some(bones) = bones else {
                let detail = if force_lod0 {
                    Detail::Level(0)
                } else {
                    let cuts = (&mut self.cuts, &self.streaming);
                    let whole = pass.shows_pieces() && is_blended(cm, si, ov);
                    lod_view.detail((sm, whole), &mm, cuts, |place| sight.sees(place))
                };
                m_jobs.push((draw_idx, ModelKey::Packed(mesh), si, dbl, detail));
                continue;
            };
            let skin_idx = skins.len() as u32;
            skins.push(bones);
            let morph_key = ensure_morph_vb(gpu, sp, inst.item_index, mesh, si, sm, active_m);
            s_jobs.push(SkinnedJob {
                draw_idx,
                skin_idx,
                morph_key,
                mesh: ModelKey::Packed(mesh),
                submesh: si,
                lod_idx: if force_lod0 {
                    0
                } else {
                    lod_view.pick(sm, &mm, pal)
                },
                mat: sm.material.map(|i| (mesh, usize::from(i))),
                dbl,
            });
        }
    }
}

pub(super) fn ensure_morph_vb(
    gpu: &Gpu,
    sp: &mut SkinnedPipelines,
    item_index: u32,
    mesh: Mesh3dId,
    si: usize,
    sm: &super::models::CachedSubmesh3d,
    active_m: &[(u16, f32)],
) -> Option<MorphKey> {
    let has_morph = !sm.morph_targets.is_empty()
        && active_m
            .iter()
            .any(|&(ti, w)| w.abs() > 1e-6 && usize::from(ti) < sm.morph_targets.len());
    if !has_morph {
        return None;
    }
    let key: MorphKey = (
        item_index,
        mesh.pack.blobs.as_ptr() as usize,
        mesh.index,
        si,
    );
    let base = sm.morph_base.as_ref()?;
    let wbits = || active_m.iter().map(|&(i, w)| (i, w.to_bits()));
    let need = base.base_bytes.len() as u64;
    if need == 0 {
        return None;
    }
    let epoch = sp.morph_epoch;
    if let Some(e) = sp.morph_vbufs.get_mut(&key)
        && e.weights.iter().copied().eq(wbits())
        && e.buf.size() >= need
    {
        e.last_used = epoch;
        return Some(key);
    }
    let bytes = blend_sparse_morphs(
        base,
        sm.vertex_format.byte_stride(),
        &sm.morph_targets,
        active_m,
    );
    if let Some(e) = sp.morph_vbufs.get_mut(&key)
        && e.buf.size() >= bytes.len() as u64
    {
        e.weights.clear();
        e.weights.extend(wbits());
        e.last_used = epoch;
        gpu.queue.write_buffer(&e.buf, 0, &bytes);
    } else {
        let buf = gpu.device.create_buffer_init(&BufferInitDescriptor {
            label: Some("d3_morph_vb"),
            contents: &bytes,
            usage: Usages::VERTEX | Usages::COPY_DST,
        });
        sp.morph_vbufs.insert(
            key,
            MorphVbufEntry {
                weights: wbits().collect(),
                buf,
                last_used: epoch,
            },
        );
    }
    Some(key)
}

#[derive(Clone, Copy)]
pub(super) struct SkinnedJob {
    pub draw_idx: u32,
    pub skin_idx: u32,
    pub morph_key: Option<MorphKey>,
    pub mesh: ModelKey,
    pub submesh: usize,
    pub lod_idx: usize,
    /// The packed model whose material it has, and which of its materials.
    pub mat: Option<(Mesh3dId, usize)>,
    pub dbl: bool,
}

/// For passes that need no more than a skinned model's place.
fn depth_layout(
    dev: &wgpu::Device,
    r: &super::Renderer3d,
    draw_layout: &BindGroupLayout,
) -> wgpu::PipelineLayout {
    dev.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("d3_skin_sh_pl"),
        bind_group_layouts: &[Some(&r.frame_layout), Some(draw_layout)],
        immediate_size: 0,
    })
}

/// The pipelines that draw skinned models into a shadow map.
pub(super) fn skin_shadow_pipes(
    dev: &wgpu::Device,
    r: &super::Renderer3d,
    draw_layout: &BindGroupLayout,
    cull: Option<wgpu::Face>,
) -> [wgpu::RenderPipeline; 2] {
    let shader = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("d3_skin_shadow"),
        source: wgpu::ShaderSource::Wgsl(SKIN_WGSL.into()),
    });
    let layout = depth_layout(dev, r, draw_layout);
    SKIN_VERTEX_FORMATS.map(|format| {
        let from = compact_skin_vertex_layout(format).expect("a format with bones");
        super::make_shadow_pipe_v(dev, &layout, (&shader, "vs_shadow"), from, cull)
    })
}

pub(super) fn draw_skinned_pass(
    r: &super::Renderer3d,
    pass: &mut wgpu::RenderPass<'_>,
    job: SkinnedJob,
    pipes: [&[wgpu::RenderPipeline; 2]; 2],
    with_mat: bool,
) {
    draw_skinned_geom(r, pass, job, pipes, with_mat, false, 1);
}

pub(super) fn draw_skinned_wire(
    r: &super::Renderer3d,
    pass: &mut wgpu::RenderPass<'_>,
    job: SkinnedJob,
    pipe: &[wgpu::RenderPipeline; 2],
) {
    draw_skinned_geom(r, pass, job, [pipe, pipe], false, true, 1);
}

pub(super) fn draw_skinned_geom(
    r: &super::Renderer3d,
    pass: &mut wgpu::RenderPass<'_>,
    job: SkinnedJob,
    pipes: [&[wgpu::RenderPipeline; 2]; 2],
    with_mat: bool,
    wire: bool,
    count: u32,
) {
    let (Some(cm), Some(mp), Some(sp)) = (
        r.uploaded(job.mesh),
        r.model_pipes.as_ref(),
        r.skin_pipes.as_ref(),
    ) else {
        return;
    };
    let sm = &cm.submeshes[job.submesh];
    let Some(fi) = skin_fmt_idx(sm.vertex_format) else {
        return;
    };
    let bg = job
        .mat
        .and_then(|(id, i)| r.model_cache.get(id)?.materials.get(i))
        .map_or(&mp.default_mat_group, |c| &c.bind_group);
    let vb = job
        .morph_key
        .and_then(|k| sp.morph_vbufs.get(&k))
        .map_or(&sm.vertex_buffer, |e| &e.buf);
    let instances = if count > 1 {
        let crowd = &sp.crowd;
        let variants = crowd.pipes[usize::from(r.lighting.active.is_some())]
            .as_ref()
            .expect("prepared crowd");
        pass.set_pipeline(&variants[usize::from(job.dbl)][fi]);
        pass.set_bind_group(
            1,
            crowd.group.as_ref().expect("crowd buffers"),
            &[job.draw_idx * DRAW_STRIDE as u32],
        );
        job.draw_idx..job.draw_idx + count
    } else {
        pass.set_pipeline(&pipes[usize::from(job.dbl)][fi]);
        pass.set_bind_group(
            1,
            &sp.skin_draw_group,
            &[
                job.draw_idx * DRAW_STRIDE as u32,
                job.skin_idx * SKIN_STRIDE as u32,
            ],
        );
        0..1
    };
    if with_mat {
        pass.set_bind_group(3, bg, &[]);
    }
    let (ib, range, ifmt) = if wire {
        let Some(eb) = sm.edge_buffer.as_ref() else {
            return;
        };
        if sm.edge_count == 0 {
            return;
        }
        (eb, 0..sm.edge_count, wgpu::IndexFormat::Uint32)
    } else {
        let Some(range) = lod_draw_range(sm, job.lod_idx) else {
            return;
        };
        (&sm.index_buffer, range, sm.index_format)
    };
    pass.set_vertex_buffer(0, vb.slice(..));
    pass.set_index_buffer(ib.slice(..), ifmt);
    pass.draw_indexed(range, 0, instances);
}

#[test]
fn shared_palette_slots_distinguish_mesh_part_and_sparse_indices() {
    use game::d3::{Mesh3dId, ModelPack};
    static PACK: ModelPack = ModelPack { blobs: &[] };
    let mesh = |index| ModelKey::Packed(Mesh3dId { pack: &PACK, index });
    let mut cache = PoseCache::<usize>::default();
    let keys = [
        (mesh(0), 0, 3),
        (mesh(1), 0, 3),
        (mesh(0), 1, 3),
        (mesh(0), 0, 64),
        (mesh(0), 0, u32::MAX),
    ];
    for (i, key) in keys.into_iter().enumerate() {
        *cache.slot(key) = i + 1;
    }
    for (i, key) in keys.into_iter().enumerate().rev() {
        assert_eq!(*cache.slot(key), i + 1);
    }
}
