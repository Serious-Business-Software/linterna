//! 3D wgpu rendering state, pipelines, and frame draw recording.

pub mod pipelines;
pub use pipelines::*;

use crate::gpu::Gpu;
use bytemuck::Zeroable;
use game::d3::Shading3d;
use render_core::frame3d::{DrawKind3d, Frame3d, build_frames_3d};
use render_core::game_frame::GameFrame;
use render_core::palette::srgb_to_linear;
use wgpu::{
    LoadOp, Operations, RenderPassColorAttachment, RenderPassDepthStencilAttachment, StoreOp,
};

fn ops<V>(load: LoadOp<V>) -> Operations<V> {
    Operations {
        load,
        store: StoreOp::Store,
    }
}

fn model_and_normal(
    pos: [f32; 3],
    [x, y, z, w]: [f32; 4],
    s: [f32; 3],
) -> ([[f32; 4]; 4], [[f32; 4]; 3]) {
    let (x2, y2, z2) = (x * 2.0, y * 2.0, z * 2.0);
    let (xx, yy, zz) = (x * x2, y * y2, z * z2);
    let (xy, xz, yz) = (x * y2, x * z2, y * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    let b0 = [1.0 - yy - zz, xy + wz, xz - wy];
    let b1 = [xy - wz, 1.0 - xx - zz, yz + wx];
    let b2 = [xz + wy, yz - wx, 1.0 - xx - yy];
    let c = |v: [f32; 3], k: f32| [v[0] * k, v[1] * k, v[2] * k, 0.0];
    let inv = |v: f32| 1.0 / if v.abs() > 1e-6 { v } else { 1e-6 };
    let m = [
        c(b0, s[0]),
        c(b1, s[1]),
        c(b2, s[2]),
        [pos[0], pos[1], pos[2], 1.0],
    ];
    (m, [c(b0, inv(s[0])), c(b1, inv(s[1])), c(b2, inv(s[2]))])
}

impl Renderer3d {
    pub fn render_game_frame(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::TextureView,
        size: [u32; 2],
        frame: &GameFrame,
    ) {
        for f3d in build_frames_3d(frame.prev_3d, frame.curr_3d, frame.alpha, size) {
            self.render_one(gpu, target, size, &f3d);
        }
    }

    fn render_one(&mut self, gpu: &Gpu, target: &wgpu::TextureView, size: [u32; 2], f3d: &Frame3d) {
        let lin = |r: game::Rgba| [r.r, r.g, r.b].map(srgb_to_linear);
        let (mut draws, mut jobs) = (Vec::new(), Vec::new());
        for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
            let DrawKind3d::Primitive(shape) = inst.kind else {
                continue;
            };
            self.primitive_mesh(gpu, shape);
            let (model, normal_cols) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
            let m = inst.material;
            let ([br, bg, bb], [er, eg, eb]) = (lin(m.base_color.rgba()), lin(m.emissive));
            let (es, byte) = (m.emissive_strength.0 as f32 / 65536.0, |v: u8| {
                f32::from(v) / 255.0
            });
            let sh = match m.shading {
                Shading3d::Pbr => 0.0,
                Shading3d::Toon => 1.0,
                Shading3d::Unlit => 2.0,
            };
            draws.push(DrawUniform3d {
                model,
                normal_cols,
                base_color: [br, bg, bb, byte(m.base_color.rgba().a)],
                emissive: [er * es, eg * es, eb * es, 0.0],
                params: [byte(m.roughness), byte(m.metallic), 0.5, sh],
                _pad: [[0.0; 4]; 6],
            });
            jobs.push((shape, m.double_sided));
        }
        let vp = f3d.viewport_px;
        let cam_ubo = CameraUniform3d {
            view_proj: f3d.camera_view_proj,
            cam_rot: f3d.camera_rot,
            params: [vp[2] as f32, vp[3] as f32, 0.0, 0.0],
        };
        let mut lights_ubo = LightsEnvUniform3d::zeroed();
        let amb = f3d.env.0.ambient_intensity.0 as f32 / 65536.0;
        lights_ubo.dir_hemi[2] = [1.0, 1.0, 1.0, amb];
        self.ensure_draw_capacity(gpu, draws.len().max(1));
        let wr = |b, v| gpu.queue.write_buffer(b, 0, v);
        wr(&self.camera_buf, bytemuck::bytes_of(&cam_ubo));
        wr(&self.lights_buf, bytemuck::bytes_of(&lights_ubo));
        if !draws.is_empty() {
            wr(&self.draw_buf, bytemuck::cast_slice(&draws));
        }
        self.ensure_depth(gpu, size);
        let depth_view = &self.depth.as_ref().expect("just ensured").2;
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let ca = RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: ops(LoadOp::Load),
            };
            let da = RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(ops(LoadOp::Clear(1.0))),
                stencil_ops: None,
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("d3_pass"),
                color_attachments: &[Some(ca)],
                depth_stencil_attachment: Some(da),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if vp[2] > 0 && vp[3] > 0 {
                let f = |v: u32| v as f32;
                pass.set_viewport(f(vp[0]), f(vp[1]), f(vp[2]), f(vp[3]), 0.0, 1.0);
                pass.set_scissor_rect(vp[0], vp[1], vp[2], vp[3]);
            }
            pass.set_bind_group(0, &self.frame_group, &[]);
            for (i, (shape, dbl)) in jobs.iter().enumerate() {
                let mesh = &self.primitives[shape];
                pass.set_pipeline([&self.solid_cull, &self.solid_nocull][usize::from(*dbl)]);
                pass.set_bind_group(1, &self.draw_group, &[i as u32 * DRAW_STRIDE as u32]);
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }
        }
        gpu.queue.submit([enc.finish()]);
    }
}
