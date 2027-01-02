//! 3D wgpu rendering state, pipelines, and frame draw recording.

pub mod aov;
pub mod blobs;
mod crowd;
mod cuts;
pub mod detail;
pub mod fields;
pub mod generated;
pub mod generated_corners;
mod kept_maps;
mod lamps;
pub mod light_cells;
pub mod lighting;
pub mod lines;
pub mod lit;
pub mod models;
pub mod near;
pub mod particles;
mod pieces;
pub mod pipelines;
pub mod rigged;
mod sight;
pub mod skin;
pub mod splat_facing;
pub mod splat_gpu;
mod splat_live;
pub mod splat_live_gpu;
pub mod splat_order;
pub mod splat_pose;
pub mod splats;
mod streaming;
pub mod subsurface;
pub mod terrain;
pub mod tex_decode;
pub mod upload;
pub use aov::*;
pub use blobs::BlobStats3d;
pub use fields::FieldStats3d;
pub use generated::GeneratedStats3d;
pub use lamps::LampShadowStats3d;
pub use lighting::LightingStats3d;
pub use models::*;
pub use pieces::{ONE_PIECE_RGB, cluster_rgb, detail_level_rgb};
pub use pipelines::*;
pub use sight::ViewStats3d;
pub use skin::*;
pub use streaming::{StreamedPart3d, StreamingStats3d};
pub use subsurface::SubsurfaceStats3d;
pub use tex_decode::decode_block_mip;
pub use upload::*;

use crate::gpu::Gpu;
use bytemuck::Zeroable;
use game::d3::{AlphaMode3d, BillboardMode, DrawItem3d, DrawList3d, Light3dKind, Shading3d, Sky3d};
use lamps::{LampMap, MapJobs};
use light_cells::{CellLight, cell_lights, norm3};
use lighting::Look;
use render_core::frame3d::{DrawKind3d, Frame3d, build_frames_3d};
use render_core::game_frame::GameFrame;
use render_core::palette::srgb_to_linear;
use render_core::view3d::Box3;
use sight::Jobs;
use wgpu::{
    LoadOp, Operations, RenderPassColorAttachment, RenderPassDepthStencilAttachment, StoreOp,
};

