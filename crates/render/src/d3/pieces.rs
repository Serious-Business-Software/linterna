//! The diagnostic pictures of how much detail large meshes are drawn with: each cluster in a color of its own, or in
//! the color of its detail. They need no pipeline that the other diagnostic pictures do not have.

use super::DrawUniform3d;
use super::aov::CapturePass3d;
use super::cuts::Detail;
use super::models::{CachedModel3d, CachedSubmesh3d, ModelKey};
use super::sight::Sight;
use super::skin::SkinnedJob;
use game::d3::{AlphaMode3d, Material3d};

/// The color of what is not in clusters in [`CapturePass3d::Clusters`], and of what has only one version in
/// [`CapturePass3d::DetailLevels`].
pub const ONE_PIECE_RGB: [u8; 3] = [128; 3];

/// From the full mesh to the simplest.
const LEVELS: [[u8; 3]; 10] = [
    [230, 30, 30],
    [250, 130, 20],
    [245, 215, 30],
    [140, 210, 40],
    [30, 160, 60],
    [20, 195, 185],
    [60, 140, 250],
    [55, 60, 200],
    [140, 60, 210],
    [240, 110, 200],
];

/// The color of a level of detail in [`CapturePass3d::DetailLevels`]. Level 0 is the full mesh, and each one after it has
/// about half of the triangles of the one before. All levels from 9 on share a color.
pub fn detail_level_rgb(level: u32) -> [u8; 3] {
    LEVELS[(level as usize).min(LEVELS.len() - 1)]
}

/// How many colors the clusters take turns with.
const CLUSTER_COLORS: u32 = 64;

/// The color of a cluster in [`CapturePass3d::Clusters`], from the part of the model it is in and its number there. It is
/// never close to gray, and clusters whose numbers are close to each other never share one.
pub fn cluster_rgb(part: u32, cluster: u32) -> [u8; 3] {
    // Steps of the golden ratio around the color wheel, so that neighbours are far apart on it.
    let turn = cluster_color(part, cluster);
    let hue = (turn * 949) % 1536;
    let low = 20 + turn % 3 * 30;
    let high = 255 - turn % 4 * 25;
    let rise = low + (high - low) * (hue % 256) / 255;
    let fall = low + high - rise;
    let [low, high, rise, fall] = [low, high, rise, fall].map(|v| v as u8);
    match hue / 256 {
        0 => [high, rise, low],
        1 => [fall, high, low],
        2 => [low, high, rise],
        3 => [low, fall, high],
        4 => [rise, low, high],
        _ => [high, low, fall],
    }
}

fn cluster_color(part: u32, cluster: u32) -> u32 {
    part.wrapping_mul(23).wrapping_add(cluster) % CLUSTER_COLORS
}

impl CapturePass3d {
    pub(super) fn shows_pieces(self) -> bool {
        matches!(self, CapturePass3d::Clusters | CapturePass3d::DetailLevels)
    }
}

/// Whether the ordinary picture blends a part with what is behind it, and so draws it in full.
pub(super) fn is_blended(model: &CachedModel3d, part: usize, own: Option<Material3d>) -> bool {
    let packed = || {
        let material = model.submeshes[part].material?;
        Some(model.materials.get(usize::from(material))?.mat.alpha_mode)
    };
    own.map(|m| m.alpha_mode).or_else(packed) == Some(AlphaMode3d::Blend)
}

fn flat([r, g, b]: [u8; 3]) -> [f32; 4] {
    [r, g, b, 255].map(|v| f32::from(v) / 255.0)
}

/// Makes the clouds of particles, which come first, and of splats gray.
pub(super) fn clouds_in_gray(draws: &mut [DrawUniform3d], particles: usize) {
    let (particles, splats) = draws.split_at_mut(particles);
    for draw in particles {
        draw.model[3] = flat(ONE_PIECE_RGB);
    }
    for draw in splats {
        draw.base_color = flat(ONE_PIECE_RGB);
    }
}

/// The color of a part drawn in one of its whole versions.
fn whole_color(pass: CapturePass3d, part: &CachedSubmesh3d, level: usize) -> [f32; 4] {
    let versions = part.lods.len() > 1 || part.clusters.is_some();
    flat(match pass {
        CapturePass3d::DetailLevels if versions => detail_level_rgb(level as u32),
        _ => ONE_PIECE_RGB,
    })
}

/// A part to draw: its uniform, its model, which part, whether both sides show, and in what detail.
pub(super) type PartJob = (u32, ModelKey, usize, bool, Detail);

impl super::Renderer3d {
    /// Gives what is drawn in one piece its color, and splits the parts in clusters into a cut for each color.
    pub(super) fn color_pieces(
        &mut self,
        pass: CapturePass3d,
        sight: &Sight,
        draws: &mut Vec<DrawUniform3d>,
        jobs: &mut Vec<PartJob>,
        skinned: &[SkinnedJob],
    ) {
        for draw in &mut *draws {
            draw.emissive = flat(ONE_PIECE_RGB);
        }
        for job in skinned {
            if let Some(model) = self.model_cache.get(job.mesh) {
                let part = &model.submeshes[job.submesh];
                draws[job.draw_idx as usize].emissive = whole_color(pass, part, job.lod_idx);
            }
        }
        let mut cuts = std::mem::take(&mut self.cuts);
        for (draw, key, si, double_sided, detail) in std::mem::take(jobs) {
            let Some(part) = self.uploaded(key).map(|m| &m.submeshes[si]) else {
                continue;
            };
            let mut uniform = draws[draw as usize];
            if let Detail::Level(level) = detail {
                draws[draw as usize].emissive = whole_color(pass, part, level);
                jobs.push((draw, key, si, double_sided, detail));
                continue;
            }
            let Some(tree) = &part.clusters else {
                continue;
            };
            // Clusters of the same color share a uniform.
            let (part, model) = (si as u32, uniform.model);
            let levels = (pass == CapturePass3d::DetailLevels).then(|| tree.levels());
            let color = |c: u32| match &levels {
                Some(levels) => levels[c as usize].min(LEVELS.len() as u32 - 1),
                None => cluster_color(part, c),
            };
            for (color, detail) in cuts.split(tree, detail, (&model, color), |b| sight.sees(b)) {
                uniform.emissive = flat(match levels {
                    Some(_) => detail_level_rgb(color),
                    None => cluster_rgb(0, color),
                });
                jobs.push((draws.len() as u32, key, si, double_sided, detail));
                draws.push(uniform);
            }
        }
        self.cuts = cuts;
    }
}
