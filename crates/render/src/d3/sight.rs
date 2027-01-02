//! Leaves out what no camera sees. What is left out of a picture may still cast a shadow into it.

use super::lamps::{LampMap, LampView};
use super::lighting::Solids;
use super::models::{MeshJob, lod_draw_range};
use super::pipelines::LightsEnvUniform3d;
use super::skin::SkinnedJob;
use super::{BlendDraw, Renderer3d};
use game::d3::{DrawItem3d, DrawList3d, Light3dKind};
use render_core::frame3d::Frame3d;
use render_core::view3d::{Box3, ClipView, PlacedBox, ShadowView};

/// What drawing the last frame's 3D took, over all its cameras. A part is a shape, a billboard, a cloud of particles, or
/// one part of a model or of a ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewStats3d {
    pub parts: u32,
    /// How many of the parts were outside the view of the camera they were looked at for.
    pub hidden: u32,
    /// Draws of solid and see-through surfaces into the picture, without splats, lines and the search for near light.
    pub draws: u32,
    pub triangles: u64,
    pub shadow_draws: u32,
    pub shadow_triangles: u64,
    /// How many times the bones of a part of a model were laid out. Parts in a pose that several draws share count once or
    /// twice.
    pub poses: u32,
    /// Draws of shapes into a diagnostic picture, where many can share one.
    pub shape_draws: u32,
}

/// What the renderer keeps about views from one frame to the next.
#[derive(Default)]
pub(super) struct Views {
    pub stats: ViewStats3d,
    unseen_too: bool,
    /// Whether every part with bones is drawn by itself.
    pub separate_skins: bool,
    /// Whether every map of a lamp is drawn in every frame.
    pub maps_anew: bool,
}

/// Whether a part goes into the picture and into shadow maps.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shown {
    pub seen: bool,
    /// Whether the sun casts shadows, and so may this.
    pub casts: bool,
    /// Whether light of a lamp that casts shadows reaches it.
    lamplit: bool,
    place: PlacedBox,
    /// The item of the list that it stands or moves with as a whole.
    item: Option<u32>,
}

impl Shown {
    /// The same for a part whose matrix is that of an item, with nothing else that moves or changes it.
    pub fn of(self, item: u32) -> Self {
        Shown {
            item: Some(item),
            ..self
        }
    }

    pub fn nowhere(self) -> bool {
        !self.seen && !self.casts && !self.lamplit
    }
}

/// The draws of one kind of surface.
pub(super) struct Jobs<T> {
    pub seen: Vec<T>,
    /// What may cast, and where it is.
    casting: Vec<(T, Shown)>,
    /// What the map of the sun has.
    pub shadow: Vec<T>,
}

impl<T: Copy> Jobs<T> {
    pub fn new() -> Self {
        Jobs {
            seen: Vec::new(),
            casting: Vec::new(),
            shadow: Vec::new(),
        }
    }

    pub fn add(&mut self, job: T, shown: Shown) {
        self.seen.extend(shown.seen.then_some(job));
        self.cast(job, shown);
    }

    /// For what is drawn into the picture in another way.
    pub fn cast(&mut self, job: T, shown: Shown) {
        let casts = shown.casts || shown.lamplit;
        self.casting.extend(casts.then_some((job, shown)));
    }

    /// Keeps in `shadow` what can darken something in view.
    pub fn settle(&mut self, view: &CastView) {
        let sunlit = self.casting.iter().filter(|(_, s)| s.casts);
        let needed = sunlit.filter(|(_, s)| view.needs(&s.place));
        self.shadow = needed.map(|c| c.0).collect();
    }

    /// What one map of a lamp has, and of which item each is.
    pub fn in_map(&self, map: &LampMap, items: &mut Vec<Option<u32>>) -> Vec<T> {
        let lamplit = self.casting.iter().filter(|(_, s)| s.lamplit);
        let inside = lamplit.filter(|(_, s)| map.holds(&s.place));
        inside
            .map(|&(job, shown)| {
                items.push(shown.item);
                job
            })
            .collect()
    }
}

