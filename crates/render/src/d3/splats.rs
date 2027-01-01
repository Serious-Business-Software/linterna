//! Clouds of Gaussian splats, drawn among the see-through items from far to near.

use super::BlendDraw;
use super::pipelines::{DRAW_STRIDE, DrawUniform3d, Renderer3d};
use super::splat_gpu::{SplatGpu, texture};
use super::splat_live::{How, LivePipes, PoseKey, Rest};
use super::splat_order::{SplatOrder, SplatPlaces, SplatScratch, SplatView};
use super::splat_pose::Rows;
use crate::gpu::Gpu;
use assets3d::{SPLATS_IN_BLOCK, SplatCloudAsset3d};
use bytemuck::Zeroable;
use game::Color;
use game::d3::{DrawItem3d, DrawList3d, SplatCloud3dId, SplatGloss3d, SplatLight3d};
use render_core::frame3d::{Frame3d, SplatInstance3d};
use render_core::palette::srgb_to_linear;
use std::collections::HashMap;

/// A pack and an index.
pub(super) type CloudKey = (usize, u16);
/// A camera, a draw id, and which of the clouds with that id.
type OrderKey = (usize, u32, u32);

struct Cloud {
    places: SplatPlaces,
    texture: wgpu::TextureView,
    group: wgpu::BindGroup,
    /// The splats that cast a shadow, and how much larger they are drawn. Made when a shadow is first asked for.
    shadow: Option<(wgpu::Buffer, u32, f32)>,
    /// All splats, in no order. Made for the first diagnostic capture.
    all: Option<(wgpu::Buffer, u32)>,
}

impl Cloud {
    /// The shadow of a cloud is that of its largest splats, wherever the camera is and at every level of detail.
    fn shadow(&mut self, gpu: &Gpu) -> f32 {
        let places = &self.places;
        let make = || {
            let (keep, larger) = places.thin(SHADOW_SPLATS);
            let ids = places.every(keep);
            let buffer = index_buffer(gpu, ids.len());
            gpu.queue
                .write_buffer(&buffer, 0, bytemuck::cast_slice(&ids));
            (buffer, ids.len() as u32, larger)
        };
        self.shadow.get_or_insert_with(make).2
    }
}

struct Sorted {
    order: SplatOrder,
    cloud: CloudKey,
    buffer: wgpu::Buffer,
    /// The pose that it is for, 0 at rest.
    epoch: u64,
    /// Drawn in this frame.
    used: bool,
}

/// Some of the splats of a cloud, for one draw.
#[derive(Clone, Copy)]
pub(super) struct SplatJob {
    draw: u32,
    how: How,
    /// The scene's light falls on it.
    pub lit: bool,
    order: OrderKey,
    first: u32,
    count: u32,
}

/// How far a splat is lifted out of the shadow of those around it, in widths of a typical one.
const SURFACE: f32 = 1.5;

/// The uniform of a cloud that is drawn whole, in no order, and how: into the shadow map or a diagnostic capture.
pub(super) type WholeJob = (u32, CloudKey, How);

/// The most splats of a cloud that cast its shadow. More make it no better, since it is only as sharp as the shadow map.
const SHADOW_SPLATS: usize = 50_000;

/// A cloud that one camera draws, and how near to the camera it starts and ends.
struct Run {
    job: SplatJob,
    cloud: CloudKey,
    /// How near the origin of the cloud's own space is.
    base: f32,
    far: f32,
    near: f32,
}

/// The most places at which clouds are cut to draw something else between their splats.
const MOST_CUTS: usize = 32;
/// The cuts for two clouds that reach into each other.
const SHARED_CUTS: u16 = 8;

