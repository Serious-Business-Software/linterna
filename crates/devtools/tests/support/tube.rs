//! A tube that bends in five places, and how far its simpler versions are from it.
#![allow(dead_code)]

use assets3d::{L3dVertexWords, SubmeshAsset3d};
use devtools::models3d_levels::PartLevels;
use devtools::models3d_opt::{OptimizedSubmesh, optimize_submesh};

pub const BONES: usize = 6;
/// The length of each bone of the tube.
const LONG: f32 = 0.5;
pub const THICK: f32 = 0.2;
pub const AROUND: usize = 32;

/// How much of each bone a point this far up the tube follows.
pub type Weights = fn(f32, usize) -> [f32; BONES];

/// Each joint bends over half the length of a bone.
pub fn smooth(y: f32, _: usize) -> [f32; BONES] {
    let at = (y / LONG).clamp(0.0, BONES as f32 - 0.001);
    let (bone, part) = (at as usize, at.fract());
    let mut out = [0.0; BONES];
    let next = ((part - 0.5) * 2.0).clamp(0.0, 1.0) * 0.5;
    let last = ((0.5 - part) * 2.0).clamp(0.0, 1.0) * 0.5;
    out[bone] = 1.0 - next - last;
    out[(bone + 1).min(BONES - 1)] += next;
    out[bone.saturating_sub(1)] += last;
    out
}

/// As [`smooth`], but every eighth column is held back by the first bone.
pub fn torn(y: f32, column: usize) -> [f32; BONES] {
    let mut out = smooth(y, column);
    if column.is_multiple_of(8) {
        out = out.map(|w| w * 0.9);
        out[0] += 0.1;
    }
    out
}

fn tube(weights: Weights, along: usize) -> SubmeshAsset3d {
    let mut vertices = Vec::new();
    for ring in 0..=along {
        for column in 0..AROUND {
            let y = ring as f32 / along as f32 * LONG * BONES as f32;
            let (sin, cos) = (column as f32 / AROUND as f32 * std::f32::consts::TAU).sin_cos();
            // The strongest bones first, as exporters write them.
            let mut all: Vec<_> = weights(y, column).into_iter().zip(0u8..).collect();
            all.sort_by(|a, b| b.0.total_cmp(&a.0));
            let w = [0, 1, 2, 3].map(|i| (all[i].0 * 65_535.0).round() as u32);
            let bone = |i: usize| if w[i] > 0 { all[i].1 } else { 0 };
            vertices.push(L3dVertexWords {
                pos: [THICK * cos, y, THICK * sin].map(f32::to_bits),
                normal: [cos, 0.0, sin].map(f32::to_bits),
                uv0: [0; 2],
                tangent: [0.0f32, 1.0, 0.0, 1.0].map(f32::to_bits),
                color_rgba8: 0xFFFF_FFFF,
                uv1: [0; 2],
                joints_u8x4: u32::from_le_bytes([0, 1, 2, 3].map(bone)),
                weights_unorm16x4: [w[0] | w[1] << 16, w[2] | w[3] << 16],
            });
        }
    }
    let mut indices = Vec::new();
    for ring in 0..along {
        for column in 0..AROUND {
            let [a, b] = [column, (column + 1) % AROUND].map(|c| (ring * AROUND + c) as u32);
            let [c, d] = [a, b].map(|v| v + AROUND as u32);
            indices.extend([a, c, b, b, c, d]);
        }
    }
    SubmeshAsset3d {
        name: "arm".to_owned(),
        part_order: None,
        group: 0,
        material: None,
        skin: Some(0),
        bone_palette: (0..BONES as u16).collect(),
        vertices,
        indices,
        morph_targets: Vec::new(),
        default_morph_weights: Vec::new(),
    }
}

