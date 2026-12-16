//! Shadow volume extrusion for 2D occluder edges.

use crate::frame::OccluderEdge;
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub(crate) struct ShadowVertex {
    pub(crate) pos: [f32; 2],
    pub(crate) uv: [f32; 2],
}

pub(crate) const SHADOW_VERTEX_BYTES: u64 = std::mem::size_of::<ShadowVertex>() as u64;
pub const SHADOW_MASK_WGSL: &str = include_str!("shaders/shadow_mask.wgsl");
pub const LIGHT_SHADOWED_WGSL: &str = include_str!("shaders/light_shadowed.wgsl");

fn dist_sq_to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let len_sq = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if len_sq > 1e-12 {
        ((ap[0] * ab[0] + ap[1] * ab[1]) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (dx, dy) = (p[0] - (a[0] + ab[0] * t), p[1] - (a[1] + ab[1] * t));
    dx * dx + dy * dy
}

fn norm(v: [f32; 2]) -> Option<([f32; 2], f32)> {
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    (len > 1e-5).then(|| ([v[0] / len, v[1] / len], len))
}

/// Cosine and sine of the half-angle of each outward penumbra wedge on `Quality::Full` (0.08 radians, about 4.6
/// degrees), written out so every platform builds the same vertices.
const PENUMBRA_COS: f32 = 0.996_801_7;
const PENUMBRA_SIN: f32 = 0.079_914_69;

fn rotate(d: [f32; 2], cos_a: f32, sin_a: f32) -> [f32; 2] {
    [d[0] * cos_a - d[1] * sin_a, d[0] * sin_a + d[1] * cos_a]
}

fn push_wedge(
    out: &mut Vec<ShadowVertex>,
    origin: [f32; 2],
    dir: [f32; 2],
    out_dir: [f32; 2],
    far: f32,
) {
    let inner = [origin[0] + dir[0] * far, origin[1] + dir[1] * far];
    let outer = [origin[0] + out_dir[0] * far, origin[1] + out_dir[1] * far];
    out.push(ShadowVertex {
        pos: origin,
        uv: [0.0, 0.0],
    });
    out.push(ShadowVertex {
        pos: inner,
        uv: [1.0, 0.0],
    });
    out.push(ShadowVertex {
        pos: outer,
        uv: [0.0, 1.0],
    });
}

/// Appends extruded shadow triangles for every edge intersecting `(light, radius)`. Each edge
/// extrudes into a convex 5-vertex fan `(a, b, b_far, m_far, a_far)` using the angle bisector
/// so near-180-degree walls cover the full shadow sector without chord leakage. When `soft` is
/// true, two outward penumbra wedges soften each silhouette edge while `Max` blending keeps
/// joined wall corners leak-free.
pub(crate) fn build_shadow_volume(
    light: [f32; 2],
    radius: f32,
    edges: &[OccluderEdge],
    soft: bool,
    out: &mut Vec<ShadowVertex>,
) {
    let r2 = radius * radius;
    let (cos_a, sin_a) = (PENUMBRA_COS, PENUMBRA_SIN);
    let umbra = [1.0, 0.0];
    let tri = |out: &mut Vec<ShadowVertex>, p0, p1, p2| {
        for pos in [p0, p1, p2] {
            out.push(ShadowVertex { pos, uv: umbra });
        }
    };
    for edge in edges {
        if dist_sq_to_segment(light, edge.a, edge.b) >= r2 {
            continue;
        }
        let (mut a, mut b) = (edge.a, edge.b);
        let (mut va, mut vb) = (
            [a[0] - light[0], a[1] - light[1]],
            [b[0] - light[0], b[1] - light[1]],
        );
        let cross = va[0] * vb[1] - va[1] * vb[0];
        if cross.abs() <= 1e-6 {
            continue;
        }
        if cross < 0.0 {
            std::mem::swap(&mut a, &mut b);
            std::mem::swap(&mut va, &mut vb);
        }
        let (Some((da, ra)), Some((db, rb))) = (norm(va), norm(vb)) else {
            continue;
        };
        let bis = match norm([da[0] + db[0], da[1] + db[1]]) {
            Some((v, _)) => v,
            None => match norm([b[1] - a[1], a[0] - b[0]]) {
                Some((v, _)) => v,
                None => continue,
            },
        };
        let far = ra.max(rb) + radius * 3.0;
        let extrude = |d: [f32; 2]| [light[0] + d[0] * far, light[1] + d[1] * far];
        let (a_far, b_far, m_far) = (extrude(da), extrude(db), extrude(bis));
        tri(out, a, b, b_far);
        tri(out, a, b_far, m_far);
        tri(out, a, m_far, a_far);
        if soft {
            push_wedge(out, a, da, rotate(da, cos_a, -sin_a), far);
            push_wedge(out, b, db, rotate(db, cos_a, sin_a), far);
        }
    }
}
