//! 3D wgpu rendering state, pipelines, and frame draw recording.

pub mod aov;
pub mod detail;
pub mod lines;
pub mod models;
pub mod nanite;
pub mod neural;
pub mod pipelines;
pub mod restir;
pub mod sdf;
pub mod skin;
pub mod splat;
pub mod terrain;
pub use aov::*;
pub use lines::*;
pub use models::*;
pub use nanite::*;
pub use neural::*;
pub use pipelines::*;
pub use restir::*;
pub use sdf::*;
pub use skin::*;
pub use splat::*;

use crate::gpu::Gpu;
use bytemuck::Zeroable;
use game::d3::{AlphaMode3d, BillboardMode, DrawItem3d, DrawList3d, Light3dKind, Shading3d, Sky3d};
use render_core::frame3d::{DrawKind3d, Frame3d, build_frames_3d};
use render_core::game_frame::GameFrame;
use render_core::palette::srgb_to_linear;
use wgpu::{
    LoadOp, Operations, RenderPassColorAttachment, RenderPassDepthStencilAttachment, StoreOp,
};

#[derive(Clone, Copy)]
pub(in crate::d3) enum BlendDraw {
    Prim(u32, game::d3::Primitive3d, bool),
    Bb(u32, usize),
    Mesh(MeshJob),
    Skinned(SkinnedJob),
}