/// Where each vertex is when every joint is turned by `turn` against the one before it.
fn bent(opt: &OptimizedSubmesh, turn: f32) -> Vec<[f32; 3]> {
    // For each bone its angle, and where its joint is now.
    let mut bones = [(0.0f32, [0.0f32; 2]); BONES];
    for i in 1..BONES {
        let (angle, [x, y]) = bones[i - 1];
        let (sin, cos) = angle.sin_cos();
        bones[i] = (angle + turn, [x - LONG * sin, y + LONG * cos]);
    }
    let place = |v: &[u8]| {
        let float = |o: usize| f32::from_le_bytes([v[o], v[o + 1], v[o + 2], v[o + 3]]);
        let p = [0, 4, 8].map(float);
        let mut out = [0.0, 0.0, p[2]];
        for i in 0..4 {
            let o = 36 + 2 * i;
            let weight = f32::from(u16::from_le_bytes([v[o], v[o + 1]])) / 65_535.0;
            let bone = usize::from(v[32 + i]);
            let (angle, [x, y]) = bones[bone];
            let (sin, cos) = angle.sin_cos();
            let up = p[1] - LONG * bone as f32;
            out[0] += weight * (x + cos * p[0] - sin * up);
            out[1] += weight * (y + sin * p[0] + cos * up);
        }
        out
    };
    opt.vertex_bytes.chunks_exact(44).map(place).collect()
}

fn minus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] - b[k])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The distance from `p` to a triangle.
fn distance(p: [f32; 3], [a, b, c]: [[f32; 3]; 3]) -> f32 {
    let edge = |a: [f32; 3], b: [f32; 3]| {
        let (ab, ap) = (minus(b, a), minus(p, a));
        let t = (dot(ap, ab) / dot(ab, ab).max(1e-12)).clamp(0.0, 1.0);
        let off = minus(ap, ab.map(|v| v * t));
        dot(off, off).sqrt()
    };
    let (ab, ac, ap) = (minus(b, a), minus(c, a), minus(p, a));
    let (d00, d01, d11) = (dot(ab, ab), dot(ab, ac), dot(ac, ac));
    let (d20, d21) = (dot(ap, ab), dot(ap, ac));
    let whole = d00 * d11 - d01 * d01;
    let (v, w) = (
        (d11 * d20 - d01 * d21) / whole,
        (d00 * d21 - d01 * d20) / whole,
    );
    if whole > 1e-12 && v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
        let off = [0, 1, 2].map(|k| ap[k] - ab[k] * v - ac[k] * w);
        return dot(off, off).sqrt();
    }
    edge(a, b).min(edge(b, c)).min(edge(c, a))
}

/// The distance at which one unit is a pixel, in a picture of 720 lines and a view of 60 degrees as levels count it.
const PIXEL_LINES: f32 = 720.0;

/// A simpler version: its triangles, the error it is chosen by, and how far it really is from the full part.
pub type Version = (usize, f32, f32);

/// The simpler versions of a tube of `along` rings, when every joint is turned by each of `turns`.
pub fn versions<const N: usize>(
    weights: Weights,
    along: usize,
    turns: [f32; N],
) -> [Vec<Version>; N] {
    let opt = optimize_submesh(&tube(weights, along), false);
    let levels = PartLevels::new(&opt, None, false);
    assert!(levels.clusters.is_none());
    assert_eq!(
        levels.indices[..opt.indices_u32.len()],
        opt.indices_u32[..],
        "the full part stays as it was"
    );
    turns.map(|turn| {
        let places = bent(&opt, turn);
        let simpler = levels.lods.iter().skip(1).map(|lod| {
            let range = lod.index_offset as usize..(lod.index_offset + lod.index_count) as usize;
            let tris: Vec<_> = levels.indices[range]
                .chunks_exact(3)
                .map(|t| [0, 1, 2].map(|k| places[t[k] as usize]))
                .collect();
            let nearest = |p: &[f32; 3]| {
                let all = tris.iter().map(|&t| distance(*p, t));
                all.fold(f32::INFINITY, f32::min)
            };
            let off = places.iter().step_by(5).map(nearest).fold(0.0, f32::max);
            // A part is as far away as its middle, and its near end is half its length closer.
            let near = lod.min_distance_fx.0 as f32 / 65_536.0 - LONG * BONES as f32 * 0.5;
            (tris.len(), near / PIXEL_LINES, off)
        });
        simpler.collect()
    })
}
