//! Quadric Error Metric (QEM) math helpers and submesh seam/morph/joint extraction for LOD generation.

use crate::models3d_opt::OptimizedSubmesh;
use assets3d::l3d2_types::VertexFormatId;
use fixed::Fx;
use std::collections::BTreeMap;

/// Packed symmetric 4x4 Garland-Heckbert plane quadric `[aa, ab, ac, ad, bb, bc, bd, cc, cd, dd]`.
pub type Quadric = [f64; 10];

/// Adds two symmetric 4x4 quadrics componentwise.
pub fn add_quadric(a: Quadric, b: Quadric) -> Quadric {
    std::array::from_fn(|i| a[i] + b[i])
}

/// 3D dot product in `f64`.
pub fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Evaluates `p^T * q * p` for homogeneous point `[x, y, z, 1]`.
pub fn eval_quadric(q: Quadric, [x, y, z]: [f64; 3]) -> f64 {
    q[0] * x * x
        + q[4] * y * y
        + q[7] * z * z
        + q[9]
        + 2.0 * (q[1] * x * y + q[2] * x * z + q[5] * y * z + q[3] * x + q[6] * y + q[8] * z)
}

/// Unnormalized face normal `(b - a) x (c - a)` for triangle `t`.
pub fn tri_cross(pos: &[[f64; 3]], t: [u32; 3]) -> [f64; 3] {
    let [a, b, c] = t.map(|i| pos[i as usize]);
    let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ]
}

/// Unit-plane fundamental quadric `K = p * p^T` for triangle `t`, or zero if degenerate.
pub fn tri_plane_quadric(pos: &[[f64; 3]], t: [u32; 3]) -> Quadric {
    let n = tri_cross(pos, t);
    let len = dot3(n, n).sqrt();
    if len <= 1e-18 {
        return [0.0; 10];
    }
    let [a, b, c] = n.map(|v| v / len);
    let d = -dot3([a, b, c], pos[t[0] as usize]);
    [
        a * a,
        a * b,
        a * c,
        a * d,
        b * b,
        b * c,
        b * d,
        c * c,
        c * d,
        d * d,
    ]
}

/// Non-negative `f64` IEEE-754 bit key for half-edge collapse `u -> v` (preserves numeric order).
pub fn collapse_err_bits(u: usize, v: usize, pos: &[[f64; 3]], q: &[Quadric]) -> u64 {
    let e = eval_quadric(add_quadric(q[u], q[v]), pos[v]);
    if !e.is_finite() {
        f64::MAX.to_bits()
    } else if e > 0.0 {
        e.to_bits()
    } else {
        0
    }
}

/// Converts a non-negative `f64` distance into clamped `Q16.16` [`Fx`].
pub fn fx_from_f64_clamped(v: f64) -> Fx {
    let max_fx = f64::from(i32::MAX) / 65_536.0;
    let c = if v.is_finite() {
        v.clamp(0.0, max_fx)
    } else {
        max_fx
    };
    Fx((c * 65_536.0).round().clamp(0.0, f64::from(i32::MAX)) as i32)
}

/// Maximum vertex distance from the arithmetic centroid of `pos`.
pub fn bounding_radius(pos: &[[f64; 3]]) -> f64 {
    if pos.is_empty() {
        return 0.0;
    }
    let inv = 1.0 / pos.len() as f64;
    let c = pos
        .iter()
        .fold([0.0; 3], |s, p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]])
        .map(|s| s * inv);
    pos.iter()
        .map(|p| {
            let d = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
            dot3(d, d).sqrt()
        })
        .fold(0.0f64, f64::max)
}

/// Returns triangle vertex indices sorted ascending for unordered identity comparison.
pub fn sort3(mut t: [u32; 3]) -> [u32; 3] {
    if t[0] > t[1] {
        t.swap(0, 1);
    }
    if t[1] > t[2] {
        t.swap(1, 2);
    }
    if t[0] > t[1] {
        t.swap(0, 1);
    }
    t
}

/// Canonical position key normalizing `-0.0` and `+0.0` to the same bit pattern.
fn pos_key(p: [f32; 3]) -> [u32; 3] {
    p.map(|c| if c == 0.0 { 0 } else { c.to_bits() })
}

/// Extracted geometry, attributes, seam/morph lock flags, and optional joint IDs for LOD generation.
#[derive(Clone, Debug, PartialEq)]
pub struct SubmeshLodInputs {
    pub positions: Vec<[f32; 3]>,
    pub locked: Vec<bool>,
    pub bone_ids: Option<Vec<[u8; 4]>>,
    /// Colour (0 to 1), then both texture coordinates; the second is zero in formats without it.
    pub attrs: Vec<[f32; 8]>,
}

/// Extracts positions, attributes, locked seam/morph flags, and optional skin joint IDs from `opt`.
///
/// Marks any vertex sharing a quantized position with another welded vertex (UV/normal/color
/// split seam) and any vertex targeted by a sparse morph delta as locked.
pub fn submesh_lod_inputs(opt: &OptimizedSubmesh) -> SubmeshLodInputs {
    let (stride, vc) = (opt.format.byte_stride(), opt.vertex_count as usize);
    let joint_off = match opt.format {
        VertexFormatId::Skinned44 => Some(32usize),
        VertexFormatId::SkinnedUv1_52 => Some(40usize),
        VertexFormatId::Static32 | VertexFormatId::StaticUv1_40 => None,
    };
    let has_uv1 = matches!(
        opt.format,
        VertexFormatId::StaticUv1_40 | VertexFormatId::SkinnedUv1_52
    );
    let (mut positions, mut attrs) = (Vec::with_capacity(vc), Vec::with_capacity(vc));
    let mut counts: BTreeMap<[u32; 3], usize> = BTreeMap::new();
    let mut bone_ids = joint_off.map(|_| Vec::with_capacity(vc));
    for vi in 0..vc {
        let v = &opt.vertex_bytes[vi * stride..(vi + 1) * stride];
        let float = |o: usize| f32::from_le_bytes([v[o], v[o + 1], v[o + 2], v[o + 3]]);
        let p = [0, 4, 8].map(float);
        attrs.push(std::array::from_fn(|k| match k {
            0..4 => f32::from(v[20 + k]) / 255.0,
            6.. if !has_uv1 => 0.0,
            _ => float(8 + k * 4),
        }));
        *counts.entry(pos_key(p)).or_insert(0) += 1;
        positions.push(p);
        if let (Some(jo), Some(bs)) = (joint_off, bone_ids.as_mut()) {
            bs.push([v[jo], v[jo + 1], v[jo + 2], v[jo + 3]]);
        }
    }
    let mut locked: Vec<bool> = positions
        .iter()
        .map(|&p| counts[&pos_key(p)] >= 2)
        .collect();
    for d in opt.morphs.iter().flat_map(|m| &m.entries) {
        if let Some(slot) = locked.get_mut(d.vertex_index as usize) {
            *slot = true;
        }
    }
    SubmeshLodInputs {
        positions,
        locked,
        bone_ids,
        attrs,
    }
}
