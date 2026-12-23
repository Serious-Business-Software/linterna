//! 3D wgpu rendering state, pipelines, and frame draw recording.

pub mod pipelines;
pub use pipelines::*;

use crate::gpu::Gpu;
use bytemuck::Zeroable;
use game::d3::{DrawItem3d, DrawList3d, Light3dKind, Shading3d, Sky3d, Tonemap3d};
use render_core::frame3d::{DrawKind3d, Frame3d, build_frames_3d};
use render_core::game_frame::GameFrame;
use render_core::palette::srgb_to_linear;
use wgpu::{
    LoadOp, Operations, RenderPassColorAttachment, RenderPassDepthStencilAttachment, StoreOp,
};

fn set_vp(pass: &mut wgpu::RenderPass<'_>, vp: [u32; 4]) {
    if vp[2] > 0 && vp[3] > 0 {
        pass.set_viewport(
            vp[0] as f32,
            vp[1] as f32,
            vp[2] as f32,
            vp[3] as f32,
            0.0,
            1.0,
        );
        pass.set_scissor_rect(vp[0], vp[1], vp[2], vp[3]);
    }
}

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
            self.render_one(gpu, target, size, frame.curr_3d, &f3d);
        }
    }

    fn render_one(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::TextureView,
        size: [u32; 2],
        curr_3d: &DrawList3d,
        f3d: &Frame3d,
    ) {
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
        let (cvp, crot) = (f3d.camera_view_proj, f3d.camera_rot);
        let p00: f32 = (0..4).map(|k| cvp[k][0] * crot[0][k]).sum();
        let p11: f32 = (0..4).map(|k| cvp[k][1] * crot[1][k]).sum();
        let inv = if cvp[3][3] > 0.5 || p00.abs() < 1e-6 || p11.abs() < 1e-6 {
            [0.0, 0.0]
        } else {
            [1.0 / p00, 1.0 / p11]
        };
        let cam_ubo = CameraUniform3d {
            view_proj: cvp,
            cam_rot: crot,
            params: [inv[0], inv[1], vp[2] as f32, vp[3] as f32],
        };
        let lights_ubo = pack_lights_env(curr_3d, f3d, &lin);
        self.ensure_draw_capacity(gpu, draws.len().max(1));
        let wr = |b, v| gpu.queue.write_buffer(b, 0, v);
        wr(&self.camera_buf, bytemuck::bytes_of(&cam_ubo));
        wr(&self.lights_buf, bytemuck::bytes_of(&lights_ubo));
        if !draws.is_empty() {
            wr(&self.draw_buf, bytemuck::cast_slice(&draws));
        }
        self.ensure_depth(gpu, size);
        self.ensure_hdr(gpu, size);
        let depth_view = &self.depth.as_ref().expect("just ensured").2;
        let (_, _, hdr_view, tm_group) = self.hdr.as_ref().expect("just ensured");
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let ca = RenderPassColorAttachment {
                view: hdr_view,
                depth_slice: None,
                resolve_target: None,
                ops: ops(LoadOp::Clear(wgpu::Color::BLACK)),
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
            set_vp(&mut pass, vp);
            pass.set_bind_group(0, &self.frame_group, &[]);
            pass.set_bind_group(1, &self.draw_group, &[0]);
            pass.set_pipeline(&self.sky_pipe);
            pass.draw(0..3, 0..1);
            for (i, (shape, dbl)) in jobs.iter().enumerate() {
                let mesh = &self.primitives[shape];
                pass.set_pipeline([&self.solid_cull, &self.solid_nocull][usize::from(*dbl)]);
                pass.set_bind_group(1, &self.draw_group, &[i as u32 * DRAW_STRIDE as u32]);
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }
        }
        {
            let mut pass = crate::light::begin(&mut enc, target, LoadOp::Load, "d3_tonemap");
            set_vp(&mut pass, vp);
            pass.set_pipeline(&self.tonemap_pipe);
            pass.set_bind_group(0, tm_group, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([enc.finish()]);
    }
}

fn pack_lights_env(
    curr_3d: &DrawList3d,
    f3d: &Frame3d,
    lin: &impl Fn(game::Rgba) -> [f32; 3],
) -> LightsEnvUniform3d {
    let fx = |v: fixed::Fx| v.0 as f32 / 65536.0;
    let norm3 = |v: fixed::Vec3Fx| {
        let [x, y, z] = [fx(v.x), fx(v.y), fx(v.z)];
        let l = (x * x + y * y + z * z).sqrt().max(1e-6);
        [x / l, y / l, z / l]
    };
    let mut u = LightsEnvUniform3d::zeroed();
    let amb = fx(f3d.env.0.ambient_intensity);
    let (sky, ground) = match f3d.env.0.sky {
        Sky3d::Solid(c) => {
            let l = lin(c.rgba());
            u.fog_sky[2] = [l[0], l[1], l[2], 1.0];
            (l, [l[0] * 0.35, l[1] * 0.35, l[2] * 0.35])
        }
        Sky3d::Gradient {
            zenith,
            horizon,
            nadir,
        } => {
            let (z, h, n) = (lin(zenith.rgba()), lin(horizon.rgba()), lin(nadir.rgba()));
            u.fog_sky[2] = [z[0], z[1], z[2], 1.0];
            u.fog_sky[3] = [h[0], h[1], h[2], 1.0];
            u.fog_sky[4] = [n[0], n[1], n[2], 1.0];
            u.fog_sky[1][3] = 1.0;
            (z, n)
        }
    };
    if let Some(fog) = f3d.env.0.fog {
        let [fr, fg, fb] = lin(fog.color.rgba());
        u.fog_sky[0] = [fr, fg, fb, fx(fog.density)];
        u.fog_sky[1][0] = fx(fog.start_dist);
        u.fog_sky[1][1] = fx(fog.height_falloff);
    }
    u.fog_sky[1][2] = match f3d.env.0.tonemap {
        Tonemap3d::Agx => 0.0,
        Tonemap3d::Aces => 1.0,
        Tonemap3d::None => 2.0,
    };
    for (_, _, item) in curr_3d.items() {
        if let DrawItem3d::Light {
            kind: Light3dKind::Directional { direction },
            color,
            intensity,
            ..
        } = *item
        {
            let [dx, dy, dz] = norm3(direction);
            let [r, g, b] = lin(color.rgba());
            u.dir_hemi[0] = [dx, dy, dz, 1.0];
            u.dir_hemi[1] = [r, g, b, fx(intensity)];
            break;
        }
    }
    let count = f3d.lights.0.len().min(8);
    for (k, &(idx, pos)) in f3d.lights.0.iter().take(count).enumerate() {
        if let DrawItem3d::Light {
            kind,
            color,
            intensity,
            ..
        } = curr_3d.items()[idx as usize].2
        {
            let [r, g, b] = lin(color.rgba());
            u.point_color[k] = [r, g, b, fx(intensity)];
            match kind {
                Light3dKind::Point { range, .. } => {
                    u.point_pos[k] = [pos[0], pos[1], pos[2], fx(range)]
                }
                Light3dKind::Spot {
                    direction,
                    range,
                    inner_cone,
                    outer_cone,
                    ..
                } => {
                    let [dx, dy, dz] = norm3(direction);
                    let ang = |a: fixed::Angle| {
                        ((a.bits() as f64 / 4_294_967_296.0) * std::f64::consts::TAU).cos() as f32
                    };
                    u.point_pos[k] = [pos[0], pos[1], pos[2], fx(range)];
                    u.spot_dir[k] = [dx, dy, dz, ang(inner_cone)];
                    u.spot_extra[k] = [ang(outer_cone), 1.0, 0.0, 0.0];
                }
                Light3dKind::Directional { .. } => {}
            }
        }
    }
    let has_lights = u.dir_hemi[0][3] > 0.5 || count > 0;
    u.dir_hemi[2] = if has_lights {
        [sky[0], sky[1], sky[2], amb]
    } else {
        [1.0, 1.0, 1.0, amb]
    };
    u.dir_hemi[3] = [ground[0], ground[1], ground[2], count as f32];
    u
}
