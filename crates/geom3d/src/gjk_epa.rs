use crate::gjk::{
    Sup, analytic_fast, cross, dot, gjk_simplex, norm_q30, raw, shrink, sub, support_pair,
    vec3_q30, xdir,
};
use crate::shapes::{Contact3, Convex3};
use alloc::vec::Vec;
use fixed::{Fx, QuatFx, Vec3Fx};

pub const EPA_MAX_FACES: usize = 64;

#[derive(Clone, Copy)]
struct Face {
    idx: [usize; 3],
    norm: [i32; 3],
    dist: i128,
}

fn make_face(verts: &[Sup], mut idx: [usize; 3], interior: [i128; 3]) -> Option<Face> {
    let (v0, v1, v2) = (
        raw(verts[idx[0]].v),
        raw(verts[idx[1]].v),
        raw(verts[idx[2]].v),
    );
    let mut n = xdir(sub(v1, v0), sub(v2, v0));
    if dot(n, shrink(sub(interior, v0))) > 0 {
        idx.swap(1, 2);
        n = n.map(|x| -x);
    }
    let norm = norm_q30(n)?;
    let dist = dot(v0, norm.map(i128::from)) >> 30;
    Some(Face { idx, norm, dist })
}

fn bary_points(verts: &[Sup], f: &Face) -> (Vec3Fx, Vec3Fx) {
    let (v0, v1, v2) = (verts[f.idx[0]], verts[f.idx[1]], verts[f.idx[2]]);
    let (p0, p1, p2) = (raw(v0.v), raw(v1.v), raw(v2.v));
    let (mut e1, mut e2, n) = (sub(p1, p0), sub(p2, p0), f.norm.map(i128::from));
    let mut ap = sub(n.map(|c| (c * f.dist) >> 30), p0);
    let peak = [e1, e2, ap]
        .into_iter()
        .flat_map(|v| v.map(|c| c.unsigned_abs()))
        .max()
        .unwrap_or(0);
    if peak > (1u128 << 16) {
        let sh = 127 - peak.leading_zeros() - 16;
        (e1, e2, ap) = (
            e1.map(|c| c >> sh),
            e2.map(|c| c >> sh),
            ap.map(|c| c >> sh),
        );
    }
    let area = cross(e1, e2);
    let den = dot(area, area);
    if den == 0 {
        return (v0.a, v0.b);
    }
    let (mut u, mut v) = (dot(cross(ap, e2), area), dot(cross(e1, ap), area));
    let mut w = den - u - v;
    if u < 0 || v < 0 || w < 0 {
        (u, v, w) = (1, 1, 1);
    }
    let sum = u + v + w;
    let mix = |a: Vec3Fx, b: Vec3Fx, c: Vec3Fx| {
        let [a, b, c] = [a, b, c].map(raw);
        let q = |k: usize| ((a[k] * w + b[k] * u + c[k] * v) / sum) as i32;
        Vec3Fx::new(Fx(q(0)), Fx(q(1)), Fx(q(2)))
    };
    (mix(v0.a, v1.a, v2.a), mix(v0.b, v1.b, v2.b))
}

fn epa(verts: &mut Vec<Sup>, sup: &impl Fn([i128; 3]) -> Sup) -> Option<Contact3> {
    let center = (0..4)
        .fold([0i128; 3], |acc, i| {
            let p = raw(verts[i].v);
            [acc[0] + p[0], acc[1] + p[1], acc[2] + p[2]]
        })
        .map(|c| c / 4);
    let mut faces: Vec<Face> = [[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]]
        .into_iter()
        .filter_map(|t| make_face(verts, t, center))
        .collect();
    if faces.len() < 4 {
        return None;
    }
    for _ in 0..EPA_MAX_FACES {
        let best_i = (0..faces.len()).min_by_key(|&i| faces[i].dist)?;
        let (f_norm, f_dist) = (faces[best_i].norm, faces[best_i].dist);
        let p = sup(f_norm.map(i128::from));
        let p_dist = dot(raw(p.v), f_norm.map(i128::from)) >> 30;
        if p_dist - f_dist <= 32 || verts.len() >= EPA_MAX_FACES || verts.iter().any(|x| x.v == p.v)
        {
            let (point_a, point_b) = bary_points(verts, &faces[best_i]);
            return Some(Contact3 {
                normal: vec3_q30(f_norm).neg(),
                depth: Fx(f_dist.clamp(0, i128::from(i32::MAX)) as i32),
                point_a,
                point_b,
            });
        }
        let p_idx = verts.len();
        verts.push(p);
        let (mut horizon, mut kept) = (Vec::<[usize; 2]>::new(), Vec::with_capacity(faces.len()));
        for &f in &faces {
            let fnrm = f.norm.map(i128::from);
            if dot(sub(raw(p.v), raw(verts[f.idx[0]].v)), fnrm) > 0 {
                for e in [
                    [f.idx[0], f.idx[1]],
                    [f.idx[1], f.idx[2]],
                    [f.idx[2], f.idx[0]],
                ] {
                    if let Some(pos) = horizon.iter().position(|&h| h == [e[1], e[0]]) {
                        horizon.swap_remove(pos);
                    } else {
                        horizon.push(e);
                    }
                }
            } else {
                kept.push(f);
            }
        }
        if horizon.is_empty() || kept.len() + horizon.len() > EPA_MAX_FACES {
            break;
        }
        for [e0, e1] in horizon {
            if let Some(nf) = make_face(verts, [e0, e1, p_idx], center) {
                kept.push(nf);
            }
        }
        faces = kept;
    }
    let best = faces.iter().min_by_key(|f| f.dist)?;
    let (point_a, point_b) = bary_points(verts, best);
    Some(Contact3 {
        normal: vec3_q30(best.norm).neg(),
        depth: Fx(best.dist.clamp(0, i128::from(i32::MAX)) as i32),
        point_a,
        point_b,
    })
}

pub fn contact_convex3(
    a: &Convex3,
    pos_a: Vec3Fx,
    rot_a: QuatFx,
    b: &Convex3,
    pos_b: Vec3Fx,
    rot_b: QuatFx,
) -> Option<Contact3> {
    if let Some(hit) = analytic_fast(a, pos_a, rot_a, b, pos_b, rot_b) {
        return hit;
    }
    let mut s = gjk_simplex(a, pos_a, rot_a, b, pos_b, rot_b)?;
    let sup = |dir: [i128; 3]| support_pair(a, pos_a, rot_a, b, pos_b, rot_b, dir);
    if s.len() < 4 {
        for cand in [
            [1 << 16, 0, 0],
            [-1 << 16, 0, 0],
            [0, 1 << 16, 0],
            [0, -1 << 16, 0],
            [0, 0, 1 << 16],
            [0, 0, -1 << 16],
        ] {
            if s.len() == 4 {
                break;
            }
            let p = sup(cand);
            if s.iter().all(|q| q.v != p.v) {
                s.push(p);
            }
        }
    }
    if s.len() == 4
        && let Some(c) = epa(&mut s, &sup)
    {
        return Some(c);
    }
    let n = pos_a.sub_sat(pos_b).normalize_or_zero();
    let normal = if n == Vec3Fx::ZERO { Vec3Fx::Y } else { n };
    let w = sup(raw(normal));
    Some(Contact3 {
        normal,
        depth: Fx::ratio(1, 64),
        point_a: w.a,
        point_b: w.b,
    })
}
