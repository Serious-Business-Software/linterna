use alloc::vec::Vec;
use fixed::{Aabb3, Fx, QuatFx, Sat, Vec3Fx, isqrt_u128};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Convex3 {
    Sphere { radius: Fx },
    Box3 { half_extents: Vec3Fx },
    CapsuleY { half_height: Fx, radius: Fx },
    Hull { points: Vec<Vec3Fx> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Contact3 {
    pub normal: Vec3Fx,
    pub depth: Fx,
    pub point_a: Vec3Fx,
    pub point_b: Vec3Fx,
}

fn unit_q30(d: [i32; 3]) -> [i32; 3] {
    let sq: u128 = d.iter().map(|&v| i128::from(v).unsigned_abs().pow(2)).sum();
    let len = i128::from(isqrt_u128(sq));
    if len == 0 {
        return [0, 1 << 30, 0];
    }
    let half = len / 2;
    d.map(|v| {
        let num = i128::from(v) << 30;
        let q = if num >= 0 {
            (num + half) / len
        } else {
            -((-num + half) / len)
        };
        q as i32
    })
}

fn abs3(v: Vec3Fx) -> [Fx; 3] {
    [v.x.abs(), v.y.abs(), v.z.abs()]
}

fn vec_scale_q30(r: Fx, dir: [i32; 3]) -> Vec3Fx {
    let mut s = Sat::default();
    let sc = |q: i32, sat: &mut Sat| sat.narrow_wide((i128::from(r.0) * i128::from(q)) >> 30);
    Vec3Fx::new(sc(dir[0], &mut s), sc(dir[1], &mut s), sc(dir[2], &mut s))
}

impl Convex3 {
    pub fn support_point(&self, local_dir_q30: [i32; 3]) -> Vec3Fx {
        let [dx, dy, dz] = local_dir_q30;
        match self {
            Self::Sphere { radius } => {
                vec_scale_q30((*radius).max(Fx::ZERO), unit_q30(local_dir_q30))
            }
            Self::Box3 { half_extents: h } => {
                let pick = |v: Fx, d: i32| if d >= 0 { v.abs() } else { v.abs().neg() };
                Vec3Fx::new(pick(h.x, dx), pick(h.y, dy), pick(h.z, dz))
            }
            Self::CapsuleY {
                half_height,
                radius,
            } => {
                let s = vec_scale_q30((*radius).max(Fx::ZERO), unit_q30(local_dir_q30));
                let hh = (*half_height).max(Fx::ZERO);
                Vec3Fx::new(s.x, s.y.add_sat(if dy >= 0 { hh } else { hh.neg() }), s.z)
            }
            Self::Hull { points } => points
                .iter()
                .copied()
                .max_by_key(|p| {
                    i128::from(p.x.0) * i128::from(dx)
                        + i128::from(p.y.0) * i128::from(dy)
                        + i128::from(p.z.0) * i128::from(dz)
                })
                .unwrap_or(Vec3Fx::ZERO),
        }
    }

    pub fn local_aabb(&self) -> Aabb3 {
        let half = match self {
            Self::Sphere { radius } => Vec3Fx::splat((*radius).max(Fx::ZERO)),
            Self::Box3 { half_extents } => {
                let [x, y, z] = abs3(*half_extents);
                Vec3Fx::new(x, y, z)
            }
            Self::CapsuleY {
                half_height,
                radius,
            } => {
                let r = (*radius).max(Fx::ZERO);
                Vec3Fx::new(r, (*half_height).max(Fx::ZERO).add_sat(r), r)
            }
            Self::Hull { points } => return Aabb3::from_points(points).unwrap_or_default(),
        };
        Aabb3::from_center_half_extents(Vec3Fx::ZERO, half)
    }
}

pub fn sphere_vs_sphere(pos_a: Vec3Fx, r_a: Fx, pos_b: Vec3Fx, r_b: Fx) -> Option<Contact3> {
    let sum_r = r_a.max(Fx::ZERO).add_sat(r_b.max(Fx::ZERO));
    if sum_r <= Fx::ZERO {
        return None;
    }
    let delta = pos_a.sub_sat(pos_b);
    let d2 = delta.length_sq_raw();
    let dist_raw = isqrt_u128(d2);
    if dist_raw >= u64::from(sum_r.0 as u32) {
        return None;
    }
    let n = if d2 == 0 {
        Vec3Fx::Y
    } else {
        delta.normalize_or_zero()
    };
    let normal = if n == Vec3Fx::ZERO { Vec3Fx::Y } else { n };
    Some(Contact3 {
        normal,
        depth: sum_r.sub_sat(Fx(dist_raw.min(i32::MAX as u64) as i32)),
        point_a: pos_a.sub_sat(normal.scale_sat(r_a)),
        point_b: pos_b.add_sat(normal.scale_sat(r_b)),
    })
}

pub fn sphere_vs_obb(
    pos_a: Vec3Fx,
    r_a: Fx,
    pos_b: Vec3Fx,
    rot_b: QuatFx,
    half_b: Vec3Fx,
) -> Option<Contact3> {
    if r_a <= Fx::ZERO {
        return None;
    }
    let r = r_a;
    let local = rot_b.conjugate().rotate(pos_a.sub_sat(pos_b));
    let h = [half_b.x.abs(), half_b.y.abs(), half_b.z.abs()];
    let clamped = Vec3Fx::new(
        local.x.clamp(h[0].neg(), h[0]),
        local.y.clamp(h[1].neg(), h[1]),
        local.z.clamp(h[2].neg(), h[2]),
    );
    let diff = local.sub_sat(clamped);
    let d2 = diff.length_sq_raw();
    if d2 > 0 {
        let dist_raw = isqrt_u128(d2);
        if dist_raw >= u64::from(r.0 as u32) {
            return None;
        }
        let n_local = diff.normalize_or_zero();
        let normal = if n_local == Vec3Fx::ZERO {
            Vec3Fx::Y
        } else {
            rot_b.rotate(n_local)
        };
        return Some(Contact3 {
            normal,
            depth: r.sub_sat(Fx(dist_raw.min(i32::MAX as u64) as i32)),
            point_a: pos_a.sub_sat(normal.scale_sat(r)),
            point_b: pos_b.add_sat(rot_b.rotate(clamped)),
        });
    }
    let gaps = [
        h[0].sub_sat(local.x.abs()),
        h[1].sub_sat(local.y.abs()),
        h[2].sub_sat(local.z.abs()),
    ];
    let axis = if gaps[1] <= gaps[0] && gaps[1] <= gaps[2] {
        1
    } else if gaps[0] <= gaps[2] {
        0
    } else {
        2
    };
    let lc = [local.x, local.y, local.z];
    let sign = if lc[axis] >= Fx::ZERO {
        Fx::ONE
    } else {
        Fx::ONE.neg()
    };
    let (mut n_arr, mut surf) = ([Fx::ZERO; 3], lc);
    n_arr[axis] = sign;
    surf[axis] = h[axis].mul(sign);
    let normal = rot_b.rotate(Vec3Fx::new(n_arr[0], n_arr[1], n_arr[2]));
    Some(Contact3 {
        normal,
        depth: r.add_sat(gaps[axis]),
        point_a: pos_a.sub_sat(normal.scale_sat(r)),
        point_b: pos_b.add_sat(rot_b.rotate(Vec3Fx::new(surf[0], surf[1], surf[2]))),
    })
}

pub fn capsule_vs_sphere(
    pos_a: Vec3Fx,
    rot_a: QuatFx,
    hh_a: Fx,
    r_a: Fx,
    pos_b: Vec3Fx,
    r_b: Fx,
) -> Option<Contact3> {
    let hh = hh_a.max(Fx::ZERO);
    let up = rot_a.rotate(Vec3Fx::Y);
    let proj = (pos_b.sub_sat(pos_a).dot_wide(up) >> 16).clamp(-i128::from(hh.0), i128::from(hh.0));
    sphere_vs_sphere(
        pos_a.add_sat(up.scale_sat(Fx(proj as i32))),
        r_a,
        pos_b,
        r_b,
    )
}

pub fn obb_vs_obb_sat(
    pos_a: Vec3Fx,
    rot_a: QuatFx,
    half_a: Vec3Fx,
    pos_b: Vec3Fx,
    rot_b: QuatFx,
    half_b: Vec3Fx,
) -> Option<Contact3> {
    let axes = |r: QuatFx| {
        [
            r.rotate(Vec3Fx::X),
            r.rotate(Vec3Fx::Y),
            r.rotate(Vec3Fx::Z),
        ]
    };
    let (ax_a, ax_b, ha, hb) = (axes(rot_a), axes(rot_b), abs3(half_a), abs3(half_b));
    let delta = pos_a.sub_sat(pos_b);
    let local_d = |r: QuatFx| abs3(r.conjugate().rotate(delta)).map(|f| i128::from(f.0));
    let (da, db) = (local_d(rot_a), local_d(rot_b));
    let mut best: Option<(usize, i128, Vec3Fx)> = None;
    let mut check = |idx: usize, axis: Vec3Fx| -> bool {
        let proj = |ax: [Vec3Fx; 3], h: [Fx; 3]| -> i128 {
            (0..3)
                .map(|i| (i128::from(h[i].0) * (ax[i].dot_wide(axis) >> 16).abs()) >> 16)
                .sum()
        };
        let ov = match idx {
            0..3 => i128::from(ha[idx].0) + proj(ax_b, hb) - da[idx],
            3..6 => proj(ax_a, ha) + i128::from(hb[idx - 3].0) - db[idx - 3],
            _ => proj(ax_a, ha) + proj(ax_b, hb) - (delta.dot_wide(axis) >> 16).abs(),
        };
        if ov <= 0 {
            return false;
        }
        let better = best.is_none_or(|(bi, bo, _)| {
            if bi < 6 && idx >= 6 {
                ov + 64 < bo
            } else if bi >= 6 && idx < 6 {
                ov <= bo + 64
            } else {
                ov < bo
            }
        });
        if better {
            best = Some((idx, ov, axis));
        }
        true
    };
    for (idx, &a) in ax_a.iter().chain(&ax_b).enumerate() {
        if !check(idx, a) {
            return None;
        }
    }
    for (i, &a) in ax_a.iter().enumerate() {
        for (j, &b) in ax_b.iter().enumerate() {
            let c = a.cross(b);
            if c.length_sq_raw() > (1u128 << 12) && !check(6 + i * 3 + j, c.normalize_or_zero()) {
                return None;
            }
        }
    }
    let (_, ov, mut normal) = best?;
    if delta.dot_wide(normal) < 0 {
        normal = normal.neg();
    }
    let sup = |pos: Vec3Fx, rot: QuatFx, half: Vec3Fx, dir: Vec3Fx| {
        let q = rot
            .conjugate()
            .rotate(dir)
            .normalize_q30()
            .unwrap_or([0, QuatFx::ONE_Q30, 0]);
        pos.add_sat(rot.rotate(Convex3::Box3 { half_extents: half }.support_point(q)))
    };
    Some(Contact3 {
        normal,
        depth: Fx(ov.min(i128::from(i32::MAX)) as i32),
        point_a: sup(pos_a, rot_a, half_a, normal.neg()),
        point_b: sup(pos_b, rot_b, half_b, normal),
    })
}
