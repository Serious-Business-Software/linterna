use crate::gjk::{cross, dot, norm_q30, raw, sub, vec3_q30};
use crate::gjk_epa::contact_convex3;
use crate::shapes::{Contact3, Convex3};
use core::fmt;
use fixed::{Fx, QuatFx, Ray3, RayHit3, Sat, Vec3Fx, isqrt_u128};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Geom3dError {
    EmptyMesh,
    IndexOutOfBounds,
    DegenerateTriangle,
    InvalidGrid,
}

impl fmt::Display for Geom3dError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmptyMesh => "triangle mesh has no triangles",
            Self::IndexOutOfBounds => "triangle index out of vertex bounds",
            Self::DegenerateTriangle => "triangle has zero area",
            Self::InvalidGrid => "heightfield grid dimensions or cell_size invalid",
        })
    }
}

impl core::error::Error for Geom3dError {}

/// The side a triangle faces, one long: the one from which its points go round counterclockwise. `None` if it has no
/// area.
pub fn triangle_normal(tri: [Vec3Fx; 3]) -> Option<Vec3Fx> {
    let [a, b, c] = tri.map(raw);
    norm_q30(cross(sub(b, a), sub(c, a))).map(vec3_q30)
}

fn shift_down(vs: &[[i128; 3]]) -> u32 {
    let peak = vs
        .iter()
        .flat_map(|v| v.map(|c| c.unsigned_abs()))
        .max()
        .unwrap_or(0);
    if peak <= (1u128 << 16) {
        0
    } else {
        127 - peak.leading_zeros() - 16
    }
}

fn seg_edge_closest(p0: [i128; 3], p1: [i128; 3], a: [i128; 3], b: [i128; 3]) -> Vec3Fx {
    let (d1_raw, d2_raw, r_raw) = (sub(p1, p0), sub(b, a), sub(p0, a));
    let sh = shift_down(&[d1_raw, d2_raw, r_raw]);
    let (d1, d2, r) = (
        d1_raw.map(|c| c >> sh),
        d2_raw.map(|c| c >> sh),
        r_raw.map(|c| c >> sh),
    );
    let (aa, ee, ff) = (dot(d1, d1), dot(d2, d2), dot(d2, r));
    let (c, bb) = (dot(d1, r), dot(d1, d2));
    let (mut s_num, mut s_den) = if aa == 0 {
        (0, 1)
    } else if ee == 0 {
        ((-c).clamp(0, aa), aa)
    } else {
        let denom = aa * ee - bb * bb;
        let sn = if denom != 0 {
            (bb * ff - c * ee).clamp(0, denom)
        } else {
            0
        };
        let sd = denom.max(1);
        let t_num = bb * sn + ff * sd;
        let t_den = ee * sd;
        if t_num < 0 {
            ((-c).clamp(0, aa), aa)
        } else if t_num > t_den {
            ((bb - c).clamp(0, aa), aa)
        } else {
            (sn, sd)
        }
    };
    if s_den == 0 {
        (s_num, s_den) = (0, 1);
    }
    Vec3Fx::new(
        Fx((p0[0] + d1_raw[0] * s_num / s_den) as i32),
        Fx((p0[1] + d1_raw[1] * s_num / s_den) as i32),
        Fx((p0[2] + d1_raw[2] * s_num / s_den) as i32),
    )
}