pub(super) fn set_vp(pass: &mut wgpu::RenderPass<'_>, vp: [u32; 4]) {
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

pub(super) fn ops<V>(load: LoadOp<V>) -> Operations<V> {
    Operations {
        load,
        store: StoreOp::Store,
    }
}

pub(super) fn model_and_normal(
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

fn bb_model(
    m: BillboardMode,
    cr: [[f32; 4]; 4],
    p: [f32; 3],
    sz: [f32; 2],
    lf: Option<[f32; 3]>,
) -> [[f32; 4]; 4] {
    let [r, u, f] = match (m, lf) {
        (BillboardMode::Fixed(q), _) => {
            let qf = q.components_q30().map(|c| c as f32 / 1_073_741_824.0);
            return model_and_normal(p, qf, [sz[0] * 0.5, sz[1] * 0.5, 1.0]).0;
        }
        (BillboardMode::Spherical, None) => [0, 1, 2].map(|i| [cr[i][0], cr[i][1], cr[i][2]]),
        (BillboardMode::Spherical, Some(d)) => {
            let f = [-d[0], -d[1], -d[2]];
            let (a, b) = (f32::from(f[1].abs() > 0.9), f32::from(f[1].abs() <= 0.9));
            let rv = [b * f[2], -a * f[2], a * f[1] - b * f[0]];
            let l = rv[0].hypot(rv[1]).hypot(rv[2]).max(1e-6);
            let r = [rv[0] / l, rv[1] / l, rv[2] / l];
            let u = [0, 1, 2]
                .map(|i| f[(i + 1) % 3] * r[(i + 2) % 3] - f[(i + 2) % 3] * r[(i + 1) % 3]);
            [r, u, f]
        }
        (BillboardMode::CylindricalY, _) => {
            let d = lf.map_or([-p[0], -p[2]], |d| [-d[0], -d[2]]);
            let b = if d[0].hypot(d[1]) > 1e-6 {
                d
            } else {
                [cr[2][0], cr[2][2]]
            };
            let l = b[0].hypot(b[1]);
            let f = if l > 1e-6 {
                [b[0] / l, 0.0, b[1] / l]
            } else {
                [0.0, 0.0, 1.0]
            };
            [[f[2], 0.0, -f[0]], [0.0, 1.0, 0.0], f]
        }
    };
    let sc = |v: [f32; 3], k: f32| [v[0] * k, v[1] * k, v[2] * k, 0.0];
    [
        sc(r, sz[0] * 0.5),
        sc(u, sz[1] * 0.5),
        sc(f, 1.0),
        [p[0], p[1], p[2], 1.0],
    ]
}

impl Renderer3d {
    pub fn cached_model_count(&self) -> usize {
        self.model_cache.len()
    }

    pub fn ensure_model(&mut self, gpu: &Gpu, id: game::d3::Mesh3dId) -> Option<&CachedModel3d> {
        if self.model_pipes.is_none() {
            self.model_pipes = Some(ModelPipelines::new(self, gpu));
        }
        let pipes = self.model_pipes.as_ref().expect("just initialized");
        self.model_cache.ensure(gpu, pipes, id)
    }

    fn draw_bbs(&self, pass: &mut wgpu::RenderPass<'_>, p: usize, list: &[(u32, usize)]) {
        if list.is_empty() {
            return;
        }
        pass.set_pipeline(&self.bb_pipes[p]);
        for &(i, key) in list {
            pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
            pass.set_bind_group(2, &self.atlases[&key].0, &[]);
            pass.draw(0..6, 0..1);
        }
    }

    pub(super) fn draw_ter(
        &self,
        p: &mut wgpu::RenderPass<'_>,
        jobs: &[terrain::TerrainJob],
        pipes: Option<[&wgpu::RenderPipeline; 2]>,
    ) {
        for &(i, key, st, cnt, dbl, cast) in jobs {
            if pipes.is_some() || cast {
                if let Some(ps) = pipes {
                    p.set_pipeline(ps[usize::from(dbl)]);
                }
                let ct = &self.terrain.entries[&key];
                p.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
                p.set_vertex_buffer(0, ct.0.slice(..));
                p.set_index_buffer(ct.1.slice(..), wgpu::IndexFormat::Uint32);
                p.draw_indexed(st..(st + cnt), 0, 0..1);
            }
        }
    }

    pub fn render_game_frame(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::TextureView,
        size: [u32; 2],
        frame: &GameFrame,
        reduced: bool,
    ) {
        let cost = detail::detail_cost(self.detail);
        let s_res = match reduced {
            true => cost.shadow_map.min(1024),
            false => cost.shadow_map,
        };
        let small = cost.size(size, frame.plan.resolution_mode());
        let frames = build_frames_3d(frame.prev_3d, frame.curr_3d, frame.alpha, small);
        self.last_tonemap_passes = 0;
        if frames.is_empty() {
            return;
        }
        for (i, f3d) in frames.iter().enumerate() {
            self.render_one(gpu, small, frame.curr_3d, f3d, s_res, i == 0);
        }
        self.ensure_tonemap_views(gpu, &frames);
        if small != size {
            self.ensure_small(gpu, small);
        }
        let enlarge = self.enlarge.as_ref().filter(|_| small != size);
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let to = enlarge.map_or(target, |e| &e.small.view);
            let mut pass = crate::light::begin(&mut enc, to, LoadOp::Load, "d3_tonemap");
            pass.set_pipeline(&self.tonemap_pipe);
            for (f3d, (_, group)) in frames.iter().zip(&self.tonemap_views) {
                pass.set_bind_group(0, group, &[]);
                set_vp(&mut pass, f3d.viewport_px);
                pass.draw(0..3, 0..1);
            }
        }
        if let Some(enlarge) = enlarge {
            let from = frames.iter().map(|f3d| f3d.viewport_px);
            let parts = from.zip(detail::places(frame, small, size));
            let mut pass = crate::light::begin(&mut enc, target, LoadOp::Load, "d3_enlarge");
            enlarge.draw(gpu, &mut pass, parts);
        }
        gpu.queue.submit([enc.finish()]);
        self.last_tonemap_passes += 1;
        self.terrain.finish_frame();
        self.finish_skin_frame();
    }

    fn render_one(
        &mut self,
        gpu: &Gpu,
        size: [u32; 2],
        curr_3d: &DrawList3d,
        f3d: &Frame3d,
        s_res: u32,
        clear_hdr: bool,
    ) {
        let lin = |r: game::Rgba| [r.r, r.g, r.b].map(srgb_to_linear);
        let (mut draws, mut opaque_jobs) = (Vec::new(), Vec::new());
        let mut pack_prim = |inst: &render_core::frame3d::Instance3d| {
            let DrawKind3d::Primitive(shape) = inst.kind else {
                return None;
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
            let idx = draws.len() as u32;
            draws.push(DrawUniform3d {
                model,
                normal_cols,
                base_color: [br, bg, bb, byte(m.base_color.rgba().a)],
                emissive: [er * es, eg * es, eb * es, 0.0],
                params: [byte(m.roughness), byte(m.metallic), 0.5, sh],
                ..DrawUniform3d::zeroed()
            });
            Some((idx, shape, m.double_sided, inst.cast_shadows))
        };
        for inst in &f3d.opaque_draws {
            if let Some(job) = pack_prim(inst) {
                opaque_jobs.push(job);
            }
        }
        let (mut blend_draws, mut trans_shadow) = (Vec::new(), Vec::new());
        for inst in &f3d.transparent_draws {
            if let Some((idx, shape, dbl, cast)) = pack_prim(inst) {
                if cast {
                    trans_shadow.push((idx, shape, dbl, cast));
                }
                blend_draws.push((inst.cam_space_z, BlendDraw::Prim(idx, shape, dbl)));
            }
        }
        let mesh_jobs = self.pack_meshes(gpu, curr_3d, f3d, &mut draws, &mut blend_draws);
        let (skin_jobs, skins) = self.pack_skinned(gpu, curr_3d, f3d, &mut draws, &mut blend_draws);
        let (mut t_jobs, mut t_bounds) = (Vec::new(), Vec::new());
        for &(id, ii, orig, cast) in &f3d.terrains {
            if let Some(key) = self
                .terrain
                .ensure_item(gpu, id, &curr_3d.items()[ii as usize].2)
            {
                let ct = &self.terrain.entries[&key];
                if cast {
                    let b = ct.3;
                    t_bounds.push(([orig[0] + b[0], orig[1] + b[1], orig[2] + b[2]], b[3]));
                }
                let (model, nc) = model_and_normal(orig, [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
                for &(m, st, cnt) in &ct.2 {
                    let ([r, g, b], f) = (lin(m.base_color.rgba()), |v| f32::from(v) / 255.0);
                    let t = |s| u8::from(m.shading == s);
                    let sh = f32::from(t(Shading3d::Toon) + 2 * t(Shading3d::Unlit));
                    let mut du = DrawUniform3d::zeroed();
                    (du.model, du.normal_cols) = (model, nc);
                    du.base_color = [r, g, b, f(m.base_color.rgba().a)];
                    du.params = [f(m.roughness), f(m.metallic), 0.5, sh];
                    t_jobs.push((draws.len() as u32, key, st, cnt, m.double_sided, cast));
                    draws.push(du);
                }
            }
        }
        let splat_jobs = splat::prepare_splats(self, gpu, f3d, &mut t_bounds);
        let nanite_batch = nanite::prepare_clusters(self, gpu, f3d, &mut t_bounds);
        let mut lights_ubo = pack_lights_env(curr_3d, f3d, &t_bounds, &lin, s_res);
        let sdf_active = f3d.sdf_scene.is_some();
        let neural_cfg = if sdf_active {
            None
        } else {
            f3d.neural_refine.filter(|c| c.enabled)
        };
        let many_light_mode =
            neural_cfg.map_or(game::d3::ManyLightMode3d::Off, |c| c.lighting_mode);
        if many_light_mode != game::d3::ManyLightMode3d::Off {
            // Delegate ALL point lights to the deferred Naive / ReSTIR DI solver so zero lights are double-lit!
            lights_ubo.dir_hemi[3][3] = 0.0;
        }
        let shadow_on = !sdf_active && lights_ubo.shadow_params[0] > 0.5;
        let lf = [0, 1, 2].map(|i| lights_ubo.dir_hemi[0][i]);
        let (mut bb_mask, mut bb_sh) = (Vec::new(), Vec::new());
        for bb in &f3d.billboards {
            use {DrawItem3d::Billboard as Bb, game::AtlasRect as Ar};
            let Bb {
                mode,
                sprite: sp,
                frame: fr,
                tint,
                alpha_mode: am,
                cast_shadows: cs,
                ..
            } = curr_3d.items()[bb.item_index as usize].2
            else {
                continue;
            };
            let (atlas, p) = (sp.atlas(), bb.cam_rel_pos);
            let [w, h] = self.ensure_atlas(gpu, atlas).map(|v| v as f32);
            let r = sp.rect(fr).unwrap_or(Ar::new(0, 0, 0, 1, 1));
            let ns = atlas.normal_of(sp);
            let nr = ns.and_then(|s| s.rect(fr)).unwrap_or(r);
            let u = |q: Ar| [0, 1, 2, 3].map(|i| [q.x, q.y, q.w, q.h][i] as f32 / [w, h, w, h][i]);
            let cut = if let AlphaMode3d::Mask { cutoff } = am {
                f32::from(cutoff) / 255.0
            } else {
                -1.0
            };
            let ([tr, tg, tb], a) = (lin(tint.rgba()), f32::from(tint.rgba().a) / 255.0);
            let p3 = [r.page as f32, nr.page as f32, f32::from(ns.is_some()), 0.0];
            let mut du = DrawUniform3d::zeroed();
            du.model = bb_model(mode, f3d.camera_rot, p, bb.size, None);
            du.normal_cols = [u(r), u(nr), p3];
            du.base_color = [tr, tg, tb, a];
            du.params = [0.85, 0.0, cut, 0.0];
            let (idx, key) = (draws.len() as u32, atlas as *const game::Atlas as usize);
            draws.push(du);
            if am == AlphaMode3d::Blend {
                blend_draws.push((bb.cam_space_z, BlendDraw::Bb(idx, key)));
            } else {
                bb_mask.push((idx, key));
            }
            if shadow_on && cs {
                du.model = bb_model(mode, f3d.camera_rot, p, bb.size, Some(lf));
                bb_sh.push((draws.len() as u32, key));
                draws.push(du);
            }
        }
        blend_draws.sort_by(|a, b| a.0.total_cmp(&b.0));
        let vp = f3d.viewport_px;
        let (cvp, crot) = (f3d.camera_view_proj, f3d.camera_rot);
        let p00: f32 = (0..4).map(|k| cvp[k][0] * crot[0][k]).sum();
        let p11: f32 = (0..4).map(|k| cvp[k][1] * crot[1][k]).sum();
        let inv = if cvp[3][3] > 0.5 || p00.abs() < 1e-6 || p11.abs() < 1e-6 {
            [0.0, 0.0]
        } else {
            [1.0 / p00, 1.0 / p11]
        };
        let prev_vp = self
            .neural_pipes
            .as_ref()
            .and_then(|np| np.prev_view_proj)
            .unwrap_or(f3d.prev_camera_view_proj);
        let cam_ubo = CameraUniform3d {
            view_proj: cvp,
            cam_rot: crot,
            params: [inv[0], inv[1], vp[2] as f32, vp[3] as f32],
            prev_view_proj: prev_vp,
        };
        self.ensure_draw_capacity(gpu, draws.len().max(1));
        self.sync_skin_buffers(gpu, &skins);
        let wr = |b, v| gpu.queue.write_buffer(b, 0, v);
        wr(&self.camera_buf, bytemuck::bytes_of(&cam_ubo));
        wr(&self.lights_buf, bytemuck::bytes_of(&lights_ubo));
        if !draws.is_empty() {
            wr(&self.draw_buf, bytemuck::cast_slice(&draws));
        }
        self.ensure_depth(gpu, size);
        self.ensure_hdr(gpu, size);
        self.ensure_shadow(gpu, if shadow_on { s_res } else { 1 });
        if let Some(sdf_frame) = &f3d.sdf_scene {
            if self.sdf_pipes.is_none() {
                self.sdf_pipes = Some(sdf::SdfPipes3d::new(
                    gpu,
                    &self.frame_layout,
                    self.hdr_format,
                ));
            }
            if let Some(sp) = &mut self.sdf_pipes {
                sp.upload(gpu, sdf_frame);
            }
        }
        if neural_cfg.is_some() {
            if self.nanite_pipes.is_none() {
                self.nanite_pipes = Some(nanite::NanitePipes3d::new(
                    gpu,
                    &self.frame_layout,
                    &self.shadow_layout,
                    self.hdr_format,
                ));
            }
            if self.neural_pipes.is_none() {
                let dl = &self
                    .nanite_pipes
                    .as_ref()
                    .expect("just created")
                    .draw_layout;
                self.neural_pipes = Some(neural::NeuralPipes3d::new(
                    gpu,
                    &self.frame_layout,
                    dl,
                    &self.shadow_layout,
                    self.hdr_format,
                ));
            }
            let frame_idx = {
                let np = self.neural_pipes.as_mut().expect("just ensured");
                np.ensure_targets(gpu, size, self.hdr_format);
                if let Some(cfg) = neural_cfg {
                    np.write_uniform(gpu, cfg, vp, f3d.camera_eye_mod);
                }
                np.frame_index
            };
            if many_light_mode != game::d3::ManyLightMode3d::Off {
                if self.restir_pipes.is_none() {
                    self.restir_pipes = Some(restir::ReStirPipes3d::new(gpu, &self.frame_layout));
                }
                let nt = self
                    .neural_pipes
                    .as_ref()
                    .and_then(|np| np.targets.as_ref())
                    .expect("neural targets ensured");
                let rp = self.restir_pipes.as_mut().expect("just ensured");
                rp.ensure_targets(gpu, nt);
                rp.upload_lights(gpu, curr_3d, f3d, frame_idx);
            }
        }
        let (line_depth_cnt, line_xray_cnt) = if !f3d.depth_lines.is_empty()
            || !f3d.xray_lines.is_empty()
        {
            if self.line_pipes.is_none() {
                self.line_pipes = Some(LinePipes3d::new(gpu, &self.frame_layout, self.hdr_format));
            }
            self.line_pipes.as_mut().expect("just initialized").upload(
                gpu,
                &f3d.depth_lines,
                &f3d.xray_lines,
            )
        } else {
            (0, 0)
        };
        let depth_view = &self.depth.as_ref().expect("just ensured").2;
        let hdr_view = &self.hdr.as_ref().expect("just ensured").2;
        let (_, _, shadow_view, shadow_group) = self.shadow.as_ref().expect("just ensured");
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let da = RenderPassDepthStencilAttachment {
                view: shadow_view,
                depth_ops: Some(ops(LoadOp::Clear(1.0))),
                stencil_ops: None,
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("d3_shadow_pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(da),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if shadow_on {
                pass.set_pipeline(&self.shadow_pipe);
                pass.set_bind_group(0, &self.frame_group, &[]);
                for &(i, shape, _, cast) in opaque_jobs.iter().chain(&trans_shadow) {
                    if !cast {
                        continue;
                    }
                    let mesh = &self.primitives[&shape];
                    pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
                    pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                    pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                    pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                }
                self.draw_ter(&mut pass, &t_jobs, None);
                if let Some(mp) = &self.model_pipes {
                    for &job in &mesh_jobs {
                        if job.cast {
                            draw_mesh_pass(
                                self,
                                &mut pass,
                                job,
                                [&mp.shadow_pipe, &mp.shadow_pipe],
                                false,
                            );
                        }
                    }
                }
                if let Some(sp) = &self.skin_pipes {
                    for &job in &skin_jobs {
                        if job.cast {
                            draw_skinned_pass(
                                self,
                                &mut pass,
                                job,
                                [&sp.shadow_pipe, &sp.shadow_pipe],
                                false,
                            );
                        }
                    }
                }
                self.draw_bbs(&mut pass, 2, &bb_sh);
                if let Some(sp) = &self.splat_pipes {
                    sp.draw_shadow(&mut pass, &splat_jobs);
                }
                if let Some(np) = &self.nanite_pipes {
                    np.draw_shadow(&mut pass, &nanite_batch);
                }
            }
        }
        if sdf_active && let Some(sdf_p) = &self.sdf_pipes {
            let ca = RenderPassColorAttachment {
                view: hdr_view,
                depth_slice: None,
                resolve_target: None,
                ops: ops(if clear_hdr {
                    LoadOp::Clear(wgpu::Color::BLACK)
                } else {
                    LoadOp::Load
                }),
            };
            let da = RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(ops(LoadOp::Clear(1.0))),
                stencil_ops: None,
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("d3_sdf_raymarch_pass"),
                color_attachments: &[Some(ca)],
                depth_stencil_attachment: Some(da),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            set_vp(&mut pass, vp);
            pass.set_bind_group(0, &self.frame_group, &[]);
            pass.set_bind_group(1, &sdf_p.bind_group, &[]);
            pass.set_pipeline(&sdf_p.pipe);
            pass.draw(0..3, 0..1);
            // Composite volumetric 3DGS VFX (footprints, dust, wounds, roar) against exact SDF frag_depth!
            if let Some(sp) = &self.splat_pipes {
                sp.draw_main(&mut pass, shadow_group, &splat_jobs);
            }
            if let Some(lp) = &self.line_pipes {
                lp.draw(&mut pass, &self.frame_group, line_depth_cnt, line_xray_cnt);
            }
        } else if let (Some(ncfg), Some(neural_p)) = (neural_cfg, &self.neural_pipes) {
            let tgts = neural_p.targets.as_ref().expect("neural targets ensured");
            let curr = neural_p.ping;

            // Pass 1: Lightweight Core 3D Scene MRT G-Buffer Pass (base color, normals+rough, motion+depth, albedo+AO)
            {
                let clear_op = if clear_hdr {
                    LoadOp::Clear(wgpu::Color::BLACK)
                } else {
                    LoadOp::Load
                };
                let ca0 = RenderPassColorAttachment {
                    view: &tgts.base_color.1,
                    depth_slice: None,
                    resolve_target: None,
                    ops: ops(clear_op),
                };
                let ca1 = RenderPassColorAttachment {
                    view: &tgts.normal_rough[curr].1,
                    depth_slice: None,
                    resolve_target: None,
                    ops: ops(LoadOp::Clear(wgpu::Color {
                        r: 0.0,
                        g: 1.0,
                        b: 0.0,
                        a: 1.0,
                    })),
                };
                let ca2 = RenderPassColorAttachment {
                    view: &tgts.motion_depth[curr].1,
                    depth_slice: None,
                    resolve_target: None,
                    ops: ops(LoadOp::Clear(wgpu::Color {
                        r: 0.0,
                        g: 0.0,
                        b: 160.0,
                        a: 0.0,
                    })),
                };
                let ca3 = RenderPassColorAttachment {
                    view: &tgts.albedo_mat.1,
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
                    label: Some("d3_neural_gbuf_pass"),
                    color_attachments: &[Some(ca0), Some(ca1), Some(ca2), Some(ca3)],
                    depth_stencil_attachment: Some(da),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                set_vp(&mut pass, vp);
                pass.set_bind_group(0, &self.frame_group, &[]);
                pass.set_pipeline(&neural_p.sky_pipe);
                pass.draw(0..3, 0..1);
                pass.set_bind_group(2, shadow_group, &[]);
                if let Some(np) = &self.nanite_pipes {
                    neural_p.draw_clusters_gbuf(&mut pass, np, &nanite_batch);
                }
            }

            // Pass 1.5: Many-Light Direct Illumination (ReSTIR DI Spatiotemporal Resampling OR Naive All-Lights!)
            match (many_light_mode, &self.restir_pipes) {
                (game::d3::ManyLightMode3d::NaiveAllLights, Some(rp)) => {
                    let rt = rp.targets.as_ref().expect("restir targets ensured");
                    let ca = RenderPassColorAttachment {
                        view: &tgts.restir_direct[curr].1,
                        depth_slice: None,
                        resolve_target: None,
                        ops: ops(LoadOp::Clear(wgpu::Color::BLACK)),
                    };
                    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("d3_restir_naive_pass"),
                        color_attachments: &[Some(ca)],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    set_vp(&mut pass, vp);
                    pass.set_pipeline(&rp.naive_pipe);
                    pass.set_bind_group(0, &self.frame_group, &[]);
                    pass.set_bind_group(1, &rt.naive_groups[curr], &[]);
                    pass.draw(0..3, 0..1);
                }
                (game::d3::ManyLightMode3d::ReStirDi, Some(rp)) => {
                    let rt = rp.targets.as_ref().expect("restir targets ensured");
                    // ReSTIR Pass A: Initial Candidate RIS (12 lights) + Visibility Ray + Temporal Reuse
                    {
                        let ca = RenderPassColorAttachment {
                            view: &rt.res_temp.1,
                            depth_slice: None,
                            resolve_target: None,
                            ops: ops(LoadOp::Clear(wgpu::Color {
                                r: -1.0,
                                g: 0.0,
                                b: 0.0,
                                a: 0.0,
                            })),
                        };
                        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("d3_restir_temporal_pass"),
                            color_attachments: &[Some(ca)],
                            depth_stencil_attachment: None,
                            timestamp_writes: None,
                            occlusion_query_set: None,
                            multiview_mask: None,
                        });
                        set_vp(&mut pass, vp);
                        pass.set_pipeline(&rp.temporal_pipe);
                        pass.set_bind_group(0, &self.frame_group, &[]);
                        pass.set_bind_group(1, &rt.temporal_groups[curr], &[]);
                        pass.draw(0..3, 0..1);
                    }
                    // ReSTIR Pass B: Spatial Neighbor Reuse (6 disk neighbors) + Final Soft Shadow Shading
                    {
                        let ca_dir = RenderPassColorAttachment {
                            view: &tgts.restir_direct[curr].1,
                            depth_slice: None,
                            resolve_target: None,
                            ops: ops(LoadOp::Clear(wgpu::Color::BLACK)),
                        };
                        let ca_res = RenderPassColorAttachment {
                            view: &rt.res_hist[curr].1,
                            depth_slice: None,
                            resolve_target: None,
                            ops: ops(LoadOp::Clear(wgpu::Color {
                                r: -1.0,
                                g: 0.0,
                                b: 0.0,
                                a: 0.0,
                            })),
                        };
                        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("d3_restir_spatial_pass"),
                            color_attachments: &[Some(ca_dir), Some(ca_res)],
                            depth_stencil_attachment: None,
                            timestamp_writes: None,
                            occlusion_query_set: None,
                            multiview_mask: None,
                        });
                        set_vp(&mut pass, vp);
                        pass.set_pipeline(&rp.spatial_pipe);
                        pass.set_bind_group(0, &self.frame_group, &[]);
                        pass.set_bind_group(1, &rt.spatial_groups[curr], &[]);
                        pass.draw(0..3, 0..1);
                    }
                }
                _ => {
                    // Clear restir_direct to black when many-light deferred lighting is Off
                    let ca = RenderPassColorAttachment {
                        view: &tgts.restir_direct[curr].1,
                        depth_slice: None,
                        resolve_target: None,
                        ops: ops(LoadOp::Clear(wgpu::Color::BLACK)),
                    };
                    let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("d3_restir_clear_pass"),
                        color_attachments: &[Some(ca)],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                }
            }

            // Pass 2: Real-Time Neural Radiance Caching & AI Ray Reconstruction Post-Process Pass
            {
                let ca_hdr = RenderPassColorAttachment {
                    view: hdr_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: ops(if clear_hdr {
                        LoadOp::Clear(wgpu::Color::BLACK)
                    } else {
                        LoadOp::Load
                    }),
                };
                let ca_hist = RenderPassColorAttachment {
                    view: &tgts.radiance_hist[curr].1,
                    depth_slice: None,
                    resolve_target: None,
                    ops: ops(LoadOp::Clear(wgpu::Color::BLACK)),
                };
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("d3_neural_refine_pass"),
                    color_attachments: &[Some(ca_hdr), Some(ca_hist)],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                set_vp(&mut pass, vp);
                pass.set_pipeline(&neural_p.refine_pipe);
                pass.set_bind_group(0, &self.frame_group, &[]);
                pass.set_bind_group(1, &tgts.refine_groups[curr], &[]);
                pass.draw(0..3, 0..1);
            }

            // Pass 3: Composite overlays, primitives, debug wireframes & volumetric 3DGS VFX against exact Depth24Plus
            if ncfg.debug_view == 0
                && (!opaque_jobs.is_empty()
                    || !blend_draws.is_empty()
                    || !bb_mask.is_empty()
                    || !splat_jobs.is_empty()
                    || line_depth_cnt > 0
                    || line_xray_cnt > 0)
            {
                let ca = RenderPassColorAttachment {
                    view: hdr_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: ops(LoadOp::Load),
                };
                let da = RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(ops(LoadOp::Load)),
                    stencil_ops: None,
                };
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("d3_neural_overlay_pass"),
                    color_attachments: &[Some(ca)],
                    depth_stencil_attachment: Some(da),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                set_vp(&mut pass, vp);
                pass.set_bind_group(0, &self.frame_group, &[]);
                pass.set_bind_group(1, &self.draw_group, &[0]);
                pass.set_bind_group(2, shadow_group, &[]);
                for &(i, shape, dbl, _) in &opaque_jobs {
                    let mesh = &self.primitives[&shape];
                    pass.set_pipeline([&self.solid_cull, &self.solid_nocull][usize::from(dbl)]);
                    pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
                    pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                    pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                    pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                }
                pass.set_bind_group(3, shadow_group, &[]);
                self.draw_bbs(&mut pass, 0, &bb_mask);
                for &(_, kind) in &blend_draws {
                    match kind {
                        BlendDraw::Prim(i, sh, dbl) => {
                            let mesh = &self.primitives[&sh];
                            pass.set_pipeline(
                                [&self.blend_cull, &self.blend_nocull][usize::from(dbl)],
                            );
                            pass.set_bind_group(2, shadow_group, &[]);
                            pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
                            pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                            pass.set_index_buffer(
                                mesh.index_buffer.slice(..),
                                wgpu::IndexFormat::Uint16,
                            );
                            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                        }
                        BlendDraw::Bb(i, key) => {
                            pass.set_bind_group(3, shadow_group, &[]);
                            self.draw_bbs(&mut pass, 1, &[(i, key)]);
                        }
                        BlendDraw::Mesh(job) => {
                            if let Some(mp) = &self.model_pipes {
                                pass.set_bind_group(2, shadow_group, &[]);
                                draw_mesh_pass(
                                    self,
                                    &mut pass,
                                    job,
                                    [&mp.blend_cull, &mp.blend_nocull],
                                    true,
                                );
                            }
                        }
                        BlendDraw::Skinned(job) => {
                            if let Some(sp) = &self.skin_pipes {
                                pass.set_bind_group(2, shadow_group, &[]);
                                draw_skinned_pass(
                                    self,
                                    &mut pass,
                                    job,
                                    [&sp.blend_cull, &sp.blend_nocull],
                                    true,
                                );
                            }
                        }
                    }
                }
                if let Some(sp) = &self.splat_pipes {
                    sp.draw_main(&mut pass, shadow_group, &splat_jobs);
                }
                if let Some(lp) = &self.line_pipes {
                    lp.draw(&mut pass, &self.frame_group, line_depth_cnt, line_xray_cnt);
                }
            }
        } else {
            let ca = RenderPassColorAttachment {
                view: hdr_view,
                depth_slice: None,
                resolve_target: None,
                ops: ops(if clear_hdr {
                    LoadOp::Clear(wgpu::Color::BLACK)
                } else {
                    LoadOp::Load
                }),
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
            pass.set_bind_group(2, shadow_group, &[]);
            for &(i, shape, dbl, _) in &opaque_jobs {
                let mesh = &self.primitives[&shape];
                pass.set_pipeline([&self.solid_cull, &self.solid_nocull][usize::from(dbl)]);
                pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }
            self.draw_ter(
                &mut pass,
                &t_jobs,
                Some([&self.solid_cull, &self.solid_nocull]),
            );
            if let Some(mp) = &self.model_pipes {
                let ps = [&mp.solid_cull, &mp.solid_nocull];
                for &job in &mesh_jobs {
                    draw_mesh_pass(self, &mut pass, job, ps, true);
                }
            }
            if let Some(sp) = &self.skin_pipes {
                let ps = [&sp.solid_cull, &sp.solid_nocull];
                for &job in &skin_jobs {
                    draw_skinned_pass(self, &mut pass, job, ps, true);
                }
            }
            if let Some(np) = &self.nanite_pipes {
                np.draw_main(&mut pass, &nanite_batch);
            }
            pass.set_bind_group(3, shadow_group, &[]);
            self.draw_bbs(&mut pass, 0, &bb_mask);
            for &(_, kind) in &blend_draws {
                match kind {
                    BlendDraw::Prim(i, sh, dbl) => {
                        let mesh = &self.primitives[&sh];
                        pass.set_pipeline([&self.blend_cull, &self.blend_nocull][usize::from(dbl)]);
                        pass.set_bind_group(2, shadow_group, &[]);
                        pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
                        pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                        pass.set_index_buffer(
                            mesh.index_buffer.slice(..),
                            wgpu::IndexFormat::Uint16,
                        );
                        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                    }
                    BlendDraw::Bb(i, key) => {
                        pass.set_bind_group(3, shadow_group, &[]);
                        self.draw_bbs(&mut pass, 1, &[(i, key)]);
                    }
                    BlendDraw::Mesh(job) => {
                        if let Some(mp) = &self.model_pipes {
                            pass.set_bind_group(2, shadow_group, &[]);
                            draw_mesh_pass(
                                self,
                                &mut pass,
                                job,
                                [&mp.blend_cull, &mp.blend_nocull],
                                true,
                            );
                        }
                    }
                    BlendDraw::Skinned(job) => {
                        if let Some(sp) = &self.skin_pipes {
                            pass.set_bind_group(2, shadow_group, &[]);
                            draw_skinned_pass(
                                self,
                                &mut pass,
                                job,
                                [&sp.blend_cull, &sp.blend_nocull],
                                true,
                            );
                        }
                    }
                }
            }
            if let Some(sp) = &self.splat_pipes {
                sp.draw_main(&mut pass, shadow_group, &splat_jobs);
            }
            if let Some(lp) = &self.line_pipes {
                lp.draw(&mut pass, &self.frame_group, line_depth_cnt, line_xray_cnt);
            }
        }
        let submit_t0 = std::time::Instant::now();
        gpu.queue.submit([enc.finish()]);
        gpu.queue.on_submitted_work_done(move || {
            let us = submit_t0.elapsed().as_micros().min(u128::from(u32::MAX)) as u32;
            game::d3::record_gpu_frame_time_us(us);
        });
        if neural_cfg.is_some()
            && let Some(np) = &mut self.neural_pipes
        {
            np.advance_frame(cvp, nanite_batch.curr_models);
        }
    }
}

fn pack_lights_env(
    curr_3d: &DrawList3d,
    f3d: &Frame3d,
    t_bounds: &[([f32; 3], f32)],
    lin: &impl Fn(game::Rgba) -> [f32; 3],
    s_res: u32,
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
    let mut dir_shadows = false;
    for (_, _, item) in curr_3d.items() {
        if let DrawItem3d::Light {
            kind: Light3dKind::Directional { direction },
            color,
            intensity,
            shadows,
        } = *item
        {
            let [dx, dy, dz] = norm3(direction);
            let [r, g, b] = lin(color.rgba());
            u.dir_hemi[0] = [dx, dy, dz, 1.0];
            u.dir_hemi[1] = [r, g, b, fx(intensity)];
            dir_shadows = shadows;
            break;
        }
    }
    if dir_shadows {
        let [dx, dy, dz] = [u.dir_hemi[0][0], u.dir_hemi[0][1], u.dir_hemi[0][2]];
        (u.shadow_vp, u.shadow_params) = dir_shadow_vp([dx, dy, dz], curr_3d, f3d, t_bounds, s_res);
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

fn dir_shadow_vp(
    fwd: [f32; 3],
    curr_3d: &DrawList3d,
    f3d: &Frame3d,
    t_bounds: &[([f32; 3], f32)],
    s_res: u32,
) -> ([[f32; 4]; 4], [f32; 4]) {
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let norm = |v: [f32; 3]| {
        let l = dot(v, v).sqrt().max(1e-6);
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let up_ref = if fwd[1].abs() > 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let right = norm(cross(fwd, up_ref));
    let up = cross(right, fwd);
    let (mut min_b, mut max_b) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut any = false;
    for inst in f3d.opaque_draws.iter().chain(&f3d.transparent_draws) {
        if !inst.cast_shadows {
            continue;
        }
        any = true;
        let r = 0.5
            * (inst.scale[0] * inst.scale[0]
                + inst.scale[1] * inst.scale[1]
                + inst.scale[2] * inst.scale[2])
                .sqrt()
            + 2.0;
        let c = [
            dot(inst.cam_rel_pos, right),
            dot(inst.cam_rel_pos, up),
            dot(inst.cam_rel_pos, fwd),
        ];
        for i in 0..3 {
            min_b[i] = min_b[i].min(c[i] - r);
            max_b[i] = max_b[i].max(c[i] + r);
        }
    }
    for bb in &f3d.billboards {
        let DrawItem3d::Billboard {
            cast_shadows: true, ..
        } = curr_3d.items()[bb.item_index as usize].2
        else {
            continue;
        };
        any = true;
        let (r, p) = (0.5 * bb.size[0].hypot(bb.size[1]) + 2.0, bb.cam_rel_pos);
        let c = [dot(p, right), dot(p, up), dot(p, fwd)];
        for i in 0..3 {
            (min_b[i], max_b[i]) = (min_b[i].min(c[i] - r), max_b[i].max(c[i] + r));
        }
    }
    for &(p, r) in t_bounds {
        any = true;
        let c = [dot(p, right), dot(p, up), dot(p, fwd)];
        for i in 0..3 {
            (min_b[i], max_b[i]) = (min_b[i].min(c[i] - r), max_b[i].max(c[i] + r));
        }
    }
    if !any {
        return ([[0.0; 4]; 4], [0.0; 4]);
    }
    min_b[2] -= 6.0;
    max_b[2] += 4.0;
    let [sx, sy, sz] = [
        2.0 / (max_b[0] - min_b[0]).max(1.0),
        2.0 / (max_b[1] - min_b[1]).max(1.0),
        1.0 / (max_b[2] - min_b[2]).max(1.0),
    ];
    let tx = -(max_b[0] + min_b[0]) * 0.5 * sx;
    let ty = -(max_b[1] + min_b[1]) * 0.5 * sy;
    let tz = -min_b[2] * sz;
    let vp = [
        [right[0] * sx, up[0] * sy, fwd[0] * sz, 0.0],
        [right[1] * sx, up[1] * sy, fwd[1] * sz, 0.0],
        [right[2] * sx, up[2] * sy, fwd[2] * sz, 0.0],
        [tx, ty, tz, 1.0],
    ];
    let texel = 1.0 / s_res as f32;
    let n_bias = (2.0 / sx.min(sy)) * texel * 2.0;
    (vp, [1.0, texel, n_bias, 0.0])
}