/// Where to cut the clouds, from far to near: at every see-through thing inside one, and at even steps wherever clouds
/// reach into each other. All clouds are cut at the same places, so that whole slices are in order.
fn cuts(runs: &[Run], others: impl Iterator<Item = f32>) -> Vec<f32> {
    let inside = |z: &f32| runs.iter().any(|r| r.far < *z && *z < r.near);
    // The ends of other clouds are such places too, as a flat cloud has nothing but its ends.
    let ends = runs.iter().flat_map(|r| [r.far, r.near]);
    let mut cuts: Vec<f32> = others.chain(ends).filter(inside).collect();
    let starts = runs.iter().map(|r| (r.far, 1));
    let mut ends: Vec<(f32, i32)> = starts.chain(runs.iter().map(|r| (r.near, -1))).collect();
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut open = 0;
    for pair in ends.windows(2) {
        open += pair[0].1;
        let (from, to) = (pair[0].0, pair[1].0);
        if open > 1 && to > from {
            let step = (to - from) / f32::from(SHARED_CUTS + 1);
            cuts.extend((1..=SHARED_CUTS).map(|k| from + step * f32::from(k)));
        }
    }
    cuts.sort_by(f32::total_cmp);
    cuts.dedup();
    let many = cuts.len();
    if many > MOST_CUTS {
        cuts = (0..MOST_CUTS).map(|i| cuts[i * many / MOST_CUTS]).collect();
    }
    cuts
}

/// What drawing the splats of the last frame took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SplatStats {
    /// How often a cloud was sorted: once for each camera that turned.
    pub sorts: u32,
    pub splats: u32,
    pub draws: u32,
    /// How often bones moved a cloud: once for all cameras, and not again while they are still.
    pub poses: u32,
}

pub(super) struct SplatPipes {
    gpu_side: SplatGpu,
    pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    diagnostic: Option<wgpu::RenderPipeline>,
    /// For clouds with bones.
    live: Option<LivePipes>,
    /// None for a cloud that cannot be read.
    clouds: HashMap<CloudKey, Option<Cloud>>,
    orders: HashMap<OrderKey, Sorted>,
    scratch: SplatScratch,
    stats: SplatStats,
    /// The clouds of the camera that is being drawn.
    runs: Vec<Run>,
    /// Whether light falls on one of them.
    lit: bool,
    /// The clouds that cast a shadow for that camera.
    shadows: Vec<WholeJob>,
}

