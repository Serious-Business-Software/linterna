//! Simpler versions of a whole part that bones or morph targets move, each with a measured error.

use crate::models3d_bend::Bend;
use crate::models3d_cluster_error::Piece;
use crate::models3d_forsyth::forsyth_reorder;
use crate::models3d_lod::{Collapse, PIXEL_LINES};
use crate::models3d_lod_attrs::{AttrQuadrics, MAX_UV_SHIFT, varying};
use crate::models3d_opt::OptimizedSubmesh;
use crate::models3d_qem::{SubmeshLodInputs, bounding_radius, fx_from_f64_clamped};
use assets3d::LodRange3d;
use fixed::Fx;

/// How many of its triangles each version that is tried keeps of the one before it.
const STEP: f64 = 0.8;
/// The most that it may keep to be worth trying: some parts can hardly be made simpler.
const MOST_KEPT: f64 = 0.95;
/// How many times the distance doubles over which the choice of versions counts.
const DOUBLINGS: f64 = 8.0;

/// The indices of the full part and then of each simpler version, and the range and the distance of each. There are
/// at most as many as `ratios`, and the last has about the smallest of these shares of the triangles.
pub(crate) fn moving_levels(
    opt: &OptimizedSubmesh,
    inputs: &SubmeshLodInputs,
    normals: &[[f32; 3]],
    ratios: &[f32],
) -> (Vec<u32>, Vec<LodRange3d>) {
    let pos: Vec<[f64; 3]> = inputs.positions.iter().map(|p| p.map(f64::from)).collect();
    let tris = opt.indices_u32.chunks_exact(3);
    let tris: Vec<[u32; 3]> = tris.map(|t| [t[0], t[1], t[2]]).collect();
    let (radius, channels) = (
        bounding_radius(&pos).max(1e-6),
        varying(&pos, &tris, &inputs.attrs),
    );
    let bend = Bend::new(opt, inputs);
    let pulls = bend.as_ref().map_or_else(Vec::new, |b| b.pulls(&pos));
    let quadrics = AttrQuadrics::with(&pos, &tris, &inputs.attrs, &channels, &pulls, radius);
    let slide = radius * MAX_UV_SHIFT;
    // Nothing is refused: what a version changes is measured, and decides how far away it is drawn.
    let limits = (quadrics, slide * slide, f64::INFINITY);
    let mut work = Collapse::new(
        pos.clone(),
        tris.clone(),
        inputs.locked.clone(),
        None,
        true,
        limits,
    );
    let piece = Piece {
        pos: &pos,
        normals,
        attrs: &inputs.attrs,
        channels: &channels,
        bend: bend.as_ref(),
    };
    let mut tried: Vec<Version> = Vec::new();
    let simplest = ratios.iter().fold(1.0, |a, &b| f64::from(b).min(a));
    let mut aim = 1.0;
    while aim > simplest {
        aim = f64::max(aim * STEP, simplest);
        work.collapse_until((tris.len() as f64 * aim) as usize);
        let last = tried.last().map_or(tris.len(), |v| v.tris.len());
        if work.live_tris as f64 > last as f64 * MOST_KEPT {
            break;
        }
        let new: Vec<[u32; 3]> = work.left().collect();
        let error = piece.error(&tris, &new);
        // The near side of the part is closer than its middle, which is what the distance is measured to.
        let distance = error * PIXEL_LINES + radius;
        if distance >= f64::from(i16::MAX) {
            break;
        }
        tried.push(Version {
            tris: new,
            error,
            distance,
        });
    }
    let mut out = opt.indices_u32.clone();
    let mut lods = vec![LodRange3d {
        index_offset: 0,
        index_count: out.len() as u32,
        max_screen_error_px: 0,
        min_distance_fx: Fx::ZERO,
    }];
    for version in choose(tris.len(), radius, &tried, ratios.len() - 1) {
        let last = lods[lods.len() - 1].min_distance_fx.0;
        let raw: Vec<u32> = version.tris.iter().flatten().copied().collect();
        let share = (version.error / radius * 64.0).ceil();
        lods.push(LodRange3d {
            index_offset: out.len() as u32,
            index_count: raw.len() as u32,
            max_screen_error_px: (share as u16).max(lods.len() as u16),
            min_distance_fx: Fx(fx_from_f64_clamped(version.distance).0.max(last + 1)),
        });
        out.extend(forsyth_reorder(&raw, pos.len()));
    }
    (out, lods)
}

/// A version that could be packed, and the distance from which it looks like the full part.
struct Version {
    tris: Vec<[u32; 3]>,
    error: f64,
    distance: f64,
}

/// The simplest version and some of those before it, at most `most` in all: the ones with which the fewest triangles of
/// a part with `full` and this `radius` are drawn on average, when it is as often at 1 to 2 times its radius as at 2 to
/// 4, and so on for `DOUBLINGS`.
fn choose(full: usize, radius: f64, tried: &[Version], most: usize) -> Vec<&Version> {
    let Some((simplest, rest)) = tried.split_last() else {
        return Vec::new();
    };
    // Each bit of a mix says whether one of `rest` is in it. There are at most 12.
    let of = |mix: u32| {
        let chosen = rest
            .iter()
            .enumerate()
            .filter(move |(i, _)| mix >> i & 1 == 1);
        chosen.map(|(_, v)| v).chain([simplest])
    };
    let drawn = |mix: u32| {
        let (mut sum, mut size, mut at) = (0.0, full as f64, 0.0);
        for v in of(mix) {
            let from = (v.distance / radius).log2().clamp(at, DOUBLINGS);
            sum += size * (from - at);
            (size, at) = (v.tris.len() as f64, from);
        }
        sum + size * (DOUBLINGS - at)
    };
    let mixes = (0..1u32 << rest.len()).filter(|mix| (mix.count_ones() as usize) < most);
    let best = mixes.min_by(|&a, &b| drawn(a).total_cmp(&drawn(b)));
    of(best.unwrap_or_default()).collect()
}
