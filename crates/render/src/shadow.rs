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

/// Appends extruded shadow triangles for every edge intersecting `(light, radius)`. Each edge
/// extrudes into a convex 5-vertex fan `(a, b, b_far, m_far, a_far)` using the angle bisector
/// so near-180-degree walls cover the full shadow sector without chord leakage.
pub(crate) fn build_shadow_volume(
    light: [f32; 2],
    radius: f32,
    edges: &[OccluderEdge],
    out: &mut Vec<ShadowVertex>,
) {
    let r2 = radius * radius;
    let umbra = [1.0, 0.0];
    let mut tri = |p0, p1, p2| {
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
        tri(a, b, b_far);
        tri(a, b_far, m_far);
        tri(a, m_far, a_far);
    }
}