pub fn closest_on_triangle(p: Vec3Fx, tri: [Vec3Fx; 3], sh: [bool; 3]) -> (Vec3Fx, bool) {
    let (p, a, b, c) = (raw(p), raw(tri[0]), raw(tri[1]), raw(tri[2]));
    let (ab_raw, ac_raw) = (sub(b, a), sub(c, a));
    let (ap_raw, bp_raw, cp_raw) = (sub(p, a), sub(p, b), sub(p, c));
    let bit_sh = shift_down(&[ab_raw, ac_raw, ap_raw, bp_raw, cp_raw]);
    let (ab, ac) = (ab_raw.map(|v| v >> bit_sh), ac_raw.map(|v| v >> bit_sh));
    let (ap, bp, cp) = (
        ap_raw.map(|v| v >> bit_sh),
        bp_raw.map(|v| v >> bit_sh),
        cp_raw.map(|v| v >> bit_sh),
    );
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0 && d2 <= 0 {
        return (tri[0], sh[0] || sh[2]);
    }
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0 && d4 <= d3 {
        return (tri[1], sh[0] || sh[1]);
    }
    let vc = d1 * d4 - d3 * d2;
    let pt = |base: [i128; 3], e1: [i128; 3], n1: i128, e2: [i128; 3], n2: i128, den: i128| {
        Vec3Fx::new(
            Fx((base[0] + (e1[0] * n1 + e2[0] * n2) / den) as i32),
            Fx((base[1] + (e1[1] * n1 + e2[1] * n2) / den) as i32),
            Fx((base[2] + (e1[2] * n1 + e2[2] * n2) / den) as i32),
        )
    };
    if vc <= 0 && d1 >= 0 && d3 <= 0 {
        return (pt(a, ab_raw, d1, [0; 3], 0, d1 - d3), sh[0]);
    }
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0 && d5 <= d6 {
        return (tri[2], sh[1] || sh[2]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0 && d2 >= 0 && d6 <= 0 {
        return (pt(a, ac_raw, d2, [0; 3], 0, d2 - d6), sh[2]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0 && (d4 - d3) >= 0 && (d5 - d6) >= 0 {
        let w = d4 - d3;
        return (pt(b, sub(c, b), w, [0; 3], 0, w + (d5 - d6)), sh[1]);
    }
    (pt(a, ab_raw, vb, ac_raw, vc, va + vb + vc), false)
}

pub fn sphere_vs_triangle(
    center: Vec3Fx,
    r: Fx,
    tri: [Vec3Fx; 3],
    nrm: Vec3Fx,
    sh: [bool; 3],
) -> Option<Contact3> {
    let (cl, on_edge) = closest_on_triangle(center, tri, sh);
    let diff = center.sub_sat(cl);
    let d2 = diff.length_sq_raw();
    let dist_raw = isqrt_u128(d2);
    let r_pos = r.max(Fx::ZERO);
    if dist_raw >= u64::from(r_pos.0 as u32) {
        return None;
    }
    let mut normal = if d2 == 0 {
        nrm
    } else {
        diff.normalize_or_zero()
    };
    if d2 <= 64 || (on_edge && normal.dot_wide(nrm) > 0) {
        normal = nrm;
    }
    Some(Contact3 {
        normal,
        depth: r_pos.sub_sat(Fx(dist_raw.min(i32::MAX as u64) as i32)),
        point_a: center.sub_sat(normal.scale_sat(r_pos)),
        point_b: cl,
    })
}

/// The points at which the line from `p0` to `p1` and a triangle are nearest to each other: the one on the line, and the
/// one on the triangle. Both are the same if the line passes through the triangle.
pub fn segment_triangle_closest(p0: Vec3Fx, p1: Vec3Fx, tri: [Vec3Fx; 3]) -> (Vec3Fx, Vec3Fx) {
    let on_tri = |p| closest_on_triangle(p, tri, [false; 3]).0;
    let seg = p1.sub_sat(p0);
    let len = seg.length();
    let pierce = (len > Fx::ZERO)
        .then(|| Ray3::new(p0, seg.normalize_or_zero(), len))
        .flatten()
        .and_then(|ray| ray_triangle(ray, tri, Vec3Fx::ZERO))
        .map(|h| on_tri(h.point))
        .unwrap_or(p0);
    let (r0, r1) = (raw(p0), raw(p1));
    let cands = [
        p0,
        p1,
        pierce,
        seg_edge_closest(r0, r1, raw(tri[0]), raw(tri[1])),
        seg_edge_closest(r0, r1, raw(tri[1]), raw(tri[2])),
        seg_edge_closest(r0, r1, raw(tri[2]), raw(tri[0])),
    ];
    let pairs = cands.map(|p| (p, on_tri(p)));
    pairs
        .into_iter()
        .min_by_key(|(p, on)| p.sub_sat(*on).length_sq_raw())
        .unwrap_or(pairs[0])
}

pub fn capsule_vs_triangle(
    pos: Vec3Fx,
    rot: QuatFx,
    hh: Fx,
    r: Fx,
    tri: [Vec3Fx; 3],
    nrm: Vec3Fx,
    sh: [bool; 3],
) -> Option<Contact3> {
    let up = rot.rotate(Vec3Fx::Y).scale_sat(hh.max(Fx::ZERO));
    let (best_p, _) = segment_triangle_closest(pos.sub_sat(up), pos.add_sat(up), tri);
    sphere_vs_triangle(best_p, r, tri, nrm, sh)
}

pub fn convex_vs_triangle(
    shape: &Convex3,
    pos: Vec3Fx,
    rot: QuatFx,
    tri: [Vec3Fx; 3],
    nrm: Vec3Fx,
    sh: [bool; 3],
) -> Option<Contact3> {
    match *shape {
        Convex3::Sphere { radius } => sphere_vs_triangle(pos, radius, tri, nrm, sh),
        Convex3::CapsuleY {
            half_height,
            radius,
        } => capsule_vs_triangle(pos, rot, half_height, radius, tri, nrm, sh),
        _ => contact_convex3(
            shape,
            pos,
            rot,
            &Convex3::Hull {
                points: tri.to_vec(),
            },
            Vec3Fx::ZERO,
            QuatFx::IDENTITY,
        )
        .map(|mut c| {
            let (cl, on_shared) = closest_on_triangle(c.point_b, tri, sh);
            let interior = c.point_b == cl && !on_shared;
            if (on_shared || interior) && c.normal.dot_wide(nrm) > 0 {
                c.normal = nrm;
            }
            c
        }),
    }
}

pub fn ray_triangle(ray: Ray3, tri: [Vec3Fx; 3], face_nrm: Vec3Fx) -> Option<RayHit3> {
    let (a, dir) = (raw(tri[0]), ray.dir_q30.map(i128::from));
    let (e1, e2) = (sub(raw(tri[1]), a), sub(raw(tri[2]), a));
    let h = cross(dir, e2);
    let det = dot(e1, h);
    if det == 0 {
        return None;
    }
    let s = sub(raw(ray.origin), a);
    let (u, q) = (dot(s, h), cross(s, e1));
    let v = dot(dir, q);
    let inside = if det > 0 {
        u >= 0 && v >= 0 && u + v <= det
    } else {
        u <= 0 && v <= 0 && u + v >= det
    };
    if !inside {
        return None;
    }
    let t_raw = (dot(e2, q) << 30) / det;
    if t_raw < 0 || t_raw > i128::from(ray.max_dist.0) {
        return None;
    }
    let mut sat = Sat::default();
    let pt = [0, 1, 2].map(|i| sat.narrow_wide(raw(ray.origin)[i] + ((dir[i] * t_raw) >> 30)));
    Some(RayHit3 {
        toi: Fx(t_raw as i32),
        point: Vec3Fx::new(pt[0], pt[1], pt[2]),
        normal: if det < 0 { face_nrm.neg() } else { face_nrm },
    })
}
