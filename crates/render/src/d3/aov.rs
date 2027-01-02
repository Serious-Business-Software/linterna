//! Diagnostic 3D AOV capture types, portable WGSL shader, pipelines, and readback decoders.

use super::Renderer3d;
use super::cuts::Detail;
use super::models::{LodView, ModelKey};
use super::pieces::{PartJob, is_blended};
use super::pipelines::{CameraUniform3d, DRAW_STRIDE, DrawUniform3d, vertex_layout_3d};
use super::skin::{draw_skinned_pass, draw_skinned_wire};
use super::{BlendDraw, model_and_normal, ops, set_vp};
use crate::gpu::Gpu;
use crate::readback::RgbaImage;
use bytemuck::Zeroable;
use game::d3::{DrawList3d, Projection3d};
use render_core::frame3d::{DrawKind3d, build_frames_3d};
use render_core::view3d::Box3;
use wgpu::{
    DepthStencilState, Face, LoadOp, PrimitiveTopology, RenderPassColorAttachment,
    RenderPassDepthStencilAttachment, TextureFormat,
};

pub const AOV_3D_WGSL: &str = r#"
struct CameraUniform { view_proj: mat4x4<f32>, cam_rot: mat4x4<f32>, params: vec4<f32> }
struct DrawUniform {
    model: mat4x4<f32>,
    normal_cols: array<vec4<f32>, 3>,
    base_color: vec4<f32>,
    emissive: vec4<f32>,
    params: vec4<f32>,
}
@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(1) @binding(0) var<uniform> draw: DrawUniform;
struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) edge: f32,
    @location(3) @interpolate(flat) id: vec4<f32>,
}
fn decode_qtangent_n(q: vec4<f32>) -> vec3<f32> {
    let qn = normalize(q);
    return vec3<f32>(
        2.0 * (qn.x * qn.z + qn.w * qn.y),
        2.0 * (qn.y * qn.z - qn.w * qn.x),
        1.0 - 2.0 * (qn.x * qn.x + qn.y * qn.y),
    );
}
@vertex
fn vs_main(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>) -> VsOut {
    let wp = draw.model * vec4<f32>(pos, 1.0);
    let n = draw.normal_cols[0].xyz * normal.x
        + draw.normal_cols[1].xyz * normal.y
        + draw.normal_cols[2].xyz * normal.z;
    return VsOut(cam.view_proj * wp, wp.xyz, normalize(n), 0.0, draw.emissive);
}
@vertex
fn vs_model_main(@location(0) pos: vec3<f32>, @location(1) qtangent: vec4<f32>) -> VsOut {
    let wp = draw.model * vec4<f32>(pos, 1.0);
    let normal = decode_qtangent_n(qtangent);
    let n = draw.normal_cols[0].xyz * normal.x
        + draw.normal_cols[1].xyz * normal.y
        + draw.normal_cols[2].xyz * normal.z;
    return VsOut(cam.view_proj * wp, wp.xyz, normalize(n), 0.0, draw.emissive);
}
@vertex
fn vs_wire(@location(0) pos: vec3<f32>) -> VsOut {
    let wp = draw.model * vec4<f32>(pos, 1.0);
    let nudged = wp.xyz + cam.cam_rot[2].xyz * min(0.002 * max(length(wp.xyz), 1.0), 0.02);
    return VsOut(cam.view_proj * vec4<f32>(nudged, 1.0), wp.xyz, vec3<f32>(0.0, 0.0, 1.0), 1.0, draw.emissive);
}
struct Actor {
    @location(4) x: vec4<f32>, @location(5) y: vec4<f32>,
    @location(6) z: vec4<f32>, @location(7) origin: vec4<f32>,
    @location(8) nx: vec4<f32>, @location(9) ny: vec4<f32>,
    @location(10) nz: vec4<f32>, @location(11) id: vec4<f32>,
}
@vertex
fn vs_instances(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, a: Actor) -> VsOut {
    let wp = mat4x4<f32>(a.x,a.y,a.z,a.origin) * vec4<f32>(pos, 1.0);
    let n = a.nx.xyz * normal.x + a.ny.xyz * normal.y + a.nz.xyz * normal.z;
    return VsOut(cam.view_proj * wp, wp.xyz, normalize(n), 0.0, a.id);
}
@vertex
fn vs_edges(@location(0) pos: vec3<f32>, a: Actor) -> VsOut {
    let wp = mat4x4<f32>(a.x,a.y,a.z,a.origin) * vec4<f32>(pos, 1.0);
    let nudged = wp.xyz + cam.cam_rot[2].xyz * min(0.002 * max(length(wp.xyz), 1.0), 0.02);
    return VsOut(cam.view_proj * vec4<f32>(nudged, 1.0), wp.xyz, vec3<f32>(0.0, 0.0, 1.0), 1.0, a.id);
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let mode = cam.params.x;
    if (mode < 0.5) {
        let d = -dot(cam.cam_rot[2].xyz, in.world_pos);
        let t = clamp((d - cam.params.y) / max(cam.params.z - cam.params.y, 1e-5), 0.0, 1.0);
        let v = u32(floor(t * 16777215.0 + 0.5));
        return vec4<f32>(
            f32((v >> 16u) & 255u) / 255.0,
            f32((v >> 8u) & 255u) / 255.0,
            f32(v & 255u) / 255.0,
            1.0,
        );
    }
    if (mode < 1.5) { return vec4<f32>(normalize(in.world_n) * 0.5 + 0.5, 1.0); }
    if (mode < 2.5) { return in.id; }
    return select(vec4<f32>(0.0, 0.0, 0.0, 1.0), vec4<f32>(1.0), in.edge > 0.5);
}
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapturePass3d {
    Color,
    Depth,
    WorldNormal,
    ObjectId,
    Wireframe,
    /// Each cluster of a large mesh in a color of its own, [`super::cluster_rgb`]. What is not in clusters is gray.
    Clusters,
    /// How much detail each part and each cluster is drawn with, in the colors of [`super::detail_level_rgb`]. What has
    /// only one version is gray.
    DetailLevels,
}

