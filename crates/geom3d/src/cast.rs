use crate::bvh::TriMesh3;
use crate::gjk::{cross, dot, norm_q30, raw, shrink, sub, vec3_q30};
use crate::gjk_epa::contact_convex3;
use crate::shapes::Convex3;
use crate::tri::closest_on_triangle;
use alloc::vec::Vec;
use fixed::{Affine3, Fx, QuatFx, Vec3Fx};

pub const CAST3_STEP_BUDGET: u32 = 32;

const SUB_BITS: u32 = 6;
const LAMBDA_BITS: u32 = 16 + SUB_BITS;
const LAMBDA_ONE: i128 = 1i128 << LAMBDA_BITS;
const VV_HIT: i128 = 64i128 << (SUB_BITS * 2);
const VV_END: i128 = 256i128 << (SUB_BITS * 2);
const VV_STALL: i128 = 4_096i128 << (SUB_BITS * 2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastHit3 {
    pub fraction: Fx,
    pub point: Vec3Fx,
    pub normal: Vec3Fx,
}

#[derive(Clone, Copy)]
struct Simplex {
    pts: [([i128; 3], Vec3Fx); 4],
    len: usize,
}

impl Simplex {
    fn contains(&self, p: [i128; 3]) -> bool {
        self.pts[..self.len].iter().any(|&(sp, _)| sp == p)
    }

    fn push(&mut self, item: ([i128; 3], Vec3Fx)) {
        if self.len == 4 {
            self.remove(0);
        }
        self.pts[self.len] = item;
        self.len += 1;
    }

    fn remove(&mut self, mut i: usize) {
        while i + 1 < self.len {
            self.pts[i] = self.pts[i + 1];
            i += 1;
        }
        self.len -= 1;
    }

    fn keep_one(&mut self, idx: usize) {
        self.pts[0] = self.pts[idx];
        self.len = 1;
    }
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

fn best_sub_simplex(s: &mut Simplex, x: [i128; 3], drops: &[usize]) -> ([i128; 3], [i128; 3]) {
    let mut best_d2 = i128::MAX;
    let mut best = None;
    for &drop_i in drops {
        let mut sub_s = *s;
        sub_s.remove(drop_i);
        let (q, dir) = simplex_closest(&mut sub_s, x);
        let dx = shrink(sub(x, q));
        let d2 = dot(dx, dx);
        if best.is_none() || d2 < best_d2 {
            best_d2 = d2;
            best = Some((sub_s, q, dir));
        }
    }
    if let Some((sub_s, q, dir)) = best {
        *s = sub_s;
        (q, dir)
    } else {
        (x, [0; 3])
    }
}

/// Closest point on `s` to `x`, with an unrounded outward normal from the kept feature toward `x`.
fn simplex_closest(s: &mut Simplex, x: [i128; 3]) -> ([i128; 3], [i128; 3]) {
    if s.len == 1 {
        let a = s.pts[0].0;
        return (a, sub(x, a));
    }
    if s.len == 2 {
        let (a, b) = (s.pts[1].0, s.pts[0].0);
        let (ab, ax) = (sub(b, a), sub(x, a));
        let dd = dot(ab, ab);
        let t = dot(ax, ab);
        if dd <= 0 || t <= 0 {
            s.remove(0);
            return (a, ax);
        }
        if t >= dd {
            s.remove(1);
            return (b, sub(x, b));
        }
        let q = [0, 1, 2].map(|i| a[i] + ab[i] * t / dd);
        let c = cross(ax, ab);
        return if c == [0; 3] {
            (x, [0; 3])
        } else {
            (q, cross(ab, shrink(c)))
        };
    }
    if s.len == 3 {
        let (a, b, c) = (s.pts[2].0, s.pts[1].0, s.pts[0].0);
        let (ab_raw, ac_raw) = (sub(b, a), sub(c, a));
        let (ap_raw, bp_raw, cp_raw) = (sub(x, a), sub(x, b), sub(x, c));
        let sh = common_shift(&[ab_raw, ac_raw, ap_raw, bp_raw, cp_raw], 28);
        let (ab, ac) = (ab_raw.map(|v| v >> sh), ac_raw.map(|v| v >> sh));
        let (ap, bp, cp) = (
            ap_raw.map(|v| v >> sh),
            bp_raw.map(|v| v >> sh),
            cp_raw.map(|v| v >> sh),
        );
        let (d1, d2) = (dot(ab, ap), dot(ac, ap));
        if d1 <= 0 && d2 <= 0 {
            s.keep_one(2);
            return (a, ap_raw);
        }
        let (d3, d4) = (dot(ab, bp), dot(ac, bp));
        if d3 >= 0 && d4 <= d3 {
            s.keep_one(1);
            return (b, bp_raw);
        }
        let vc = d1 * d4 - d3 * d2;
        // Beside a very wide shape two shifted corners can be equal; the two-point branch resolves the edge in full coordinates without dividing by zero.
        if vc <= 0 && d1 >= 0 && d3 <= 0 {
            s.remove(usize::from(d1 == d3));
            return simplex_closest(s, x);
        }
        let (d5, d6) = (dot(ab, cp), dot(ac, cp));
        if d6 >= 0 && d5 <= d6 {
            s.keep_one(0);
            return (c, cp_raw);
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0 && d2 >= 0 && d6 <= 0 {
            s.remove(usize::from(d2 != d6));
            return simplex_closest(s, x);
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0 && (d4 - d3) >= 0 && (d5 - d6) >= 0 {
            s.remove(if (d4 - d3) + d5 - d6 == 0 { 0 } else { 2 });
            return simplex_closest(s, x);
        }
        let n = cross(ab_raw, ac_raw);
        let den = va + vb + vc;
        let w_sh = common_shift(&[[vb, vc, den]], 83);
        let (vbs, vcs, dens) = (vb >> w_sh, vc >> w_sh, den >> w_sh);
        if n == [0; 3] || dens <= 0 {
            return best_sub_simplex(s, x, &[0, 1, 2]);
        }
        let q = [0, 1, 2].map(|i| a[i] + (ab_raw[i] * vbs + ac_raw[i] * vcs) / dens);
        let side = dot(n, ap_raw);
        let dir = match side.cmp(&0) {
            core::cmp::Ordering::Greater => n,
            core::cmp::Ordering::Less => n.map(|v| -v),
            core::cmp::Ordering::Equal => [0; 3],
        };
        return (q, dir);
    }
    let (a, b, c, d) = (s.pts[3].0, s.pts[2].0, s.pts[1].0, s.pts[0].0);
    let (ab, ac, ad) = (sub(b, a), sub(c, a), sub(d, a));
    let vol = dot(cross(ab, ac), ad);
    let out = |e1: [i128; 3], e2: [i128; 3], opp: [i128; 3]| {
        let n = cross(e1, e2);
        if dot(n, opp) > 0 { n.map(|v| -v) } else { n }
    };
    let faces = [
        (0, sub(x, a), out(ab, ac, ad)),
        (2, sub(x, a), out(ac, ad, ab)),
        (1, sub(x, a), out(ad, ab, ac)),
        (3, sub(x, b), out(sub(c, b), sub(d, b), sub(a, b))),
    ];
    let (mut drops, mut count) = ([0usize; 4], 0);
    for (drop_i, x_orig, nrm) in faces {
        if vol == 0 || dot(nrm, x_orig) > 0 {
            drops[count] = drop_i;
            count += 1;
        }
    }
    if count > 0 {
        return best_sub_simplex(s, x, &drops[..count]);
    }
    (x, [0; 3])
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
    if matches!(moving, Convex3::Hull { points } if points.is_empty())
        || matches!(target, Convex3::Hull { points } if points.is_empty())
    {
        return None;
    }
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
        let world_pt = |shape: &Convex3, pos: Vec3Fx, q: QuatFx, w: [i32; 3]| {
            if q == QuatFx::IDENTITY {
                pos.add_sat(shape.support_point(w))
            } else {
                let lv = q
                    .conjugate()
                    .rotate(Vec3Fx::new(Fx(w[0]), Fx(w[1]), Fx(w[2])));
                pos.add_sat(q.rotate(shape.support_point([lv.x.0, lv.y.0, lv.z.0])))
            }
        };
        let pb = world_pt(target, target_pos, target_rot, wq);
        let pa = world_pt(moving, start_pos, rot, wq.map(|c| -c));
        (sub(raw(pb), raw(pa)).map(|c| c << SUB_BITS), pb)
    };
    let r = raw(delta);
    let r_sub = r.map(|c| c << SUB_BITS);
    let mut lambda = 0i128;
    let mut x = [0i128; 3];
    let mut v = sub(raw(start_pos), raw(target_pos));
    if v == [0; 3] {
        v = r.map(|c| -c);
    }
    let mut err = v.map(|c| c << SUB_BITS);
    let mut simplex = Simplex {
        pts: [([0; 3], Vec3Fx::ZERO); 4],
        len: 0,
    };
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
            fraction: Fx((lambda >> SUB_BITS) as i32),
            point: hit_pt,
            normal: n,
        }
    };
    let vv_ok = |vec: [i128; 3], lim: i128| {
        let s = shrink(vec);
        s == vec && dot(s, s) <= lim
    };
    let mut advances = 0u32;
    for _ in 0..(CAST3_STEP_BUDGET * 4) {
        let (p, pb) = sup_cso(v);
        let vw = dot(v, sub(x, p));
        let prev_vv = if simplex.len == 0 {
            i128::MAX
        } else {
            let sv = shrink(err);
            if sv == err { dot(sv, sv) } else { i128::MAX }
        };
        if vw > 0 {
            let vr = dot(v, r_sub);
            if vr >= 0 {
                return None;
            }
            advances += 1;
            if advances > CAST3_STEP_BUDGET {
                return None;
            }
            let sh = common_shift(&[[vw, 0, 0]], 125 - LAMBDA_BITS);
            let den = (-vr) >> sh;
            if den <= 0 {
                return None;
            }
            let step = (((vw >> sh) << LAMBDA_BITS) / den).max(1);
            if lambda + step > LAMBDA_ONE {
                return None;
            }
            lambda += step;
            x = [0, 1, 2].map(|i| (r[i] * lambda) >> 16);
            normal = norm_q30(v).map_or(Vec3Fx::Y, vec3_q30);
            hit_pt = pb;
        }
        if !simplex.contains(p) {
            simplex.push((p, pb));
        } else if vw <= 0 {
            return Some(finish(lambda, normal, hit_pt));
        }
        let (q, next_dir) = simplex_closest(&mut simplex, x);
        err = sub(x, q);
        v = next_dir;
        let vv = if shrink(err) == err {
            dot(err, err)
        } else {
            i128::MAX
        };
        if v == [0; 3] || (advances > 0 && vv <= VV_HIT) {
            return Some(finish(lambda, normal, hit_pt));
        }
        if vw <= 0 && vv >= prev_vv && advances > 0 && vv <= VV_STALL {
            return Some(finish(lambda, normal, hit_pt));
        }
    }
    (vv_ok(err, VV_END) && normal != Vec3Fx::ZERO).then(|| finish(lambda, normal, hit_pt))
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