fn index_buffer(gpu: &Gpu, count: usize) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("d3_splats"),
        size: count.max(256).next_power_of_two() as u64 * 4,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl SplatPipes {
    fn new(r: &Renderer3d, gpu: &Gpu) -> SplatPipes {
        let gpu_side = SplatGpu::new(&gpu.device, &r.frame_layout, &r.draw_layout);
        SplatPipes {
            pipeline: gpu_side.picture(&gpu.device, r.hdr_format),
            shadow_pipeline: gpu_side.shadow(&gpu.device),
            diagnostic: None,
            live: None,
            gpu_side,
            clouds: HashMap::new(),
            orders: HashMap::new(),
            scratch: SplatScratch::default(),
            stats: SplatStats::default(),
            runs: Vec::new(),
            lit: false,
            shadows: Vec::new(),
        }
    }

    /// Reads a cloud, or says why it will not be drawn: once, since what comes of it is kept.
    fn load(&self, gpu: &Gpu, id: SplatCloud3dId) -> Option<Cloud> {
        let blob = id.pack.blobs.get(usize::from(id.index));
        let missing = assets3d::Asset3dError::InvalidL3d("its pack has no such cloud");
        match blob
            .ok_or(missing)
            .and_then(|b| SplatCloudAsset3d::decode(b))
        {
            Ok(asset) => {
                let texture = texture(gpu, asset.texels());
                Some(Cloud {
                    places: SplatPlaces::new(&asset),
                    group: self.gpu_side.group(&gpu.device, &texture),
                    texture,
                    shadow: None,
                    all: None,
                })
            }
            Err(e) => {
                eprintln!("splat cloud {} is not drawn: {e}", id.index);
                None
            }
        }
    }

    fn ensure(&mut self, gpu: &Gpu, id: SplatCloud3dId) -> CloudKey {
        let key = (std::ptr::from_ref(id.pack) as usize, id.index);
        if !self.clouds.contains_key(&key) {
            let made = self.load(gpu, id);
            self.clouds.insert(key, made);
        }
        key
    }

    /// Sorts what a camera sees of a cloud, unless it did in the last frame.
    fn sort(
        &mut self,
        gpu: &Gpu,
        key: OrderKey,
        (cloud, how): (CloudKey, How),
        view: &SplatView,
        limit: usize,
    ) {
        let Some((places, epoch)) = places(&self.clouds, &self.live, cloud, how) else {
            return;
        };
        let new = || Sorted {
            order: SplatOrder::default(),
            cloud,
            buffer: index_buffer(gpu, 0),
            epoch,
            used: true,
        };
        let sorted = self.orders.entry(key).or_insert_with(new);
        if sorted.cloud != cloud {
            (sorted.cloud, sorted.order) = (cloud, SplatOrder::default());
        }
        if sorted.epoch != epoch {
            sorted.epoch = epoch;
            sorted.order.forget();
        }
        sorted.used = true;
        let thin = places.thin(limit);
        if sorted.order.update(places, view, thin, &mut self.scratch) {
            self.stats.sorts += 1;
            let ids: &[u8] = bytemuck::cast_slice(&sorted.order.ids);
            if ids.len() as u64 > sorted.buffer.size() {
                sorted.buffer = index_buffer(gpu, sorted.order.ids.len());
            }
            gpu.queue.write_buffer(&sorted.buffer, 0, ids);
        }
    }

    /// Moves the splats of a cloud by the bones of its item, if it has any, and says how to draw it.
    fn ready(
        &mut self,
        r: &Renderer3d,
        gpu: &Gpu,
        splats: &SplatInstance3d,
        (cloud, bones, keep): (CloudKey, Option<&Vec<Rows>>, Option<usize>),
        (key, lit): (PoseKey, bool),
    ) -> How {
        let Some(Some(at_rest)) = self.clouds.get(&cloud) else {
            return How::Plain;
        };
        if bones.is_none() && !lit {
            return How::Plain;
        }
        let live = self.live.get_or_insert_with(|| LivePipes::new(r, gpu));
        let rest = Rest {
            id: splats.cloud,
            key: cloud,
            places: &at_rest.places,
            texture: &at_rest.texture,
        };
        let before = live.count();
        let how = bones.map(|bones| live.pose(gpu, &rest, (key, bones, keep)));
        self.stats.poses += (live.count() - before) as u32;
        match how {
            Some(How::Posed(key)) => How::Posed(key),
            _ if lit => {
                live.ensure(gpu, &rest);
                How::Rest
            }
            _ => How::Plain,
        }
    }

    /// The pipeline and textures of a cloud, from those for plain clouds and for live ones.
    fn drawn_with<'a>(
        &'a self,
        (cloud, how): (CloudKey, How),
        plain: Option<&'a wgpu::RenderPipeline>,
        live_one: impl Fn(&'a LivePipes) -> Option<&'a wgpu::RenderPipeline>,
    ) -> Option<(&'a wgpu::RenderPipeline, &'a wgpu::BindGroup)> {
        match how {
            How::Plain => Some((plain?, &self.clouds.get(&cloud)?.as_ref()?.group)),
            How::Rest | How::Posed(_) => {
                let live = self.live.as_ref()?;
                Some((live_one(live)?, live.group(cloud, how)?))
            }
        }
    }
}

/// Where the splats of a cloud are, and for which pose, 0 at rest.
fn places<'a>(
    clouds: &'a HashMap<CloudKey, Option<Cloud>>,
    live: &'a Option<LivePipes>,
    cloud: CloudKey,
    how: How,
) -> Option<(&'a SplatPlaces, u64)> {
    match how {
        How::Plain | How::Rest => clouds.get(&cloud)?.as_ref().map(|c| (&c.places, 0)),
        How::Posed(key) => live.as_ref()?.places(key),
    }
}

fn mul(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    b.map(|c| [0, 1, 2, 3].map(|r| (0..4).map(|k| a[k][r] * c[k]).sum()))
}