pub struct DepthReadback {
    pub image: RgbaImage,
    pub depth_metres: Vec<f32>,
    pub near: f32,
    pub far: f32,
}

pub struct IdReadback {
    pub image: RgbaImage,
    pub ids: Vec<Option<u32>>,
}

pub fn draw_id_to_rgb(id: u32) -> [u8; 3] {
    let mut h = id.wrapping_mul(0x9E37_79B1);
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    [
        ((h >> 16) as u8) | 0x20,
        ((h >> 8) as u8) | 0x20,
        (h as u8) | 0x20,
    ]
}

pub fn cam_near_far(list: &DrawList3d) -> (f32, f32) {
    let fx = |v: fixed::Fx| v.0 as f32 / 65536.0;
    match list.cameras().first().map(|c| c.projection) {
        Some(Projection3d::Perspective { near, far, .. }) => {
            let n = fx(near).max(1e-3);
            (n, fx(far).max(n + 1e-2))
        }
        Some(Projection3d::Orthographic { near, far, .. }) => {
            let n = fx(near);
            (n, fx(far).max(n + 1e-2))
        }
        None => (0.1, 200.0),
    }
}

pub fn decode_depth(image: RgbaImage, near: f32, far: f32) -> DepthReadback {
    let span = far - near;
    let depth_metres = image
        .pixels
        .chunks_exact(4)
        .map(|p| {
            if p[3] == 0 {
                far
            } else {
                let v = (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2]);
                near + (v as f32 / 16_777_215.0) * span
            }
        })
        .collect();
    DepthReadback {
        image,
        depth_metres,
        near,
        far,
    }
}

pub fn decode_ids(mut image: RgbaImage, list: &DrawList3d) -> IdReadback {
    let items = list.items();
    let mut ids = Vec::with_capacity(image.pixels.len() / 4);
    for p in image.pixels.chunks_exact_mut(4) {
        if p[3] == 0 {
            ids.push(None);
        } else {
            let idx = u32::from(p[0]) | (u32::from(p[1]) << 8) | (u32::from(p[2]) << 16);
            let id = items.get(idx as usize).map(|e| e.0);
            ids.push(id);
            if let Some(id) = id {
                let [r, g, b] = draw_id_to_rgb(id);
                (p[0], p[1], p[2], p[3]) = (r, g, b, 255);
            }
        }
    }
    IdReadback { image, ids }
}