/// Says which things to draw into the shadow map.
pub(super) struct CastView {
    view: ShadowView,
    none: bool,
    all: bool,
}

impl CastView {
    pub fn needs(&self, place: &PlacedBox) -> bool {
        !self.none && (self.all || self.view.needs(place))
    }
}

/// The view of one camera while its draws are listed.
pub(super) struct Sight {
    view: ClipView,
    unseen_too: bool,
    /// Whether the sun casts shadows here.
    shadows: bool,
    /// The places and ranges of the lamps that do.
    lamps: Vec<([f32; 3], f32)>,
    /// The depths of see-through things that were left out. Clouds of splats are cut at them as if they were there, so that
    /// the splats keep their order.
    pub hidden: Vec<f32>,
    pub stats: ViewStats3d,
}

impl Sight {
    /// Whether to draw a part in this place.
    pub fn shows(&mut self, place: &PlacedBox, casts: bool) -> Shown {
        let seen = self.unseen_too || self.view.sees(place);
        self.stats.parts += 1;
        self.stats.hidden += u32::from(!seen);
        Shown {
            seen,
            casts: casts && self.shadows,
            lamplit: casts && self.lamplit(place),
            place: *place,
            item: None,
        }
    }

    fn lamplit(&self, place: &PlacedBox) -> bool {
        self.lamps.iter().any(|&l| self.reached(place, l))
    }

    /// Whether light of a lamp at a place and with this range reaches something.
    pub fn reached(&self, place: &PlacedBox, (at, range): ([f32; 3], f32)) -> bool {
        self.unseen_too || place.meets_ball(at, range)
    }

    /// Whether a piece of a part in view is in view.
    pub fn sees(&self, place: &PlacedBox) -> bool {
        self.unseen_too || self.view.sees(place)
    }

    /// What can cast a shadow into this view, by the lights that will be drawn.
    pub fn casts(&self, lights: &LightsEnvUniform3d) -> CastView {
        let [on, _, bias, radius] = lights.shadow_params;
        // The bias is two texels of the map wide. The shaders look up to a few radii to the side for a soft edge on a
        // surface that the light only grazes.
        let aside = bias * (4.0 * (radius + 2.0) + 2.0);
        let [x, y, z, _] = lights.dir_hemi[0];
        CastView {
            view: ShadowView::new(self.view, &lights.shadow_vp, [x, y, z], aside),
            none: on <= 0.5,
            all: self.unseen_too,
        }
    }
}

/// The box around vertices of `stride` bytes that start with their place.
pub(super) fn vertex_box(bytes: &[u8], stride: usize) -> Box3 {
    let float = |v: &[u8], at: usize| f32::from_le_bytes([v[at], v[at + 1], v[at + 2], v[at + 3]]);
    let places = bytes.chunks_exact(stride.max(12));
    Box3::around(places.map(|v| [0, 4, 8].map(|at| float(v, at)))).unwrap_or(Box3::EVERYWHERE)
}

impl Renderer3d {
    /// What drawing the last frame's 3D took.
    pub fn view_stats(&self) -> ViewStats3d {
        self.views.stats
    }

    /// Draws what is outside the view too, which changes no pixel. For tests and measurements.
    pub fn draw_unseen(&mut self, on: bool) {
        self.views.unseen_too = on;
    }

    pub(super) fn draws_unseen(&self) -> bool {
        self.views.unseen_too
    }

    /// The view of one camera in a diagnostic picture. The edges of a `wire` one are lines a pixel wide, drawn up to 0.02
    /// nearer to the camera than the surface.
    pub(super) fn sight_of_diagnostic(&self, f3d: &Frame3d, wire: bool) -> Sight {
        let mut sight = self.sight(f3d, None);
        sight.stats = ViewStats3d::default();
        if wire {
            let [_, _, w, h] = f3d.viewport_px;
            let two_pixels = [w, h].map(|v| 4.0 / v.max(1) as f32);
            sight.view = ClipView::wider(&f3d.camera_view_proj, two_pixels, 0.03);
        }
        sight
    }