/// The tint of a cloud, whether it casts a shadow, and how light falls on it.
fn looks(item: &DrawItem3d) -> Option<(Color, bool, Option<SplatLight3d>)> {
    match *item {
        DrawItem3d::SplatCloud {
            tint, cast_shadows, ..
        } => Some((tint, cast_shadows, None)),
        DrawItem3d::LiveSplatCloud {
            tint,
            cast_shadows,
            light,
            ..
        } => Some((tint, cast_shadows, light)),
        _ => None,
    }
}

/// Whether the light of a scene falls on a cloud.
pub(super) fn takes_light(item: &DrawItem3d) -> bool {
    looks(item).is_some_and(|look| look.2.is_some())
}

/// Which of the clouds with its id the cloud at `i` is.
fn nth(f3d: &Frame3d, i: usize) -> u32 {
    let same = |s: &&SplatInstance3d| s.draw_id == f3d.splats[i].draw_id;
    f3d.splats[..i].iter().filter(same).count() as u32
}

/// The middle and size of a ball around a box in a cloud's own space.
fn ball(model: &[[f32; 4]; 4], [low, high]: [[f32; 3]; 2]) -> ([f32; 3], f32) {
    let middle = [0, 1, 2].map(|k| (low[k] + high[k]) * 0.5);
    let half = [0, 1, 2].map(|k| (high[k] - low[k]) * 0.5);
    let at = |r: usize| model[3][r] + (0..3).map(|k| model[k][r] * middle[k]).sum::<f32>();
    let length = |c: [f32; 4]| c[0] * c[0] + c[1] * c[1] + c[2] * c[2];
    let size = (0..3).map(|k| length(model[k]) * half[k] * half[k]);
    ([0, 1, 2].map(at), size.sum::<f32>().sqrt())
}

impl Renderer3d {
    /// Whether a cloud of splats was ever drawn.
    pub fn has_splat_pipelines(&self) -> bool {
        self.splat_pipes.is_some()
    }

    pub fn splat_stats(&self) -> SplatStats {
        self.splat_pipes
            .as_ref()
            .map(|p| p.stats)
            .unwrap_or_default()
    }

    /// Whether the last camera that was packed sees a cloud that takes light.
    pub(super) fn has_lit_splats(&self) -> bool {
        self.splat_pipes.as_ref().is_some_and(|p| p.lit)
    }

    /// What went wrong with the bones of clouds since the last call, each thing once.
    pub fn take_splat_messages(&mut self) -> Vec<String> {
        let live = self.splat_pipes.as_mut().and_then(|p| p.live.as_mut());
        live.map(LivePipes::take_messages).unwrap_or_default()
    }