// Reuse the draw upload as an instance stream. Skip base_color before emissive.
const fn actor_attributes() -> [wgpu::VertexAttribute; 8] {
    let mut a = wgpu::vertex_attr_array![4=>Float32x4,5=>Float32x4,6=>Float32x4,7=>Float32x4,8=>Float32x4,9=>Float32x4,10=>Float32x4,11=>Float32x4];
    a[7].offset = std::mem::offset_of!(DrawUniform3d, emissive) as u64;
    a
}
const ACTOR_ATTRIBUTES: [wgpu::VertexAttribute; 8] = actor_attributes();
pub struct AovPipelines {
    instances: Option<[wgpu::RenderPipeline; 3]>,
    pub solid_cull: wgpu::RenderPipeline,
    pub solid_nocull: wgpu::RenderPipeline,
    pub wire: wgpu::RenderPipeline,
    pub model_cull: [wgpu::RenderPipeline; 4],
    pub model_nocull: [wgpu::RenderPipeline; 4],
    pub model_wire: [wgpu::RenderPipeline; 4],
}

impl AovPipelines {
    pub fn new(dev: &wgpu::Device, layout: &wgpu::PipelineLayout) -> Self {
        let sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_aov"),
            source: wgpu::ShaderSource::Wgsl(AOV_3D_WGSL.into()),
        });
        let mk = |vs, topo, cull, cmp, dw, vb: wgpu::VertexBufferLayout<'static>| {
            let ds = DepthStencilState {
                format: TextureFormat::Depth24Plus,
                depth_write_enabled: Some(dw),
                depth_compare: Some(cmp),
                stencil: Default::default(),
                bias: Default::default(),
            };
            let batch = matches!(vs, "vs_instances" | "vs_edges");
            let actor = wgpu::VertexBufferLayout {
                array_stride: DRAW_STRIDE,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &ACTOR_ATTRIBUTES,
            };
            let (bufs, tgts) = (
                [Some(vb), Some(actor)],
                [Some(TextureFormat::Rgba8Unorm.into())],
            );
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("d3_aov_pipe"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &sh,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &bufs[..if batch { 2 } else { 1 }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &sh,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &tgts,
                }),
                primitive: wgpu::PrimitiveState {
                    topology: topo,
                    cull_mode: cull,
                    front_face: wgpu::FrontFace::Ccw,
                    ..Default::default()
                },
                depth_stencil: Some(ds),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        use {PrimitiveTopology as Pt, wgpu::CompareFunction as Cf};
        let vl = vertex_layout_3d();
        let mvls =
            super::models::ALL_VERTEX_FORMATS.map(super::models::compact_model_vertex_layout);
        let limits = dev.limits();
        let supported = limits.max_vertex_attributes >= 12
            && limits.max_vertex_buffers >= 2
            && u64::from(limits.max_vertex_buffer_array_stride) >= DRAW_STRIDE;
        Self {
            instances: supported.then(|| {
                [
                    mk(
                        "vs_instances",
                        Pt::TriangleList,
                        Some(Face::Back),
                        Cf::Less,
                        true,
                        vl.clone(),
                    ),
                    mk(
                        "vs_instances",
                        Pt::TriangleList,
                        None,
                        Cf::Less,
                        true,
                        vl.clone(),
                    ),
                    mk(
                        "vs_edges",
                        Pt::LineList,
                        None,
                        Cf::LessEqual,
                        false,
                        vl.clone(),
                    ),
                ]
            }),
            solid_cull: mk(
                "vs_main",
                Pt::TriangleList,
                Some(Face::Back),
                Cf::Less,
                true,
                vl.clone(),
            ),
            solid_nocull: mk(
                "vs_main",
                Pt::TriangleList,
                None,
                Cf::Less,
                true,
                vl.clone(),
            ),
            wire: mk("vs_wire", Pt::LineList, None, Cf::LessEqual, false, vl),
            model_cull: mvls.clone().map(|mvl| {
                mk(
                    "vs_model_main",
                    Pt::TriangleList,
                    Some(Face::Back),
                    Cf::Less,
                    true,
                    mvl,
                )
            }),
            model_nocull: mvls
                .clone()
                .map(|mvl| mk("vs_model_main", Pt::TriangleList, None, Cf::Less, true, mvl)),
            model_wire: mvls
                .map(|mvl| mk("vs_wire", Pt::LineList, None, Cf::LessEqual, false, mvl)),
        }
    }
}

