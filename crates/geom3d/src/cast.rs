use crate::bvh::TriMesh3;
use crate::gjk::{cross, dot, norm_q30, raw, shrink, sub, vec3_q30, xdir};
use crate::gjk_epa::contact_convex3;
use crate::shapes::Convex3;
use crate::tri::closest_on_triangle;
use alloc::vec::Vec;
use fixed::{Affine3, Fx, QuatFx, Vec3Fx};

pub const CAST3_STEP_BUDGET: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastHit3 {
    pub fraction: Fx,
    pub point: Vec3Fx,
    pub normal: Vec3Fx,
}

fn common_shift(vs: &[[i128; 3]], bits: u32) -> u32 {
    let peak = vs
        .iter()
        .flat_map(|v| v.map(|c| c.unsigned_abs()))
        .max()
        .unwrap_or(0);
    if peak <= (1u128 << bits) {
        0
    } else {
        127 - peak.leading_zeros() - bits
    }
}

fn simplex_closest(s: &mut Vec<([i128; 3], Vec3Fx)>, x: [i128; 3]) -> [i128; 3] {
    if s.len() == 1 {
        return s[0].0;
    }
    if s.len() == 2 {
        let (a, b) = (s[1].0, s[0].0);
        let (ab_raw, ax_raw) = (sub(b, a), sub(x, a));
        let sh = common_shift(&[ab_raw, ax_raw], 30);
        let (ab, ax) = (ab_raw.map(|v| v >> sh), ax_raw.map(|v| v >> sh));
        let dd = dot(ab, ab);
        let t = if dd > 0 { dot(ax, ab).clamp(0, dd) } else { 0 };
        if t == 0 {
            s.remove(0);
            return a;
        }
        if t == dd {
            s.remove(1);
            return b;
        }
        return [0, 1, 2].map(|i| a[i] + ab_raw[i] * t / dd);
    }
    if s.len() == 3 {
        let (a, b, c) = (s[2].0, s[1].0, s[0].0);
        let (ab_raw, ac_raw) = (sub(b, a), sub(c, a));
        let (ap_raw, bp_raw, cp_raw) = (sub(x, a), sub(x, b), sub(x, c));
        let sh = common_shift(&[ab_raw, ac_raw, ap_raw, bp_raw, cp_raw], 22);
        let (ab, ac) = (ab_raw.map(|v| v >> sh), ac_raw.map(|v| v >> sh));
        let (ap, bp, cp) = (
            ap_raw.map(|v| v >> sh),
            bp_raw.map(|v| v >> sh),
            cp_raw.map(|v| v >> sh),
        );
        let (d1, d2) = (dot(ab, ap), dot(ac, ap));
        if d1 <= 0 && d2 <= 0 {
            s.drain(0..2);
            return a;
        }
        let (d3, d4) = (dot(ab, bp), dot(ac, bp));
        if d3 >= 0 && d4 <= d3 {
            s.remove(2);
            s.remove(0);
            return b;
        }
        let vc = d1 * d4 - d3 * d2;
        if vc <= 0 && d1 >= 0 && d3 <= 0 {
            s.remove(0);
            return [0, 1, 2].map(|i| a[i] + ab_raw[i] * d1 / (d1 - d3));
        }
        let (d5, d6) = (dot(ab, cp), dot(ac, cp));
        if d6 >= 0 && d5 <= d6 {
            s.drain(1..3);
            return c;
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0 && d2 >= 0 && d6 <= 0 {
            s.remove(1);
            return [0, 1, 2].map(|i| a[i] + ac_raw[i] * d2 / (d2 - d6));
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0 && (d4 - d3) >= 0 && (d5 - d6) >= 0 {
            s.remove(2);
            let w = d4 - d3;
            let bc_raw = sub(c, b);
            return [0, 1, 2].map(|i| b[i] + bc_raw[i] * w / (w + d5 - d6));
        }
        let den = va + vb + vc;
        return [0, 1, 2].map(|i| a[i] + (ab_raw[i] * vb + ac_raw[i] * vc) / den);
    }
    let (a, b, c, d) = (s[3].0, s[2].0, s[1].0, s[0].0);
    let sh = common_shift(&[sub(b, a), sub(c, a), sub(d, a), sub(x, a), sub(x, b)], 30);
    let shv = |v: [i128; 3]| v.map(|c| c >> sh);
    let (ab, ac, ad) = (shv(sub(b, a)), shv(sub(c, a)), shv(sub(d, a)));
    let vol = dot(cross(ab, ac), ad);
    let out = |e1: [i128; 3], e2: [i128; 3], opp: [i128; 3]| {
        let n = cross(e1, e2);
        if dot(n, opp) > 0 { n.map(|v| -v) } else { n }
    };
    let faces = [
        (0, shv(sub(x, a)), out(ab, ac, ad)),
        (2, shv(sub(x, a)), out(ac, ad, ab)),
        (1, shv(sub(x, a)), out(ad, ab, ac)),
        (
            3,
            shv(sub(x, b)),
            out(shv(sub(c, b)), shv(sub(d, b)), shv(sub(a, b))),
        ),
    ];
    let mut best_d2 = i128::MAX;
    let mut best = None;
    for (drop_i, x_orig, nrm) in faces {
        if vol == 0 || dot(nrm, x_orig) > 0 {
            let mut sub_s = s.clone();
            sub_s.remove(drop_i);
            let q = simplex_closest(&mut sub_s, x);
            let dx = shrink(sub(x, q));
            let d2 = dot(dx, dx);
            if best.is_none() || d2 < best_d2 {
                best_d2 = d2;
                best = Some((sub_s, q));
            }
        }
    }
    if let Some((sub_s, q)) = best {
        *s = sub_s;
        return q;
    }
    x
}

pub fn cast_convex3(
    moving: &Convex3,
    start_pos: Vec3Fx,
    rot: QuatFx,
    delta: Vec3Fx,
    target: &Convex3,
    target_pos: Vec3Fx,
    target_rot: QuatFx,
) -> Option<CastHit3> {
    if let Some(c) = contact_convex3(moving, start_pos, rot, target, target_pos, target_rot) {
        return Some(CastHit3 {
            fraction: Fx::ZERO,
            point: c.point_b,
            normal: c.normal,
        });
    }
    if delta == Vec3Fx::ZERO {
        return None;
    }
    let box_at = |s: &Convex3, p: Vec3Fx, q: QuatFx| {
        s.local_aabb()
            .transformed_bounds(Affine3::from_trs(p, q, Vec3Fx::ONE))
    };
    let swept = box_at(moving, start_pos, rot).union(box_at(moving, start_pos.add_sat(delta), rot));
    if !swept.overlaps(box_at(target, target_pos, target_rot)) {
        return None;
    }
    let sup_cso = |dir: [i128; 3]| -> ([i128; 3], Vec3Fx) {
        let wq = norm_q30(dir).unwrap_or([0, QuatFx::ONE_Q30, 0]);
        let lq = |q: QuatFx, w: [i32; 3]| {
            q.conjugate()
                .rotate(vec3_q30(w))
                .normalize_q30()
                .unwrap_or(w)
        };
        let pb = target_pos.add_sat(target_rot.rotate(target.support_point(lq(target_rot, wq))));
        let pa = start_pos.add_sat(rot.rotate(moving.support_point(lq(rot, wq.map(|c| -c)))));
        (sub(raw(pb), raw(pa)), pb)
    };
    let r = raw(delta);
    let mut lambda = 0i128;
    let mut x = [0i128; 3];
    let mut v = sub(raw(start_pos), raw(target_pos));
    if dot(shrink(v), shrink(v)) == 0 {
        v = r.map(|c| -c);
    }
    let mut simplex: Vec<([i128; 3], Vec3Fx)> = Vec::with_capacity(4);
    let mut normal = Vec3Fx::ZERO;
    let mut hit_pt = target_pos;
    let finish = |lambda: i128, normal: Vec3Fx, hit_pt: Vec3Fx| {
        let mut n = normal;
        if n == Vec3Fx::ZERO {
            n = delta.neg().normalize_or_zero();
            if n == Vec3Fx::ZERO {
                n = Vec3Fx::Y;
            }
        }
        CastHit3 {
            fraction: Fx(lambda as i32),
            point: hit_pt,
            normal: n,
        }
    };
    let vv_ok = |vec: [i128; 3], lim: i128| {
        let s = shrink(vec);
        s == vec && dot(s, s) <= lim
    };
    let mut advances = 0u32;
    let mut face_retry = false;
    for _ in 0..(CAST3_STEP_BUDGET * 4) {
        let (p, pb) = sup_cso(v);
        let vw = dot(shrink(v), shrink(sub(x, p)));
        let prev_vv = if simplex.is_empty() || face_retry {
            i128::MAX
        } else {
            let sv = shrink(v);
            if sv == v { dot(sv, sv) } else { i128::MAX }
        };
        if vw > 0 {
            face_retry = false;
            let vr = dot(shrink(v), shrink(r));
            if vr >= 0 {
                return None;
            }
            advances += 1;
            if advances > CAST3_STEP_BUDGET {
                return None;
            }
            let step = ((dot(v, sub(x, p)) << 16) / (-dot(v, r))).max(1);
            if lambda + step > 65_536 {
                return None;
            }
            lambda += step;
            x = [0, 1, 2].map(|i| (r[i] * lambda) >> 16);
            normal = norm_q30(v).map_or(Vec3Fx::Y, vec3_q30);
            hit_pt = pb;
        }
        if simplex.iter().all(|&(sp, _)| sp != p) {
            if simplex.len() == 4 {
                simplex.remove(0);
            }
            simplex.push((p, pb));
        } else if vw <= 0 {
            return Some(finish(lambda, normal, hit_pt));
        }
        v = sub(x, simplex_closest(&mut simplex, x));
        let vv = if shrink(v) == v { dot(v, v) } else { i128::MAX };
        if vv <= 64 {
            return Some(finish(lambda, normal, hit_pt));
        }
        if vw <= 0 && vv >= prev_vv {
            if !face_retry && simplex.len() == 3 {
                let mut fnrm = xdir(
                    sub(simplex[1].0, simplex[0].0),
                    sub(simplex[2].0, simplex[0].0),
                );
                if dot(fnrm, shrink(sub(x, simplex[0].0))) < 0 {
                    fnrm = fnrm.map(|c| -c);
                }
                if fnrm != [0; 3] {
                    v = fnrm;
                    face_retry = true;
                    continue;
                }
            }
            if advances > 0 && vv <= 4_096 {
                return Some(finish(lambda, normal, hit_pt));
            }
        }
    }
    (vv_ok(v, 256) && normal != Vec3Fx::ZERO).then(|| finish(lambda, normal, hit_pt))
}

pub fn cast_against_trimesh3(
    moving: &Convex3,
    start_pos: Vec3Fx,
    rot: QuatFx,
    delta: Vec3Fx,
    mesh: &TriMesh3,
) -> Option<CastHit3> {
    let box_at = |p: Vec3Fx| {
        moving
            .local_aabb()
            .transformed_bounds(Affine3::from_trs(p, rot, Vec3Fx::ONE))
    };
    let swept = box_at(start_pos).union(box_at(start_pos.add_sat(delta)));
    let mut tris = Vec::new();
    mesh.query_aabb(swept, &mut tris);
    let mut best: Option<CastHit3> = None;
    for ti in tris {
        let (pts, nrm, sh) = mesh.tri(ti);
        let hull = Convex3::Hull {
            points: pts.to_vec(),
        };
        if let Some(mut hit) = cast_convex3(
            moving,
            start_pos,
            rot,
            delta,
            &hull,
            Vec3Fx::ZERO,
            QuatFx::IDENTITY,
        ) {
            let (cl, on_shared) = closest_on_triangle(hit.point, pts, sh);
            let interior = hit.point == cl && !on_shared;
            if (on_shared || interior) && hit.normal.dot_wide(nrm) > 0 {
                hit.normal = nrm;
            }
            if best.is_none_or(|b| hit.fraction < b.fraction) {
                best = Some(hit);
            }
        }
    }
    best
}