    /// Sorts the splats that camera number `camera` sees, and adds a uniform for each cloud, and to `casters` a ball around
    /// each that casts a shadow. [`Self::cut_splats`] adds the draws.
    pub(super) fn pack_splats(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        (f3d, camera): (&Frame3d, usize),
        shadow_map: u32,
        draws: &mut Vec<DrawUniform3d>,
        casters: &mut Vec<([f32; 3], f32)>,
    ) {
        if let Some(pipes) = &mut self.splat_pipes {
            pipes.shadows.clear();
        }
        if f3d.splats.is_empty() {
            return;
        }
        let pipes = self.splat_pipes.take();
        let mut pipes = pipes.unwrap_or_else(|| SplatPipes::new(self, gpu));
        pipes.runs.clear();
        pipes.lit = false;
        let limit = super::detail::detail_cost(self.detail).splats;
        let [bx, by, bz, _] = f3d.camera_rot[2];
        let toward = |v: [f32; 4]| bx * v[0] + by * v[1] + bz * v[2];
        for (i, splats) in f3d.splats.iter().enumerate() {
            let item = &list.items()[splats.item_index as usize].2;
            let Some((tint, cast_shadows, light)) = looks(item) else {
                continue;
            };
            let id = splats.cloud;
            let cloud_key = pipes.ensure(gpu, id);
            let nth = nth(f3d, i);
            let key = (camera, splats.draw_id, nth);
            let bones = splats.palette.map(|p| &f3d.skin_palettes[p as usize]);
            let at_rest = pipes.clouds.get(&cloud_key).and_then(Option::as_ref);
            let keep = |c: &Cloud| {
                let casts = if cast_shadows { SHADOW_SPLATS } else { 0 };
                c.places.thin(limit.max(casts)).0
            };
            let how = (cloud_key, bones, at_rest.map(keep));
            let pose = (splats.draw_id, nth);
            let how = pipes.ready(self, gpu, splats, how, (pose, light.is_some()));
            let (model, _) = super::model_and_normal(splats.cam_rel_pos, splats.rot, splats.scale);
            let view = SplatView {
                clip: mul(f3d.camera_view_proj, model),
                nearer: [0, 1, 2].map(|k| toward(model[k])),
            };
            pipes.sort(gpu, key, (cloud_key, how), &view, limit);
            let (Some(Some(cloud)), Some(sorted)) =
                (pipes.clouds.get_mut(&cloud_key), pipes.orders.get(&key))
            else {
                continue;
            };
            let draw = draws.len() as u32;
            let [_, _, width, height] = f3d.viewport_px.map(|v| v as f32);
            let tint = tint.rgba();
            let [red, green, blue] = [tint.r, tint.g, tint.b].map(srgb_to_linear);
            let mut uniform = DrawUniform3d::zeroed();
            // In the order of `CloudUniform` in the shader.
            uniform.model = model;
            uniform.normal_cols[0] = [width, height, cloud.places.thin(limit).1, 0.0];
            uniform.normal_cols[1] = [red, green, blue, f32::from(tint.a) / 255.0];
            let bounds = id.pack.bounds.get(usize::from(id.index));
            // A cloud casts its shadow whether or not the camera sees any of it.
            if let (true, Some(bounds)) = (cast_shadows, bounds) {
                let texels = shadow_map as f32;
                uniform.normal_cols[2] = [texels, texels, cloud.shadow(gpu), 0.0];
                let unit = |v: i32| v as f32 / 65_536.0;
                let bounds = bounds.map(|corner| corner.map(unit));
                let posed = match (how, &mut pipes.live) {
                    (How::Posed(pose), Some(live)) => {
                        live.ensure_shadow(gpu);
                        live.places(pose).and_then(|(p, _)| {
                            let all = [[f32::MIN; 3], [f32::MAX; 3]];
                            p.around(&cloud.places, bounds)
                                .or_else(|| p.around(&cloud.places, all))
                        })
                    }
                    _ => None,
                };
                casters.push(ball(&model, posed.unwrap_or(bounds)));
                // Light changes no shadow.
                let how = if how == How::Rest { How::Plain } else { how };
                pipes.shadows.push((draw, cloud_key, how));
            }
            if let Some(light) = light {
                let [baked, strength] =
                    [light.baked, light.strength].map(|v| v.0 as f32 / 65_536.0);
                uniform.emissive = [baked, strength, 1.0, 0.0];
                uniform.params = match light.gloss {
                    SplatGloss3d::Matt => [0.0; 4],
                    SplatGloss3d::Packed => [2.0, 0.0, 0.0, 0.0],
                    SplatGloss3d::Even {
                        roughness,
                        metallic,
                    } => {
                        let [rough, metal] = [roughness, metallic].map(|v| v.0 as f32 / 65_536.0);
                        [1.0, rough, metal, 0.0]
                    }
                };
                // The splats around one cast a shadow on it, though they are one surface.
                let wide = splats.scale.iter().fold(0.0f32, |a, v| a.max(v.abs()));
                uniform.normal_cols[0][3] = cloud.places.typical * wide * SURFACE;
            }
            uniform.emissive[3] = f32::from(matches!(how, How::Posed(_)));
            draws.push(uniform);
            let at = places(&pipes.clouds, &pipes.live, cloud_key, how);
            let Some([far, near]) = at.and_then(|(at, _)| sorted.order.ends(at)) else {
                continue;
            };
            let job = SplatJob {
                draw,
                how,
                lit: light.is_some(),
                order: key,
                first: 0,
                count: sorted.order.ids.len() as u32,
            };
            pipes.stats.splats += job.count;
            let base = toward(model[3]);
            pipes.lit |= light.is_some();
            pipes.runs.push(Run {
                job,
                cloud: cloud_key,
                base,
                far: base + far,
                near: base + near,
            });
        }
        self.splat_pipes = Some(pipes);
    }