type ShapeJob = (u32, game::d3::Primitive3d, bool);

fn adjacent(a: &ShapeJob, b: &ShapeJob) -> bool {
    a.0 + 1 == b.0 && a.1 == b.1 && a.2 == b.2
}

impl Renderer3d {
    fn diagnostic_runs(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        jobs: &[ShapeJob],
        pipes: &[wgpu::RenderPipeline; 3],
        edges: bool,
    ) {
        pass.set_vertex_buffer(1, self.draw_buf.slice(..));
        pass.set_bind_group(1, &self.draw_group, &[0]);
        for run in jobs.chunk_by(adjacent) {
            let (first, shape, dbl) = run[0];
            let mesh = &self.primitives[&shape];
            let (index, count) = if edges {
                (&mesh.edge_buffer, mesh.edge_count)
            } else {
                (&mesh.index_buffer, mesh.index_count)
            };
            pass.set_pipeline(&pipes[if edges { 2 } else { usize::from(dbl) }]);
            pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
            pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..count, 0, first..first + run.len() as u32);
            #[cfg(feature = "crowd-profile")]
            if run.len() > 1 {
                crate::crowd_profile::record(|c| c.diagnostic_instances += run.len());
            }
        }
    }

    pub fn ensure_aov(&mut self, gpu: &Gpu) -> &AovPipelines {
        self.aov
            .get_or_insert_with(|| AovPipelines::new(&gpu.device, &self.pipeline_layout))
    }

    pub(crate) fn render_aov(
        &mut self,
        gpu: &Gpu,
        list_3d: &DrawList3d,
        target: &wgpu::TextureView,
        size: [u32; 2],
        pass_kind: CapturePass3d,
    ) {
        use CapturePass3d as P;
        let (mode, cc) = match pass_kind {
            P::Depth => (0.0, [1.0, 1.0, 1.0, 0.0]),
            P::WorldNormal => (1.0, [0.0; 4]),
            P::ObjectId | P::Clusters | P::DetailLevels => (2.0, [0.0; 4]),
            P::Wireframe => (3.0, [0.0, 0.0, 0.0, 1.0]),
            P::Color => return,
        };
        crate::compose::fill(gpu, target, cc);
        let (near, far) = cam_near_far(list_3d);
        let id_col = |idx: u32| [0, 8, 16].map(|s| ((idx >> s) & 255) as f32 / 255.0);
        self.views.stats = Default::default();
        let frames = build_frames_3d(list_3d, list_3d, 1.0, size);
        self.begin_blob_frame(list_3d, &frames);
        self.stream(gpu, list_3d, &frames, false);
        for f3d in frames {
            for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
                match inst.kind {
                    DrawKind3d::Mesh { mesh, .. } => {
                        self.ensure_model(gpu, mesh);
                    }
                    DrawKind3d::SkinnedMesh { mesh, .. } => {
                        self.ensure_model(gpu, mesh);
                        self.ensure_skin_pipelines(gpu);
                    }
                    DrawKind3d::Primitive(_)
                    | DrawKind3d::GeneratedMesh
                    | DrawKind3d::RiggedMesh(_)
                    | DrawKind3d::Blob(_) => {}
                }
            }
            self.cuts.clear();
            let mut sight = self.sight_of_diagnostic(&f3d, pass_kind == P::Wireframe);
            let lod_view = LodView::new(&f3d, false);
            let force_lod0 = pass_kind == P::Wireframe;
            let mut batch = super::skin::SkinBatch::default();
            let (mut draws, mut jobs, mut m_jobs, mut t_jobs, mut s_jobs, mut skins) = (
                Vec::new(),
                Vec::new(),
                Vec::<PartJob>::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            );
            for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
                let (model, normal_cols) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
                let [r, g, b] = id_col(inst.item_index);
                match inst.kind {
                    DrawKind3d::Primitive(shape) => {
                        let around = self.primitive_mesh(gpu, shape).around;
                        if !sight.shows(&around.placed(&model), false).seen {
                            continue;
                        }
                        let mut du = DrawUniform3d::zeroed();
                        (du.model, du.normal_cols, du.emissive) =
                            (model, normal_cols, [r, g, b, 1.0]);
                        jobs.push((draws.len() as u32, shape, inst.material.double_sided));
                        draws.push(du);
                    }
                    DrawKind3d::Mesh { mesh, submesh } => {
                        if let Some(cm) = self.model_cache.get(mesh) {
                            let rng = submesh.map_or(0..cm.submeshes.len(), |s| {
                                let i = usize::from(s).min(cm.submeshes.len());
                                i..(i + usize::from(i < cm.submeshes.len()))
                            });
                            for si in rng {
                                let around = cm.submeshes[si].around;
                                if !sight.shows(&around.placed(&model), false).seen {
                                    continue;
                                }
                                let mut du = DrawUniform3d::zeroed();
                                (du.model, du.normal_cols, du.emissive) =
                                    (model, normal_cols, [r, g, b, 1.0]);
                                let own = match list_3d.items()[inst.item_index as usize].2 {
                                    game::d3::DrawItem3d::Mesh {
                                        material_override, ..
                                    } => material_override,
                                    _ => None,
                                };
                                let packed = || {
                                    let material = cm.submeshes[si].material;
                                    material
                                        .and_then(|mi| cm.materials.get(usize::from(mi)))
                                        .is_some_and(|m| m.mat.double_sided)
                                };
                                let dbl = own.map_or_else(packed, |m| m.double_sided);
                                let detail = if force_lod0 {
                                    Detail::Level(0)
                                } else {
                                    let (part, cuts) = (&cm.submeshes[si], &mut self.cuts);
                                    let whole = pass_kind.shows_pieces() && is_blended(cm, si, own);
                                    lod_view.detail(
                                        (part, whole),
                                        &model,
                                        (cuts, &self.streaming),
                                        |place| sight.sees(place),
                                    )
                                };
                                let key = ModelKey::Packed(mesh);
                                m_jobs.push((draws.len() as u32, key, si, dbl, detail));
                                draws.push(du);
                            }
                        }
                    }
                    DrawKind3d::GeneratedMesh | DrawKind3d::Blob(_) => {
                        if let Some(key) = self.ensure_made(gpu, list_3d, &f3d, inst) {
                            let mesh = self.uploaded(key);
                            let around = mesh.map_or(Box3::EVERYWHERE, |m| m.submeshes[0].around);
                            if !sight.shows(&around.placed(&model), false).seen {
                                continue;
                            }
                            let mut du = DrawUniform3d::zeroed();
                            (du.model, du.normal_cols, du.emissive) =
                                (model, normal_cols, [r, g, b, 1.0]);
                            let dbl = inst.material.double_sided;
                            m_jobs.push((draws.len() as u32, key, 0, dbl, Detail::Level(0)));
                            draws.push(du);
                        }
                    }
                    DrawKind3d::RiggedMesh(_) => {
                        let Some(posed) = self.ensure_posed(
                            gpu,
                            list_3d,
                            &f3d,
                            inst,
                            &mut batch,
                            (!force_lod0).then_some((&lod_view, &model)),
                        ) else {
                            continue;
                        };
                        if !sight.shows(&posed.skin.around.placed(&model), false).seen {
                            continue;
                        }
                        let mut du = DrawUniform3d::zeroed();
                        (du.model, du.normal_cols, du.emissive) =
                            (model, normal_cols, [r, g, b, 1.0]);
                        s_jobs.push(posed.job(
                            draws.len() as u32,
                            &mut skins,
                            None,
                            inst.material.double_sided,
                        ));
                        draws.push(du);
                    }
                    DrawKind3d::SkinnedMesh { .. } => {
                        let mut du = DrawUniform3d::zeroed();
                        (du.model, du.normal_cols, du.emissive) =
                            (model, normal_cols, [r, g, b, 1.0]);
                        self.pack_skinned_aov(
                            gpu,
                            list_3d,
                            &f3d,
                            inst,
                            du,
                            pass_kind,
                            &mut sight,
                            &mut draws,
                            &mut skins,
                            &mut m_jobs,
                            &mut s_jobs,
                        );
                    }
                }
            }
            for &(id, ii, orig, _) in &f3d.terrains {
                if let Some(key) =
                    self.terrain
                        .ensure_item(gpu, id, &list_3d.items()[ii as usize].2)
                {
                    let ct = &self.terrain.entries[&key];
                    let (model, nc) = model_and_normal(orig, [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
                    let [r, g, b] = id_col(ii);
                    for (&(m, st, cnt), around) in ct.2.iter().zip(&ct.5) {
                        if !sight.shows(&around.placed(&model), false).seen {
                            continue;
                        }
                        let mut du = DrawUniform3d::zeroed();
                        (du.model, du.normal_cols, du.emissive) = (model, nc, [r, g, b, 1.0]);
                        t_jobs.push((draws.len() as u32, key, st, cnt, m.double_sided));
                        draws.push(du);
                    }
                }
            }
            for inst in &f3d.fields {
                let [r, g, b] = id_col(inst.item_index);
                for (key, model, around) in self.field_parts(gpu, list_3d, inst) {
                    if !sight.shows(&around.placed(&model), false).seen {
                        continue;
                    }
                    let mut du = DrawUniform3d::zeroed();
                    (du.model, du.emissive) = (model, [r, g, b, 1.0]);
                    du.normal_cols = model_and_normal([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]).1;
                    m_jobs.push((draws.len() as u32, key, 0, false, Detail::Level(0)));
                    draws.push(du);
                }
            }
            if pass_kind.shows_pieces() {
                self.color_pieces(pass_kind, &sight, &mut draws, &mut m_jobs, &s_jobs);
            }
            let meshes = draws.len();
            let mut clouds = Vec::new();
            let out = (&mut draws, &mut clouds);
            self.pack_particles(gpu, [list_3d; 2], &f3d, &mut sight, out);
            self.tally_diagnostic(&sight);
            self.ensure_particle_diagnostic(gpu);
            let splats = self.pack_splats_diagnostic(gpu, list_3d, &f3d, &mut draws);
            if pass_kind.shows_pieces() {
                super::pieces::clouds_in_gray(&mut draws[meshes..], clouds.len());
            }
            self.ensure_draw_capacity(gpu, draws.len().max(1));
            self.sync_skin_buffers(gpu, &skins);
            let cu = CameraUniform3d {
                view_proj: f3d.camera_view_proj,
                cam_rot: f3d.camera_rot,
                params: [mode, near, far, 0.0],
            };
            gpu.queue
                .write_buffer(&self.camera_buf, 0, bytemuck::bytes_of(&cu));
            if !draws.is_empty() {
                gpu.queue
                    .write_buffer(&self.draw_buf, 0, bytemuck::cast_slice(&draws));
            }
            self.ensure_depth(gpu, size);
            self.ensure_aov(gpu);
            if pass_kind == P::Wireframe {
                let wire_targets = m_jobs
                    .iter()
                    .map(|&(_, id, si, _, _)| (id, si))
                    .chain(s_jobs.iter().map(|j| (j.mesh, j.submesh)));
                for (key, si) in wire_targets {
                    let id = match key {
                        ModelKey::Packed(id) => id,
                        ModelKey::Generated(key) => {
                            self.generated.ensure_edges(gpu, key);
                            continue;
                        }
                        ModelKey::Field(key, block) => {
                            self.fields.ensure_edges(gpu, key, block);
                            continue;
                        }
                        ModelKey::Blob(key) => {
                            self.blobs.ensure_edges(gpu, key);
                            continue;
                        }
                    };
                    if let Some(blob) = id.pack.blobs.get(usize::from(id.index))
                        && let Some(sm) = self
                            .model_cache
                            .get_mut(id)
                            .and_then(|cm| cm.submeshes.get_mut(si))
                    {
                        sm.ensure_edges(&gpu.device, blob, si);
                    }
                }
            }
            let dv = &self.depth.as_ref().expect("just ensured").2;
            let ap = self.aov.as_ref().expect("just ensured");
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            {
                let ca = RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: ops(LoadOp::Load),
                };
                let da = RenderPassDepthStencilAttachment {
                    view: dv,
                    depth_ops: Some(ops(LoadOp::Clear(1.0))),
                    stencil_ops: None,
                };
                let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("d3_aov"),
                    color_attachments: &[Some(ca)],
                    depth_stencil_attachment: Some(da),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                set_vp(&mut p, f3d.viewport_px);
                p.set_bind_group(0, &self.frame_group, &[]);
                let batch = ap
                    .instances
                    .as_ref()
                    .filter(|_| jobs.windows(2).any(|j| adjacent(&j[0], &j[1])));
                if let Some(pipes) = batch {
                    self.diagnostic_runs(&mut p, &jobs, pipes, false);
                } else {
                    self.draw_primitives(&mut p, &jobs, [&ap.solid_cull, &ap.solid_nocull]);
                }
                self.draw_ter(&mut p, &t_jobs, [&ap.solid_cull, &ap.solid_nocull]);
                for &(di, key, si, dbl, detail) in &m_jobs {
                    if let Some(cm) = self.uploaded(key) {
                        let sm = &cm.submeshes[si];
                        let fi = sm.vertex_format as usize;
                        p.set_pipeline(
                            [&ap.model_cull[fi], &ap.model_nocull[fi]][usize::from(dbl)],
                        );
                        p.set_bind_group(1, &self.draw_group, &[di * DRAW_STRIDE as u32]);
                        self.draw_part(&mut p, sm, detail);
                    }
                }
                if let Some(sp) = &self.skin_pipes {
                    for &job in &s_jobs {
                        draw_skinned_pass(self, &mut p, job, [&sp.aov_cull, &sp.aov_nocull], false);
                    }
                }
                for &(_, cloud) in &clouds {
                    if let BlendDraw::Particles(job) = cloud {
                        self.draw_particles(&mut p, job, true);
                    }
                }
                self.draw_splats_diagnostic(&mut p, &splats);
                if pass_kind == P::Wireframe {
                    if let Some(pipes) = batch {
                        self.diagnostic_runs(&mut p, &jobs, pipes, true);
                    } else {
                        p.set_pipeline(&ap.wire);
                        let mut last_shape = None;
                        let mut edge_count = 0;
                        for &(di, shape, _) in &jobs {
                            if last_shape != Some(shape) {
                                let mesh = &self.primitives[&shape];
                                p.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                                p.set_index_buffer(
                                    mesh.edge_buffer.slice(..),
                                    wgpu::IndexFormat::Uint16,
                                );
                                edge_count = mesh.edge_count;
                                last_shape = Some(shape);
                            }
                            p.set_bind_group(1, &self.draw_group, &[di * DRAW_STRIDE as u32]);
                            p.draw_indexed(0..edge_count, 0, 0..1);
                        }
                    }
                    let mut wire_format = None;
                    for &(di, key, si, _, _) in &m_jobs {
                        if let Some(cm) = self.uploaded(key) {
                            let sm = &cm.submeshes[si];
                            if let Some(eb) = sm.edge_buffer.as_ref()
                                && sm.edge_count > 0
                            {
                                if wire_format != Some(sm.vertex_format as usize) {
                                    p.set_pipeline(&ap.model_wire[sm.vertex_format as usize]);
                                    wire_format = Some(sm.vertex_format as usize);
                                }
                                p.set_bind_group(1, &self.draw_group, &[di * DRAW_STRIDE as u32]);
                                p.set_vertex_buffer(0, sm.vertex_buffer.slice(..));
                                p.set_index_buffer(eb.slice(..), wgpu::IndexFormat::Uint32);
                                p.draw_indexed(0..sm.edge_count, 0, 0..1);
                            }
                        }
                    }
                    if let Some(sp) = &self.skin_pipes {
                        for &job in &s_jobs {
                            draw_skinned_wire(self, &mut p, job, &sp.aov_wire);
                        }
                    }
                }
            }
            gpu.queue.submit([enc.finish()]);
        }
        self.terrain.finish_frame();
        self.finish_generated_frame();
        self.finish_skin_frame();
    }
}
