//! The light between near surfaces: a survey of a camera's view at half its size, then two passes that search it. Nothing
//! is kept for the next picture.

use super::lighting::{Active, Look, Solids, texture};
use super::lit::near_light_wgsl;
use super::{Renderer3d, ops, set_vp};
use crate::gpu::Gpu;
use game::d3::Lighting3d;
use game::render::Detail;
use render_core::frame3d::Frame3d;
use wgpu::{LoadOp, TextureFormat, TextureUsages, TextureView};

/// How closely the light between surfaces is looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NearCost {
    /// How many times smaller than the picture the survey is along a side.
    pub divisor: u32,
    /// How many lines to look along from each pixel.
    pub lines: u32,
    /// How many places to look at on each side of a line.
    pub places: u32,
}

/// The numbers to change after measuring a phone.
pub fn near_cost(detail: Detail, reduced: bool) -> NearCost {
    let detail = match reduced {
        true => detail.max(Detail::Medium),
        false => detail,
    };
    let (divisor, lines, places) = match detail {
        Detail::Full => (2, 3, 6),
        Detail::High => (2, 2, 6),
        Detail::Medium => (2, 2, 4),
        Detail::Low => (3, 1, 4),
    };
    NearCost {
        divisor,
        lines,
        places,
    }
}

/// Whether a device with these features for four whole numbers a pixel can make a survey and read it.
pub fn surveys_run(features: &wgpu::TextureFormatFeatures) -> bool {
    let needed = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
    features.allowed_usages.contains(needed)
}

/// The textures for a picture of one size: the survey, what the search finds, and that smoothed.
pub(super) struct Near {
    size: [u32; 2],
    pub(super) cost: NearCost,
    views: [TextureView; 3],
    depth: TextureView,
    /// The camera and lights with each of the three textures, in the order of `views`.
    pub(super) groups: [wgpu::BindGroup; 3],
}

impl Near {
    /// 4 whole numbers a pixel in each of three textures, and a depth of 4 bytes.
    pub(super) fn bytes(&self) -> u64 {
        u64::from(self.size[0] * self.size[1]) * (3 * 16 + 4)
    }
}

pub(super) struct NearPipes {
    gather: wgpu::RenderPipeline,
    smooth: wgpu::RenderPipeline,
}

impl NearPipes {
    pub(super) fn new(gpu: &Gpu, frame: &wgpu::BindGroupLayout) -> NearPipes {
        let device = &gpu.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_near_light"),
            source: wgpu::ShaderSource::Wgsl(near_light_wgsl().into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("d3_near_light"),
            bind_group_layouts: &[Some(frame)],
            immediate_size: 0,
        });
        let make = |entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("d3_near_light"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_whole"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(TextureFormat::Rgba32Uint.into())],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        NearPipes {
            gather: make("fs_gather"),
            smooth: make("fs_smooth"),
        }
    }
}

/// Whether surfaces shade or light each other at all with this setting.
pub(super) fn wanted(setting: Lighting3d) -> bool {
    setting.reach.0 > 0 && (setting.contact.0 > 0 || setting.bounce.0 > 0)
}

/// The part of the survey that a camera with this view uses. Every camera starts at the corner.
fn part([_, _, width, height]: [u32; 4], cost: NearCost) -> [u32; 2] {
    [width, height].map(|side| side.div_ceil(cost.divisor).max(1))
}

/// The three texels of the header that near.wgsl describes.
pub(super) fn header(f3d: &Frame3d, setting: Lighting3d, cost: NearCost) -> [[f32; 4]; 3] {
    let float = |v: fixed::Fx| v.0 as f32 / 65_536.0;
    let share = |v: fixed::Fx| float(v).clamp(0.0, 1.0);
    let [width, height] = part(f3d.viewport_px, cost).map(|v| v as f32);
    let (vp, axes) = (f3d.camera_view_proj, f3d.camera_rot);
    let scale = |r: usize| (0..3).map(|k| vp[k][r] * axes[r][k]).sum::<f32>();
    let half = [0, 1].map(|r| 1.0 / scale(r).max(1e-6));
    let perspective = f32::from(u8::from(vp[3][3] <= 0.5));
    [
        [width, height, 1.0, float(setting.reach)],
        [
            share(setting.contact),
            share(setting.bounce),
            cost.lines as f32,
            cost.places as f32,
        ],
        [half[0], half[1], perspective, 0.0],
    ]
}

impl Renderer3d {
    /// The textures for a picture of `size`, made anew when it changes.
    pub(super) fn ensure_near(
        &self,
        gpu: &Gpu,
        active: &mut Active,
        size: [u32; 2],
        cost: NearCost,
    ) {
        let size = part([0, 0, size[0], size[1]], cost);
        if let Some(near) = active.near.as_mut().filter(|n| n.size == size) {
            near.cost = cost;
            return;
        }
        let made = [0; 3].map(|_| texture(gpu, size, TextureUsages::RENDER_ATTACHMENT));
        let depth = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("d3_near_light"),
            size: made[0].size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Depth24Plus,
            usage: TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        active.near = Some(Near {
            size,
            cost,
            groups: made
                .each_ref()
                .map(|t| self.lighting_group(gpu, [&active.cells, t], &active.lamps)),
            views: made.map(|t| t.create_view(&Default::default())),
            depth: depth.create_view(&Default::default()),
        });
    }

    /// Finds the light between the solid surfaces of one camera's picture, when its scene asks for it.
    pub(super) fn draw_near_light(
        &self,
        enc: &mut wgpu::CommandEncoder,
        f3d: &Frame3d,
        solids: &Solids<'_>,
        shadow: &wgpu::BindGroup,
    ) {
        let near = self.lighting.active.as_ref().and_then(|a| a.near.as_ref());
        let (Some(near), Some(pipes)) = (near, &self.lighting.near) else {
            return;
        };
        let [width, height] = part(f3d.viewport_px, near.cost);
        let mut begin = |to: usize, depth: bool| {
            let depth = depth.then(|| wgpu::RenderPassDepthStencilAttachment {
                view: &near.depth,
                depth_ops: Some(ops(LoadOp::Clear(1.0))),
                stencil_ops: None,
            });
            let color = wgpu::RenderPassColorAttachment {
                view: &near.views[to],
                depth_slice: None,
                resolve_target: None,
                ops: ops(LoadOp::Clear(wgpu::Color::TRANSPARENT)),
            };
            let mut pass = enc
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("d3_near_light"),
                    color_attachments: &[Some(color)],
                    depth_stencil_attachment: depth,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                .forget_lifetime();
            set_vp(&mut pass, [0, 0, width, height]);
            pass
        };
        let mut survey = begin(0, true);
        survey.set_bind_group(2, shadow, &[]);
        self.draw_solids(&mut survey, solids, Look::Survey);
        drop(survey);
        for (to, pipe) in [(1, &pipes.gather), (2, &pipes.smooth)] {
            let mut pass = begin(to, false);
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &near.groups[to - 1], &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
