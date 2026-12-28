//! The light between near surfaces: a survey of a camera's view at half its size. Nothing is kept for the next
//! picture.

use super::lighting::{Active, Look, Solids, texture};
use super::{Renderer3d, ops, set_vp};
use crate::gpu::Gpu;
use game::d3::Lighting3d;
use render_core::frame3d::Frame3d;
use wgpu::{LoadOp, TextureFormat, TextureUsages, TextureView};

/// How many times smaller than the picture the survey is along a side.
const DIVISOR: u32 = 2;
/// The textures for a picture of one size: the survey and its depth.
pub(super) struct Near {
    size: [u32; 2],
    survey: TextureView,
    depth: TextureView,
}

impl Near {
    /// 4 whole numbers a pixel, and a depth of 4 bytes.
    pub(super) fn bytes(&self) -> u64 {
        u64::from(self.size[0] * self.size[1]) * (16 + 4)
    }
}

/// Whether surfaces shade or light each other at all with this setting.
pub(super) fn wanted(setting: Lighting3d) -> bool {
    setting.reach.0 > 0 && (setting.contact.0 > 0 || setting.bounce.0 > 0)
}

/// The part of the survey that a camera with this view uses. Every camera starts at the corner.
fn part([_, _, width, height]: [u32; 4]) -> [u32; 2] {
    [width, height].map(|side| side.div_ceil(DIVISOR).max(1))
}

/// The three texels of the header that near.wgsl describes.
pub(super) fn header(f3d: &Frame3d, setting: Lighting3d) -> [[f32; 4]; 3] {
    let float = |v: fixed::Fx| v.0 as f32 / 65_536.0;
    let share = |v: fixed::Fx| float(v).clamp(0.0, 1.0);
    let [width, height] = part(f3d.viewport_px).map(|v| v as f32);
    let (vp, axes) = (f3d.camera_view_proj, f3d.camera_rot);
    let scale = |r: usize| (0..3).map(|k| vp[k][r] * axes[r][k]).sum::<f32>();
    let half = [0, 1].map(|r| 1.0 / scale(r).max(1e-6));
    let perspective = f32::from(u8::from(vp[3][3] <= 0.5));
    [
        [width, height, 0.0, float(setting.reach)],
        [share(setting.contact), share(setting.bounce), 0.0, 0.0],
        [half[0], half[1], perspective, 0.0],
    ]
}

impl Renderer3d {
    /// The textures for a picture of `size`, made anew when it changes.
    pub(super) fn ensure_near(&self, gpu: &Gpu, active: &mut Active, size: [u32; 2]) {
        let size = part([0, 0, size[0], size[1]]);
        if active.near.as_ref().is_some_and(|n| n.size == size) {
            return;
        }
        let survey = texture(gpu, size, TextureUsages::RENDER_ATTACHMENT);
        let depth = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("d3_near_light"),
            size: survey.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Depth24Plus,
            usage: TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        active.near = Some(Near {
            size,
            survey: survey.create_view(&Default::default()),
            depth: depth.create_view(&Default::default()),
        });
    }

    /// Surveys the solid surfaces of one camera's picture, when its scene asks for it.
    pub(super) fn draw_survey(
        &self,
        enc: &mut wgpu::CommandEncoder,
        f3d: &Frame3d,
        solids: &Solids<'_>,
        shadow: &wgpu::BindGroup,
    ) {
        let near = self.lighting.active.as_ref().and_then(|a| a.near.as_ref());
        let Some(near) = near else {
            return;
        };
        let [width, height] = part(f3d.viewport_px);
        let color = wgpu::RenderPassColorAttachment {
            view: &near.survey,
            depth_slice: None,
            resolve_target: None,
            ops: ops(LoadOp::Clear(wgpu::Color::TRANSPARENT)),
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("d3_near_light"),
            color_attachments: &[Some(color)],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &near.depth,
                depth_ops: Some(ops(LoadOp::Clear(1.0))),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        set_vp(&mut pass, [0, 0, width, height]);
        pass.set_bind_group(2, shadow, &[]);
        self.draw_solids(&mut pass, solids, Look::Survey);
    }
}