#[derive(Clone, Copy)]
pub(in crate::d3) enum BlendDraw {
    Prim(u32, game::d3::Primitive3d, bool),
    Bb(u32, usize),
    Mesh(MeshJob),
    Skinned(SkinnedJob),
    Particles(particles::ParticleJob),
    Splats(splats::SplatJob),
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

/// The square that a billboard's matrix moves.
const QUAD: Box3 = Box3 {
    middle: [0.0; 3],
    half: [1.0, 1.0, 0.0],
};

/// How far toward a lamp a billboard is out of its own shadow, whose square is turned to the lamp: half its diagonal, or
/// for one that stays upright half its width along the ground, as a number below 0. One that does not turn is in it.
fn own_shadow(mode: BillboardMode, [width, height]: [f32; 2]) -> f32 {
    match mode {
        BillboardMode::Spherical => 0.5 * width.hypot(height),
        BillboardMode::CylindricalY => -0.5 * width.abs(),
        BillboardMode::Fixed(_) => 0.0,
    }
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

    pub fn cached_model(&self, id: game::d3::Mesh3dId) -> Option<&CachedModel3d> {
        self.model_cache.get(id)
    }

    pub fn ensure_model(&mut self, gpu: &Gpu, id: game::d3::Mesh3dId) -> Option<&CachedModel3d> {
        self.ensure_model_pipes(gpu);
        let pipes = self.model_pipes.as_ref().expect("just initialized");
        self.model_cache.ensure(gpu, pipes, id)
    }

    /// What was wrong with models that were loaded since the last call, each thing once.
    pub fn take_model_messages(&mut self) -> Vec<String> {
        self.model_cache.take_messages()
    }

    pub(super) fn ensure_model_pipes(&mut self, gpu: &Gpu) {
        if self.model_pipes.is_none() {
            self.model_pipes = Some(ModelPipelines::new(self, gpu));
        }
    }

    /// Releases the meshes and the ground that games made and no longer draw. Called once for every frame, also those without 3D.
    pub(crate) fn finish_generated_frame(&mut self) {
        self.generated.finish_frame();
        self.fields.finish_frame();
        self.blobs.finish_frame();
        self.streaming.finish_frame();
    }

    fn draw_bbs(&self, pass: &mut wgpu::RenderPass<'_>, p: usize, list: &[(u32, usize)]) {
        if list.is_empty() {
            return;
        }
        pass.set_pipeline(self.lit_billboards(p).unwrap_or(&self.bb_pipes[p]));
        for &(i, key) in list {
            pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
            pass.set_bind_group(2, &self.atlases[&key].0, &[]);
            pass.draw(0..6, 0..1);
        }
    }

    /// Preserve order and dynamic uniforms, binding shared state once per run.
    /// Every invocation starts with unknown state, including after a pass switch.
    pub(super) fn draw_primitives(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        jobs: &[(u32, game::d3::Primitive3d, bool)],
        pipes: [&wgpu::RenderPipeline; 2],
    ) {
        let mut previous = None;
        let mut bound = None;
        let mut count = 0;
        for &(i, shape, dbl) in jobs {
            if previous != Some(dbl) {
                pass.set_pipeline(pipes[usize::from(dbl)]);
                previous = Some(dbl);
            }
            if bound != Some(shape) {
                let mesh = &self.primitives[&shape];
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                bound = Some(shape);
                count = mesh.index_count;
            }
            pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
            pass.draw_indexed(0..count, 0, 0..1);
        }
    }

    pub(super) fn draw_ter(
        &self,
        p: &mut wgpu::RenderPass<'_>,
        jobs: &[terrain::TerrainJob],
        pipes: [&wgpu::RenderPipeline; 2],
    ) {
        // Each invocation starts with unknown state. Terrain parts share
        // geometry within a chunk but may change culling independently.
        let mut geometry = None;
        let mut culling = None;
        #[cfg(feature = "crowd-profile")]
        let mut binds = (0, 0);
        for &(i, key, st, cnt, dbl) in jobs {
            if culling != Some(dbl) {
                p.set_pipeline(pipes[usize::from(dbl)]);
                culling = Some(dbl);
                #[cfg(feature = "crowd-profile")]
                {
                    binds.0 += 1;
                }
            }
            if geometry != Some(key) {
                let ct = &self.terrain.entries[&key];
                p.set_vertex_buffer(0, ct.0.slice(..));
                p.set_index_buffer(ct.1.slice(..), wgpu::IndexFormat::Uint32);
                geometry = Some(key);
                #[cfg(feature = "crowd-profile")]
                {
                    binds.1 += 1;
                }
            }
            p.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
            p.draw_indexed(st..(st + cnt), 0, 0..1);
        }
        #[cfg(feature = "crowd-profile")]
        if !jobs.is_empty() {
            crate::crowd_profile::record(|c| {
                c.terrain_pipelines += binds.0;
                c.terrain_geometry += binds.1;
            });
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
        self.begin_subsurface();
        self.views.stats = ViewStats3d::default();
        self.lamp_shadows = LampShadowStats3d::default();
        let Some((last, earlier)) = frames.split_last() else {
            self.finish_generated_frame();
            self.release_lighting();
            return;
        };
        match lamps::lighting_of(frame.curr_3d) {
            Some(setting) => {
                let atlas = self.lamp_atlas(gpu, frame.curr_3d, reduced);
                self.begin_lighting(gpu, setting, (small, atlas), reduced);
            }
            None => self.release_lighting(),
        }
        self.begin_splat_frame();
        self.begin_blob_frame(frame.curr_3d, &frames);
        self.stream(gpu, frame.curr_3d, &frames, reduced);
        let quality = (s_res, reduced);
        let lists = [frame.prev_3d, frame.curr_3d];
        // Submit before the next camera overwrites shared uniforms. Tone mapping
        // uses separate buffers, so it can share the last camera's encoder.
        for (i, f3d) in earlier.iter().enumerate() {
            let enc = self.render_one(gpu, small, lists, (f3d, i), quality);
            gpu.queue.submit([enc.finish()]);
        }
        let mut enc = self.render_one(gpu, small, lists, (last, earlier.len()), quality);
        self.ensure_tonemap_views(gpu, &frames, frame.curr_3d.effects());
        if small != size {
            self.ensure_small(gpu, small);
        }
        let enlarge = self.enlarge.as_mut().filter(|_| small != size);
        {
            let to = enlarge.as_ref().map_or(target, |e| &e.small.view);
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
        self.finish_generated_frame();
        self.finish_skin_frame();
    }

    fn render_one(
        &mut self,
        gpu: &Gpu,
        size: [u32; 2],
        lists: [&DrawList3d; 2],
        (f3d, camera): (&Frame3d, usize),
        (s_res, reduced_quality): (u32, bool),
    ) -> wgpu::CommandEncoder {
        let curr_3d = lists[1];
        let lin = |r: game::Rgba| [r.r, r.g, r.b].map(srgb_to_linear);
        self.cuts.clear();
        let mut lamps = self.choose_lamps(gpu, curr_3d, f3d, reduced_quality);
        let mut sight = self.sight_by(f3d, curr_3d, &lamps);
        let (mut draws, mut shapes) = (Vec::new(), Jobs::new());
        let mut pack_prim = |inst: &render_core::frame3d::Instance3d| {
            let DrawKind3d::Primitive(shape) = inst.kind else {
                return None;
            };
            let around = self.primitive_mesh(gpu, shape).around;
            let (model, normal_cols) = model_and_normal(inst.cam_rel_pos, inst.rot, inst.scale);
            let shown = sight.shows(&around.placed(&model), inst.cast_shadows);
            let shown = shown.of(inst.item_index);
            if shown.nowhere() {
                return Some((None, shown));
            }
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
            Some((Some((idx, shape, m.double_sided)), shown))
        };
        for inst in &f3d.opaque_draws {
            if let Some((Some(job), shown)) = pack_prim(inst) {
                shapes.add(job, shown);
            }
        }
        let (mut blend_draws, mut hidden) = (Vec::new(), Vec::new());
        for inst in &f3d.transparent_draws {
            let Some((job, shown)) = pack_prim(inst) else {
                continue;
            };
            if let Some(job) = job {
                shapes.cast(job, shown);
            }
            match job.filter(|_| shown.seen) {
                Some((idx, shape, dbl)) => {
                    blend_draws.push((inst.cam_space_z, BlendDraw::Prim(idx, shape, dbl)));
                }
                None => hidden.push(inst.cam_space_z),
            }
        }
        sight.hidden = hidden;
        let mut mesh_jobs = self.pack_meshes(
            gpu,
            curr_3d,
            f3d,
            reduced_quality,
            &mut sight,
            (&mut draws, &mut blend_draws),
        );
        let (mut skin_jobs, mut skins) = self.pack_skinned(
            gpu,
            curr_3d,
            f3d,
            reduced_quality,
            &mut sight,
            (&mut draws, &mut blend_draws, &mut mesh_jobs),
        );
        let out = (&mut draws, &mut blend_draws);
        self.pack_particles(gpu, lists, f3d, &mut sight, out);
        let (mut t_jobs, mut t_bounds) = (Jobs::new(), Vec::new());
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
                for (&(m, st, cnt), around) in ct.2.iter().zip(&ct.5) {
                    let shown = sight.shows(&around.placed(&model), cast).of(ii);
                    if shown.nowhere() {
                        continue;
                    }
                    let ([r, g, b], f) = (lin(m.base_color.rgba()), |v| f32::from(v) / 255.0);
                    let t = |s| u8::from(m.shading == s);
                    let sh = f32::from(t(Shading3d::Toon) + 2 * t(Shading3d::Unlit));
                    let mut du = DrawUniform3d::zeroed();
                    (du.model, du.normal_cols) = (model, nc);
                    du.base_color = [r, g, b, f(m.base_color.rgba().a)];
                    du.params = [f(m.roughness), f(m.metallic), 0.5, sh];
                    let job = (draws.len() as u32, key, st, cnt, m.double_sided);
                    t_jobs.add(job, shown);
                    draws.push(du);
                }
            }
        }
        let out = (&mut draws, &mut blend_draws, &mut mesh_jobs);
        self.pack_generated(gpu, curr_3d, f3d, &mut sight, out, &mut t_bounds);
        let posed = (&mut skin_jobs, &mut skins);
        let out = (&mut draws, &mut blend_draws, posed);
        self.pack_rigged(gpu, curr_3d, f3d, &mut sight, out, &mut t_bounds);
        let out = (&mut draws, &mut mesh_jobs);
        self.pack_fields(gpu, curr_3d, f3d, &mut sight, out, &mut t_bounds);
        let view = (f3d, camera);
        self.pack_splats(gpu, curr_3d, view, s_res, &mut draws, &mut t_bounds);
        let lights_ubo = pack_lights_env(curr_3d, f3d, &t_bounds, &lin, s_res);
        let shadow_on = lights_ubo.shadow_params[0] > 0.5;
        let casts = sight.casts(&lights_ubo);
        shapes.settle(&casts);
        t_jobs.settle(&casts);
        mesh_jobs.settle(&casts);
        self.cut_shadows(&mut mesh_jobs.shadow, &draws, |place| casts.needs(place));
        skin_jobs.settle(&casts);
        let in_map = |map: &LampMap| {
            let mut items = Vec::new();
            MapJobs {
                shapes: shapes.in_map(map, &mut items),
                terrain: t_jobs.in_map(map, &mut items),
                meshes: mesh_jobs.in_map(map, &mut items),
                skins: skin_jobs.in_map(map, &mut items),
                billboards: Vec::new(),
                items,
            }
        };
        let mut lamp_jobs: Vec<MapJobs> = lamps.maps.iter().map(in_map).collect();
        for (jobs, map) in lamp_jobs.iter_mut().zip(&lamps.maps) {
            self.cut_shadows(&mut jobs.meshes, &draws, |place| map.holds(place));
        }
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
            let ns = self.atlases[&(atlas as *const game::Atlas as usize)]
                .2
                .normal_of(sp);
            let nr = ns.and_then(|s| s.rect(fr)).unwrap_or(r);
            let u = |q: Ar| [0, 1, 2, 3].map(|i| [q.x, q.y, q.w, q.h][i] as f32 / [w, h, w, h][i]);
            let cut = if let AlphaMode3d::Mask { cutoff } = am {
                f32::from(cutoff) / 255.0
            } else {
                -1.0
            };
            let ([tr, tg, tb], a) = (lin(tint.rgba()), f32::from(tint.rgba().a) / 255.0);
            let own = if cs { own_shadow(mode, bb.size) } else { 0.0 };
            let p3 = [r.page as f32, nr.page as f32, f32::from(ns.is_some()), own];
            let mut du = DrawUniform3d::zeroed();
            du.model = bb_model(mode, f3d.camera_rot, p, bb.size, None);
            du.normal_cols = [u(r), u(nr), p3];
            du.base_color = [tr, tg, tb, a];
            du.params = [0.85, 0.0, cut, 0.0];
            let (idx, key) = (draws.len() as u32, atlas as *const game::Atlas as usize);
            let seen = sight.shows(&QUAD.placed(&du.model), false).seen;
            if seen {
                draws.push(du);
            }
            match am == AlphaMode3d::Blend {
                true if seen => blend_draws.push((bb.cam_space_z, BlendDraw::Bb(idx, key))),
                true => sight.hidden.push(bb.cam_space_z),
                false => bb_mask.extend(seen.then_some((idx, key))),
            }
            if shadow_on && cs {
                du.model = bb_model(mode, f3d.camera_rot, p, bb.size, Some(lf));
                if casts.needs(&QUAD.placed(&du.model)) {
                    bb_sh.push((draws.len() as u32, key));
                    draws.push(du);
                }
            }
            for (k, &(at, range)) in lamps.casting.iter().enumerate().filter(|_| cs) {
                let from = [0, 1, 2].map(|i| p[i] - at[i]);
                let long = from[0].hypot(from[1]).hypot(from[2]).max(1e-6);
                du.model = bb_model(
                    mode,
                    f3d.camera_rot,
                    p,
                    bb.size,
                    Some(from.map(|v| v / long)),
                );
                let (place, idx) = (QUAD.placed(&du.model), draws.len() as u32);
                if !sight.reached(&place, (at, range)) {
                    continue;
                }
                let mut held = false;
                for (map, jobs) in lamps.maps.iter().zip(&mut lamp_jobs) {
                    if map.lamp == k && map.holds(&place) {
                        jobs.billboards.push((idx, key));
                        held = true;
                    }
                }
                if held {
                    draws.push(du);
                }
            }
        }
        self.place_casters(f3d, (&mut lamps, &mut lamp_jobs), &mut draws);
        self.cut_splats(&mut blend_draws, &sight.hidden);
        blend_draws.sort_by(|a, b| a.0.total_cmp(&b.0));
        let solids = lighting::Solids {
            shapes: &shapes.seen,
            terrain: &t_jobs.seen,
            meshes: &mesh_jobs.seen,
            skins: &skin_jobs.seen,
        };
        let casting = lighting::Solids {
            shapes: &shapes.shadow,
            terrain: &t_jobs.shadow,
            meshes: &mesh_jobs.shadow,
            skins: &skin_jobs.shadow,
        };
        let mut shadows = vec![(&casting, bb_sh.len())];
        let in_maps: Vec<_> = lamp_jobs.iter().map(MapJobs::solids).collect();
        let squares = lamp_jobs.iter().map(|jobs| jobs.billboards.len());
        shadows.extend(in_maps.iter().zip(squares));
        self.tally(sight.stats, &solids, &blend_draws, bb_mask.len(), &shadows);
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
        self.ensure_draw_capacity(gpu, draws.len().max(1));
        #[cfg(feature = "crowd-profile")]
        crate::crowd_profile::record(|c| {
            c.upload_bytes += std::mem::size_of_val(&skins[..]) + std::mem::size_of_val(&draws[..]);
        });
        self.sync_skin_buffers(gpu, &skins);
        self.upload_lines(gpu, f3d);
        self.upload_lamps(gpu, &lamps);
        self.prepare_lighting(gpu, f3d, curr_3d, lamps.cells.take());
        self.prepare_subsurface(gpu, &mut draws, &solids, reduced_quality);
        self.prepare_crowd(gpu, solids.skins, &mut draws);
        let wr = |b, v| gpu.queue.write_buffer(b, 0, v);
        wr(&self.camera_buf, bytemuck::bytes_of(&cam_ubo));
        wr(&self.lights_buf, bytemuck::bytes_of(&lights_ubo));
        if !draws.is_empty() {
            wr(&self.draw_buf, bytemuck::cast_slice(&draws));
        }
        self.ensure_depth(gpu, size);
        self.ensure_hdr(gpu, size);
        self.ensure_shadow(gpu, if shadow_on { s_res } else { 1 });
        let depth_view = &self.depth.as_ref().expect("just ensured").2;
        let hdr_view = &self.hdr.as_ref().expect("just ensured").2;
        let (_, _, shadow_view, shadow_group) = self.shadow.as_ref().expect("just ensured");
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = depth_pass(&mut enc, "d3_shadow_pass", shadow_view, true);
            if shadow_on {
                pass.set_bind_group(0, &self.frame_group, &[]);
                self.draw_casting(&mut pass, &casting, None);
                self.draw_bbs(&mut pass, 2, &bb_sh);
                self.draw_splat_shadows(&mut pass);
            }
        }
        self.draw_lamp_maps(&mut enc, &lamps, &lamp_jobs);
        self.draw_near_light(&mut enc, f3d, &solids, shadow_group);
        {
            let ca = RenderPassColorAttachment {
                view: hdr_view,
                depth_slice: None,
                resolve_target: None,
                ops: ops(if camera == 0 {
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
            self.draw_solids(&mut pass, &solids, Look::Solid);
            pass.set_bind_group(3, shadow_group, &[]);
            self.draw_bbs(&mut pass, 0, &bb_mask);
            let see_through = self.surface_pipes(Look::Blend);
            for &(_, kind) in &blend_draws {
                pass.set_bind_group(0, self.group_for(&kind), &[]);
                match kind {
                    BlendDraw::Prim(i, sh, dbl) => {
                        let mesh = &self.primitives[&sh];
                        pass.set_pipeline(see_through.shapes[usize::from(dbl)]);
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
                        if let Some(pipes) = see_through.models {
                            pass.set_bind_group(2, shadow_group, &[]);
                            draw_mesh_pass(self, &mut pass, job, pipes, true);
                        }
                    }
                    BlendDraw::Particles(job) => self.draw_particles(&mut pass, job, false),
                    BlendDraw::Splats(job) => self.draw_splats(&mut pass, job),
                    BlendDraw::Skinned(job) => {
                        if let Some(pipes) = see_through.skins {
                            pass.set_bind_group(2, shadow_group, &[]);
                            draw_skinned_pass(self, &mut pass, job, pipes, true);
                        }
                    }
                }
            }
            self.draw_lines(&mut pass, f3d);
        }
        enc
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
    let mut u = LightsEnvUniform3d::zeroed();
    let amb = fx(f3d.env.0.ambient_intensity);
    u.fog_sky[1][2] = f32::from(!curr_3d.effects().sky_reflections);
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
    for (k, CellLight(light)) in cell_lights(curr_3d, f3d).into_iter().take(8).enumerate() {
        [
            u.point_pos[k],
            u.point_color[k],
            u.spot_dir[k],
            u.spot_extra[k],
        ] = light;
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
        // The boxes of what a game makes while it runs are known, and are among `t_bounds`.
        let known = matches!(
            inst.kind,
            DrawKind3d::GeneratedMesh | DrawKind3d::RiggedMesh(_) | DrawKind3d::Blob(_)
        );
        if !inst.cast_shadows || known {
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
    (
        vp,
        [
            1.0,
            texel,
            n_bias,
            f32::from(curr_3d.shadow_radius_texels()),
        ],
    )
}