    /// Tells `view_stats` what a diagnostic picture left out.
    pub(super) fn tally_diagnostic(&mut self, sight: &Sight) {
        self.views.stats.parts += sight.stats.parts;
        self.views.stats.hidden += sight.stats.hidden;
        self.views.stats.poses += sight.stats.poses;
    }

    /// The view of one camera. `list` tells whether anything casts a shadow in it, if shadows are drawn at all.
    pub(super) fn sight(&self, f3d: &Frame3d, list: Option<&DrawList3d>) -> Sight {
        let sun = list.and_then(|list| {
            list.items().iter().find_map(|(_, _, item)| match item {
                DrawItem3d::Light {
                    kind: Light3dKind::Directional { .. },
                    shadows,
                    ..
                } => Some(*shadows),
                _ => None,
            })
        });
        Sight {
            shadows: sun.unwrap_or(false),
            view: ClipView::new(&f3d.camera_view_proj),
            lamps: Vec::new(),
            unseen_too: self.views.unseen_too,
            hidden: Vec::new(),
            stats: self.views.stats,
        }
    }

    /// The view of one camera in a scene whose lamps may cast shadows.
    pub(super) fn sight_by(&self, f3d: &Frame3d, list: &DrawList3d, lamps: &LampView) -> Sight {
        Sight {
            lamps: lamps.casting.clone(),
            ..self.sight(f3d, Some(list))
        }
    }

    /// Adds up what one camera's picture and its shadow maps draw.
    pub(super) fn tally(
        &mut self,
        mut stats: ViewStats3d,
        solids: &Solids<'_>,
        blended: &[(f32, BlendDraw)],
        billboards: usize,
        shadows: &[(&Solids<'_>, usize)],
    ) {
        let mesh = |job: &MeshJob| {
            let part = &self.uploaded(job.mesh)?.submeshes[job.submesh];
            let ranges = self.cuts.ranges(part, job.detail);
            Some(ranges.fold((0, 0), |(n, sum), r| (n + 1, sum + r.len() / 3)))
        };
        let skin = |job: &SkinnedJob| {
            let part = &self.uploaded(job.mesh)?.submeshes[job.submesh];
            Some((1, lod_draw_range(part, job.lod_idx)?.len() / 3))
        };
        let shape = |shape| (1, self.primitives[&shape].index_count as usize / 3);
        let solid = |s: &Solids<'_>, squares: usize| {
            let shapes = s.shapes.iter().map(|j| shape(j.1));
            let grounds = s.terrain.iter().map(|j| (1, j.3 as usize / 3));
            let all = shapes
                .chain(grounds)
                .chain(s.meshes.iter().filter_map(mesh));
            let all = all.chain(s.skins.iter().filter_map(skin));
            let (draws, triangles) = all.fold((0, 0), |(n, sum), (m, t)| (n + m, sum + t as u64));
            (draws + squares as u32, triangles + 2 * squares as u64)
        };
        let (draws, triangles) = solid(solids, billboards);
        stats.draws += draws;
        stats.triangles += triangles;
        for (_, kind) in blended {
            let took = match kind {
                BlendDraw::Prim(_, of, _) => Some(shape(*of)),
                BlendDraw::Bb(..) => Some((1, 2)),
                BlendDraw::Mesh(job) => mesh(job),
                BlendDraw::Skinned(job) => skin(job),
                BlendDraw::Particles(job) => Some((1, 2 * job.count as usize)),
                BlendDraw::Splats(_) => None,
            };
            if let Some((draws, triangles)) = took {
                stats.draws += draws;
                stats.triangles += triangles as u64;
            }
        }
        for (casting, squares) in shadows {
            let (draws, triangles) = solid(casting, *squares);
            stats.shadow_draws += draws;
            stats.shadow_triangles += triangles;
        }
        self.views.stats = stats;
    }
}