    /// Adds the clouds that [`Self::pack_splats`] sorted to the see-through draws, which are not sorted yet: each cloud in
    /// slices, with what is inside it between them. `hidden` are the depths of see-through things outside the view.
    pub(super) fn cut_splats(&mut self, blend_draws: &mut Vec<(f32, BlendDraw)>, hidden: &[f32]) {
        let Some(pipes) = &mut self.splat_pipes else {
            return;
        };
        let runs = std::mem::take(&mut pipes.runs);
        let depths = blend_draws.iter().map(|d| d.0);
        let cuts = cuts(&runs, depths.chain(hidden.iter().copied()));
        let mut slices = Vec::new();
        for run in &runs {
            let (Some((at, _)), Some(sorted)) = (
                places(&pipes.clouds, &pipes.live, run.cloud, run.job.how),
                pipes.orders.get(&run.job.order),
            ) else {
                continue;
            };
            let mut first = 0;
            let inside = cuts.iter().filter(|z| run.far < **z && **z < run.near);
            // The slice behind a cut has the depth of the cut. The last one has that of the cloud's nearest splat.
            for (z, last) in inside.map(|z| (*z, false)).chain([(run.near, true)]) {
                let end = match last {
                    true => run.job.count,
                    false => sorted.order.farther(at, z - run.base) as u32,
                };
                if end > first {
                    let count = end - first;
                    let job = SplatJob {
                        first,
                        count,
                        ..run.job
                    };
                    slices.push((last, (z, BlendDraw::Splats(job))));
                    first = end;
                }
            }
        }
        pipes.stats.draws += slices.len() as u32;
        // At one depth, what is behind a cut comes before a cloud that ends there, and both before other things, since things of
        // one depth are drawn in the order of the list.
        slices.sort_by_key(|(last, _)| *last);
        blend_draws.splice(0..0, slices.into_iter().map(|(_, draw)| draw));
    }

    /// Forgets the orders that no camera used in the last frame. Call it before the first camera of a frame.
    pub(super) fn begin_splat_frame(&mut self) {
        if let Some(pipes) = &mut self.splat_pipes {
            pipes.stats = SplatStats::default();
            pipes
                .orders
                .retain(|_, sorted| std::mem::take(&mut sorted.used));
            pipes.live.iter_mut().for_each(LivePipes::begin_frame);
        }
    }

