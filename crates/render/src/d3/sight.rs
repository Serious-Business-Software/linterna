//! What each camera draws into the picture and into the shadow map.

use super::lighting::Solids;
use super::models::{MeshJob, lod_draw_range};
use super::skin::SkinnedJob;
use super::{BlendDraw, Renderer3d};

/// What drawing the last frame's 3D took, over all its cameras.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewStats3d {
    /// Draws of solid and see-through surfaces into the picture, without splats, lines and the search for near light.
    pub draws: u32,
    pub triangles: u64,
    pub shadow_draws: u32,
    pub shadow_triangles: u64,
}

/// What the renderer keeps about views from one frame to the next.
#[derive(Default)]
pub(super) struct Views {
    pub stats: ViewStats3d,
}

/// The draws of one kind of surface.
pub(super) struct Jobs<T> {
    pub seen: Vec<T>,
    pub shadow: Vec<T>,
}

impl<T: Copy> Jobs<T> {
    pub fn new() -> Self {
        Jobs {
            seen: Vec::new(),
            shadow: Vec::new(),
        }
    }

    pub fn add(&mut self, job: T, casts: bool) {
        self.seen.push(job);
        self.shadow.extend(casts.then_some(job));
    }
}

impl Renderer3d {
    /// What drawing the last frame's 3D took.
    pub fn view_stats(&self) -> ViewStats3d {
        self.views.stats
    }

    /// Adds up what one camera's picture and its shadow map draw.
    pub(super) fn tally(
        &mut self,
        solids: &Solids<'_>,
        blended: &[(f32, BlendDraw)],
        billboards: usize,
        shadows: Option<(&Solids<'_>, usize)>,
    ) {
        let mut stats = self.views.stats;
        let mesh = |job: &MeshJob| {
            let part = &self.uploaded(job.mesh)?.submeshes[job.submesh];
            Some(lod_draw_range(part, job.lod_idx)?.len() / 3)
        };
        let skin = |job: &SkinnedJob| {
            let part = &self.model_cache.get(job.mesh)?.submeshes[job.submesh];
            Some(lod_draw_range(part, job.lod_idx)?.len() / 3)
        };
        let shape = |shape| self.primitives[&shape].index_count as usize / 3;
        let solid = |s: &Solids<'_>, squares: usize| {
            let shapes = s.shapes.iter().map(|j| shape(j.1));
            let grounds = s.terrain.iter().map(|j| j.3 as usize / 3);
            let all = shapes
                .chain(grounds)
                .chain(s.meshes.iter().filter_map(mesh));
            let all = all.chain(s.skins.iter().filter_map(skin));
            let (draws, triangles) = all.fold((0, 0), |(n, sum), t| (n + 1, sum + t as u64));
            (draws + squares as u32, triangles + 2 * squares as u64)
        };
        let (draws, triangles) = solid(solids, billboards);
        stats.draws += draws;
        stats.triangles += triangles;
        for (_, kind) in blended {
            let triangles = match kind {
                BlendDraw::Prim(_, of, _) => Some(shape(*of)),
                BlendDraw::Bb(..) => Some(2),
                BlendDraw::Mesh(job) => mesh(job),
                BlendDraw::Skinned(job) => skin(job),
                BlendDraw::Particles(job) => Some(2 * job.count as usize),
                BlendDraw::Splats(_) => None,
            };
            if let Some(triangles) = triangles {
                stats.draws += 1;
                stats.triangles += triangles as u64;
            }
        }
        if let Some((casting, squares)) = shadows {
            let (draws, triangles) = solid(casting, squares);
            stats.shadow_draws += draws;
            stats.shadow_triangles += triangles;
        }
        self.views.stats = stats;
    }
}
