use crate::shapes::{
    Contact3, Convex3, capsule_vs_sphere, obb_vs_obb_sat, sphere_vs_obb, sphere_vs_sphere,
};
use alloc::vec::Vec;
use fixed::{Fx, QuatFx, Vec3Fx, isqrt_u128};

pub const GJK_MAX_ITERS: usize = 32;

#[derive(Clone, Copy)]
pub(crate) struct Sup {
    pub v: Vec3Fx,
    pub a: Vec3Fx,
    pub b: Vec3Fx,
}

pub(crate) fn raw(v: Vec3Fx) -> [i128; 3] {
    [i128::from(v.x.0), i128::from(v.y.0), i128::from(v.z.0)]
}

pub(crate) fn sub(a: [i128; 3], b: [i128; 3]) -> [i128; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn dot(a: [i128; 3], b: [i128; 3]) -> i128 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross(a: [i128; 3], b: [i128; 3]) -> [i128; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(crate) fn shrink(v: [i128; 3]) -> [i128; 3] {
    let peak = v.iter().map(|c| c.unsigned_abs()).max().unwrap_or(0);
    if peak <= (1u128 << 30) {
        v
    } else {
        let sh = 127 - peak.leading_zeros() - 30;
        v.map(|c| c >> sh)
    }
}

pub(crate) fn xdir(a: [i128; 3], b: [i128; 3]) -> [i128; 3] {
    shrink(cross(shrink(a), shrink(b)))
}

pub(crate) fn norm_q30(mut d: [i128; 3]) -> Option<[i32; 3]> {
    let peak = d.iter().map(|c| c.unsigned_abs()).max().unwrap_or(0);
    if peak == 0 {
        return None;
    }
    let top = 127 - peak.leading_zeros();
    if top > 58 {
        d = d.map(|c| c >> (top - 58));
    } else if top < 58 {
        d = d.map(|c| c << (58 - top));
    }
    let len = i128::from(isqrt_u128(d.iter().map(|c| c.unsigned_abs().pow(2)).sum()));
    (len > 0).then(|| {
        let half = len / 2;
        d.map(|c| {
            let n = c << 30;
            (if n >= 0 {
                (n + half) / len
            } else {
                -((-n + half) / len)
            }) as i32
        })
    })
}

pub(crate) fn vec3_q30(q: [i32; 3]) -> Vec3Fx {
    Vec3Fx::new(Fx(q[0] >> 14), Fx(q[1] >> 14), Fx(q[2] >> 14))
}

fn perp_dir(v: [i128; 3]) -> [i128; 3] {
    let c = xdir(v, [1 << 16, 0, 0]);
    if dot(c, c) > 0 {
        c
    } else {
        xdir(v, [0, 0, 1 << 16])
    }
}

fn handle_simplex(s: &mut Vec<Sup>, d: &mut [i128; 3]) -> bool {
    let n = s.len();
    let a = raw(s[n - 1].v);
    let ao = shrink(a.map(|c| -c));
    if n == 2 {
        let ab = shrink(sub(raw(s[0].v), a));
        if dot(ab, ao) > 0 {
            let c = xdir(ab, ao);
            *d = if dot(c, c) > 0 {
                xdir(c, ab)
            } else {
                perp_dir(ab)
            };
        } else {
            s.swap_remove(0);
            *d = ao;
        }
        return false;
    }
    if n == 3 {
        let (ab, ac) = (shrink(sub(raw(s[1].v), a)), shrink(sub(raw(s[0].v), a)));
        let abc = xdir(ab, ac);
        if dot(xdir(abc, ac), ao) > 0 {
            if dot(ac, ao) > 0 {
                s.swap_remove(1);
                let cr = xdir(ac, ao);
                *d = if dot(cr, cr) > 0 {
                    xdir(cr, ac)
                } else {
                    perp_dir(ac)
                };
            } else {
                s.remove(0);
                return handle_simplex(s, d);
            }
        } else if dot(xdir(ab, abc), ao) > 0 {
            s.remove(0);
            return handle_simplex(s, d);
        } else {
            let side = dot(abc, ao);
            if side > 0 {
                *d = abc;
            } else if side < 0 {
                s.swap(0, 1);
                *d = abc.map(|x| -x);
            } else {
                *d = if dot(abc, abc) > 0 { abc } else { perp_dir(ab) };
            }
        }
        return false;
    }
    let (ab, ac, ad) = (
        shrink(sub(raw(s[2].v), a)),
        shrink(sub(raw(s[1].v), a)),
        shrink(sub(raw(s[0].v), a)),
    );
    let orient = |e1: [i128; 3], e2: [i128; 3], opp: [i128; 3]| {
        let nrm = xdir(e1, e2);
        if dot(nrm, opp) > 0 {
            nrm.map(|x| -x)
        } else {
            nrm
        }
    };
    for (drop_i, nrm) in [
        (0, orient(ab, ac, ad)),
        (2, orient(ac, ad, ab)),
        (1, orient(ad, ab, ac)),
    ] {
        if dot(nrm, ao) > 0 {
            s.remove(drop_i);
            *d = nrm;
            return false;
        }
    }
    true
}

pub(crate) fn support_pair(
    a: &Convex3,
    pos_a: Vec3Fx,
    rot_a: QuatFx,
    b: &Convex3,
    pos_b: Vec3Fx,
    rot_b: QuatFx,
    dir: [i128; 3],
) -> Sup {
    let wq = norm_q30(dir).unwrap_or([0, QuatFx::ONE_Q30, 0]);
    let lq = |r: QuatFx, q: [i32; 3]| {
        r.conjugate()
            .rotate(vec3_q30(q))
            .normalize_q30()
            .unwrap_or(q)
    };
    let pa = pos_a.add_sat(rot_a.rotate(a.support_point(lq(rot_a, wq))));
    let pb = pos_b.add_sat(rot_b.rotate(b.support_point(lq(rot_b, wq.map(|c| -c)))));
    Sup {
        v: pa.sub_sat(pb),
        a: pa,
        b: pb,
    }
}

pub(crate) fn gjk_simplex(
    a: &Convex3,
    pos_a: Vec3Fx,
    rot_a: QuatFx,
    b: &Convex3,
    pos_b: Vec3Fx,
    rot_b: QuatFx,
) -> Option<Vec<Sup>> {
    let delta = shrink(sub(raw(pos_a), raw(pos_b)));
    let mut d = if dot(delta, delta) > 0 {
        delta
    } else {
        [0, 1 << 16, 0]
    };
    let mut s = Vec::with_capacity(4);
    s.push(support_pair(a, pos_a, rot_a, b, pos_b, rot_b, d));
    d = shrink(raw(s[0].v).map(|c| -c));
    if dot(d, d) == 0 {
        d = [0, 1 << 16, 0];
    }
    for _ in 0..GJK_MAX_ITERS {
        let p = support_pair(a, pos_a, rot_a, b, pos_b, rot_b, d);
        let pd = dot(raw(p.v), d);
        if pd < 0 {
            return None;
        }
        if s.iter().any(|q| q.v == p.v) {
            return (pd == 0).then_some(s);
        }
        s.push(p);
        if handle_simplex(&mut s, &mut d) || dot(d, d) == 0 {
            return Some(s);
        }
    }
    None
}

pub(crate) fn analytic_fast(
    a: &Convex3,
    pos_a: Vec3Fx,
    rot_a: QuatFx,
    b: &Convex3,
    pos_b: Vec3Fx,
    rot_b: QuatFx,
) -> Option<Option<Contact3>> {
    let flip = |c: Contact3| Contact3 {
        normal: c.normal.neg(),
        depth: c.depth,
        point_a: c.point_b,
        point_b: c.point_a,
    };
    Some(match (a, b) {
        (Convex3::Hull { points }, _) | (_, Convex3::Hull { points }) if points.is_empty() => None,
        (Convex3::Sphere { radius: ra }, Convex3::Sphere { radius: rb }) => {
            sphere_vs_sphere(pos_a, *ra, pos_b, *rb)
        }
        (Convex3::Sphere { radius: ra }, Convex3::Box3 { half_extents: hb }) => {
            sphere_vs_obb(pos_a, *ra, pos_b, rot_b, *hb)
        }
        (Convex3::Box3 { half_extents: ha }, Convex3::Sphere { radius: rb }) => {
            sphere_vs_obb(pos_b, *rb, pos_a, rot_a, *ha).map(flip)
        }
        (
            Convex3::CapsuleY {
                half_height,
                radius,
            },
            Convex3::Sphere { radius: rb },
        ) => capsule_vs_sphere(pos_a, rot_a, *half_height, *radius, pos_b, *rb),
        (
            Convex3::Sphere { radius: ra },
            Convex3::CapsuleY {
                half_height,
                radius,
            },
        ) => capsule_vs_sphere(pos_b, rot_b, *half_height, *radius, pos_a, *ra).map(flip),
        (Convex3::Box3 { half_extents: ha }, Convex3::Box3 { half_extents: hb }) => {
            obb_vs_obb_sat(pos_a, rot_a, *ha, pos_b, rot_b, *hb)
        }
        _ => return None,
    })
}

pub fn intersects_convex3(
    a: &Convex3,
    pos_a: Vec3Fx,
    rot_a: QuatFx,
    b: &Convex3,
    pos_b: Vec3Fx,
    rot_b: QuatFx,
) -> bool {
    if let Some(hit) = analytic_fast(a, pos_a, rot_a, b, pos_b, rot_b) {
        return hit.is_some();
    }
    gjk_simplex(a, pos_a, rot_a, b, pos_b, rot_b).is_some()
}
