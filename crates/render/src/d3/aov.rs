//! Diagnostic 3D AOV capture types, portable WGSL shader, pipelines, and readback decoders.

use super::Renderer3d;
use super::pipelines::vertex_layout_3d;
use crate::gpu::Gpu;
use crate::readback::RgbaImage;
use game::d3::{DrawList3d, Projection3d};
use wgpu::{DepthStencilState, Face, PrimitiveTopology, TextureFormat};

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
}
@vertex
fn vs_main(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>) -> VsOut {
    let wp = draw.model * vec4<f32>(pos, 1.0);
    let n = draw.normal_cols[0].xyz * normal.x
        + draw.normal_cols[1].xyz * normal.y
        + draw.normal_cols[2].xyz * normal.z;
    return VsOut(cam.view_proj * wp, wp.xyz, normalize(n), 0.0);
}
@vertex
fn vs_wire(@location(0) pos: vec3<f32>) -> VsOut {
    let wp = draw.model * vec4<f32>(pos, 1.0);
    let nudged = wp.xyz + cam.cam_rot[2].xyz * min(0.002 * max(length(wp.xyz), 1.0), 0.02);
    return VsOut(cam.view_proj * vec4<f32>(nudged, 1.0), wp.xyz, vec3<f32>(0.0, 0.0, 1.0), 1.0);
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
    if (mode < 2.5) { return draw.emissive; }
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

pub struct AovPipelines {
    pub solid_cull: wgpu::RenderPipeline,
    pub solid_nocull: wgpu::RenderPipeline,
    pub wire: wgpu::RenderPipeline,
}

impl AovPipelines {
    pub fn new(dev: &wgpu::Device, layout: &wgpu::PipelineLayout) -> Self {
        let sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_aov"),
            source: wgpu::ShaderSource::Wgsl(AOV_3D_WGSL.into()),
        });
        let mk = |vs, topo, cull, cmp, dw| {
            let ds = DepthStencilState {
                format: TextureFormat::Depth24Plus,
                depth_write_enabled: Some(dw),
                depth_compare: Some(cmp),
                stencil: Default::default(),
                bias: Default::default(),
            };
            let (bufs, tgts) = (
                [Some(vertex_layout_3d())],
                [Some(TextureFormat::Rgba8Unorm.into())],
            );
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("d3_aov_pipe"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &sh,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &bufs,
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
        Self {
            solid_cull: mk(
                "vs_main",
                Pt::TriangleList,
                Some(Face::Back),
                Cf::Less,
                true,
            ),
            solid_nocull: mk("vs_main", Pt::TriangleList, None, Cf::Less, true),
            wire: mk("vs_wire", Pt::LineList, None, Cf::LessEqual, false),
        }
    }
}

impl Renderer3d {
    pub fn ensure_aov(&mut self, gpu: &Gpu) -> &AovPipelines {
        self.aov
            .get_or_insert_with(|| AovPipelines::new(&gpu.device, &self.pipeline_layout))
    }
}