    pub(super) fn draw_splats(&self, pass: &mut wgpu::RenderPass<'_>, job: SplatJob) {
        let Some(pipes) = &self.splat_pipes else {
            return;
        };
        let Some(sorted) = pipes.orders.get(&job.order) else {
            return;
        };
        let of = (sorted.cloud, job.how);
        let many = self.many_lit_splats().filter(|_| job.lit);
        let with = pipes.drawn_with(of, Some(&pipes.pipeline), |live| {
            Some(many.unwrap_or(&live.picture))
        });
        let Some((pipeline, group)) = with else {
            return;
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, &self.draw_group, &[job.draw * DRAW_STRIDE as u32]);
        pass.set_bind_group(2, group, &[]);
        // A see-through model before this one has put its material here.
        if let (true, Some((.., shadow))) = (job.how != How::Plain, &self.shadow) {
            pass.set_bind_group(3, shadow, &[]);
        }
        // Sliced rather than drawn from a first instance, which WebGL2 does not have.
        let first = u64::from(job.first) * 4;
        pass.set_vertex_buffer(
            0,
            sorted.buffer.slice(first..first + u64::from(job.count) * 4),
        );
        pass.draw(0..4, 0..job.count);
    }
    /// Draws the clouds that cast a shadow into the sun's shadow map.
    pub(super) fn draw_splat_shadows(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(pipes) = &self.splat_pipes else {
            return;
        };
        for &(draw, key, how) in &pipes.shadows {
            let plain = Some(&pipes.shadow_pipeline);
            let with = pipes.drawn_with((key, how), plain, |live| live.shadow.as_ref());
            if let (Some((pipeline, group)), Some(Some(cloud))) = (with, pipes.clouds.get(&key))
                && let Some((buffer, count, _)) = &cloud.shadow
            {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, &self.draw_group, &[draw * DRAW_STRIDE as u32]);
                pass.set_bind_group(2, group, &[]);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..4, 0..*count);
            }
        }
    }
    /// Adds a uniform for each cloud to a diagnostic capture, which draws every splat, and lists what to draw.
    pub(super) fn pack_splats_diagnostic(
        &mut self,
        gpu: &Gpu,
        list: &DrawList3d,
        f3d: &Frame3d,
        draws: &mut Vec<DrawUniform3d>,
    ) -> Vec<WholeJob> {
        let mut jobs = Vec::new();
        if f3d.splats.is_empty() {
            return jobs;
        }
        let pipes = self.splat_pipes.take();
        let mut pipes = pipes.unwrap_or_else(|| SplatPipes::new(self, gpu));
        if pipes.diagnostic.is_none() {
            pipes.diagnostic = Some(pipes.gpu_side.diagnostic(&gpu.device));
        }
        for (i, splats) in f3d.splats.iter().enumerate() {
            let item = &list.items()[splats.item_index as usize].2;
            let Some((tint, ..)) = looks(item) else {
                continue;
            };
            let key = pipes.ensure(gpu, splats.cloud);
            let bones = splats.palette.map(|p| &f3d.skin_palettes[p as usize]);
            let pose = (splats.draw_id, nth(f3d, i));
            let how = pipes.ready(self, gpu, splats, (key, bones, None), (pose, false));
            if let (true, Some(live)) = (how != How::Plain, &mut pipes.live) {
                live.ensure_diagnostic(gpu);
            }
            let Some(Some(cloud)) = pipes.clouds.get_mut(&key) else {
                continue;
            };
            if cloud.all.is_none() {
                let ids = cloud.places.every(SPLATS_IN_BLOCK);
                let buffer = index_buffer(gpu, ids.len());
                gpu.queue
                    .write_buffer(&buffer, 0, bytemuck::cast_slice(&ids));
                cloud.all = Some((buffer, ids.len() as u32));
            }
            let mut uniform = DrawUniform3d::zeroed();
            let (model, _) = super::model_and_normal(splats.cam_rel_pos, splats.rot, splats.scale);
            let [_, _, width, height] = f3d.viewport_px.map(|v| v as f32);
            uniform.model = model;
            uniform.normal_cols[0] = [width, height, 1.0, 0.0];
            uniform.normal_cols[1][3] = f32::from(tint.rgba().a) / 255.0;
            let [r, g, b, _] = splats.item_index.to_le_bytes();
            uniform.base_color = [r, g, b, 255].map(|v| f32::from(v) / 255.0);
            uniform.emissive[3] = f32::from(how != How::Plain);
            jobs.push((draws.len() as u32, key, how));
            draws.push(uniform);
        }
        self.splat_pipes = Some(pipes);
        jobs
    }

    pub(super) fn draw_splats_diagnostic(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        jobs: &[WholeJob],
    ) {
        let Some(pipes) = &self.splat_pipes else {
            return;
        };
        for &(draw, key, how) in jobs {
            let plain = pipes.diagnostic.as_ref();
            let with = pipes.drawn_with((key, how), plain, |live| live.diagnostic.as_ref());
            if let (Some((pipeline, group)), Some(Some(cloud))) = (with, pipes.clouds.get(&key))
                && let Some((buffer, count)) = &cloud.all
            {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, &self.draw_group, &[draw * DRAW_STRIDE as u32]);
                pass.set_bind_group(2, group, &[]);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..4, 0..*count);
            }
        }
    }
}
