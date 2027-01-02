//! 3D spatial primitives (`Aabb3`, `Ray3`, `RayHit3`, `Plane3`, `Frustum3`).

use crate::affine3::Affine3;
use crate::angle::Angle;
use crate::fx::Fx;
use crate::quat::QuatFx;
use crate::sat::Sat;
use crate::sqrt::isqrt_u128;
use crate::vec3::Vec3Fx;

/// Axis-aligned bounding box in `Fx`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Aabb3 {
    pub min: Vec3Fx,
    pub max: Vec3Fx,
}

fn to_arr(v: Vec3Fx) -> [i32; 3] {
    [v.x.0, v.y.0, v.z.0]
}

fn from_arr(a: [i32; 3]) -> Vec3Fx {
    Vec3Fx::new(Fx(a[0]), Fx(a[1]), Fx(a[2]))
}

fn zip_fx(a: Vec3Fx, b: Vec3Fx, f: impl Fn(i32, i32) -> i32) -> Vec3Fx {
    let [a, b] = [a, b].map(to_arr);
    from_arr([f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])])
}

impl Aabb3 {
    pub fn from_points(points: &[Vec3Fx]) -> Option<Aabb3> {
        let (&first, rest) = points.split_first()?;
        let (mut min, mut max) = (first, first);
        for &p in rest {
            (min, max) = (zip_fx(min, p, i32::min), zip_fx(max, p, i32::max));
        }
        Some(Aabb3 { min, max })
    }

    pub fn from_center_half_extents(center: Vec3Fx, half: Vec3Fx) -> Aabb3 {
        let min = center.sub_sat(half);
        let max = center.add_sat(half);
        Aabb3 { min, max }
    }

    pub fn center(self) -> Vec3Fx {
        zip_fx(self.min, self.max, |a, b| {
            ((a as i64 + b as i64) >> 1) as i32
        })
    }

    pub fn half_extents(self) -> Vec3Fx {
        zip_fx(self.min, self.max, |a, b| {
            ((b as i64 - a as i64) >> 1) as i32
        })
    }

    pub fn contains(self, p: Vec3Fx) -> bool {
        let [lo, hi, p] = [self.min, self.max, p].map(to_arr);
        (0..3).all(|i| lo[i] <= p[i] && p[i] <= hi[i])
    }

    pub fn overlaps(self, other: Aabb3) -> bool {
        let [a_lo, a_hi, b_lo, b_hi] = [self.min, self.max, other.min, other.max].map(to_arr);
        (0..3).all(|i| a_lo[i] <= b_hi[i] && b_lo[i] <= a_hi[i])
    }

    /// Signed gap from `support.max[axis]` to `self.min[axis]` (positive when separated).
    pub fn signed_clearance(self, support: Aabb3, axis: usize) -> Fx {
        if axis >= 3 {
            return Fx::ZERO;
        }
        let gap = i64::from(to_arr(self.min)[axis]) - i64::from(to_arr(support.max)[axis]);
        Sat::default().narrow(gap)
    }

    pub fn union(self, other: Aabb3) -> Aabb3 {
        let min = zip_fx(self.min, other.min, i32::min);
        let max = zip_fx(self.max, other.max, i32::max);
        Aabb3 { min, max }
    }

    pub fn transformed_bounds(self, xf: Affine3) -> Aabb3 {
        let [min_a, max_a] = [self.min, self.max].map(|v| to_arr(v).map(i128::from));
        let (cols, tr) = (xf.cols.map(to_arr), to_arr(xf.translation));
        let (mut sat, mut out_min, mut out_max) = (Sat::default(), [0; 3], [0; 3]);
        for r in 0..3 {
            let (mut lo, mut hi) = (0i128, 0i128);
            for j in 0..3 {
                let c = i128::from(cols[j][r]);
                let (p0, p1) = (c * min_a[j], c * max_a[j]);
                (lo, hi) = (lo + p0.min(p1), hi + p0.max(p1));
            }
            out_min[r] = sat.narrow_wide((lo >> 16) + i128::from(tr[r])).0;
            out_max[r] = sat.narrow_wide((hi >> 16) + i128::from(tr[r])).0;
        }
        let min = from_arr(out_min);
        let max = from_arr(out_max);
        Aabb3 { min, max }
    }
}

/// A 3D ray with Q2.30 unit direction and `Fx` maximum distance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ray3 {
    pub origin: Vec3Fx,
    pub dir_q30: [i32; 3],
    pub max_dist: Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RayHit3 {
    pub toi: Fx,
    pub point: Vec3Fx,
    pub normal: Vec3Fx,
}

fn axis_normal(axis: usize, sign: i32) -> Vec3Fx {
    let mut n = [0; 3];
    n[axis] = if sign < 0 { -Fx::ONE.0 } else { Fx::ONE.0 };
    from_arr(n)
}

fn round_div_sym(num: i128, den: i128) -> i128 {
    (num + num.signum() * (den / 2)) / den
}

struct BoxEntry {
    distance: Fx,
    face: Option<(usize, i32)>,
}

impl Ray3 {
    pub fn new(origin: Vec3Fx, dir: Vec3Fx, max_dist: Fx) -> Option<Ray3> {
        (max_dist.0 >= 0)
            .then(|| dir.normalize_q30())
            .flatten()
            .map(|dir_q30| Ray3 {
                origin,
                dir_q30,
                max_dist,
            })
    }

    /// Entry distance for spatial pruning, with the same rounding as
    /// `intersect_aabb`. Starts inside the box return zero.
    pub fn aabb_entry(self, box3: Aabb3) -> Option<Fx> {
        self.box_entry(box3).map(|entry| entry.distance)
    }

    #[inline]
    fn box_entry(self, box3: Aabb3) -> Option<BoxEntry> {
        let [orig, bmin, bmax] = [self.origin, box3.min, box3.max].map(to_arr);
        // Compare unscaled slab ratios. The largest absolute cross product
        // is (2^32 - 1) * 2^31, which fits i64 even for direction i32::MIN.
        // Apply the common Q30 factor only to the winning entry distance.
        let (mut enter, mut exit) = ((0i64, 1i64), (i64::from(self.max_dist.0), 1i64 << 30));
        let mut hit_face: Option<(usize, i32)> = None;
        for i in 0..3 {
            let d = i64::from(self.dir_q30[i]);
            let [o, lo, hi] = [orig[i], bmin[i], bmax[i]].map(i64::from);
            if d == 0 {
                if o < lo || o > hi {
                    return None;
                }
                continue;
            }
            let (t0, t1, sign) = if d > 0 {
                ((lo - o, d), (hi - o, d), -1)
            } else {
                ((o - hi, -d), (o - lo, -d), 1)
            };
            if t0.0 * enter.1 > enter.0 * t0.1 {
                (enter, hit_face) = (t0, Some((i, sign)));
            }
            if t1.0 * exit.1 < exit.0 * t1.1 {
                exit = t1;
            }
            if enter.0 * exit.1 > exit.0 * enter.1 {
                return None;
            }
        }
        let toi_raw = ((enter.0 << 30) + enter.1 / 2) / enter.1;
        Some(BoxEntry {
            distance: Fx(toi_raw as i32),
            face: hit_face,
        })
    }

    pub fn intersect_aabb(self, box3: Aabb3) -> Option<RayHit3> {
        let BoxEntry {
            distance: toi,
            face: hit_face,
        } = self.box_entry(box3)?;
        let toi_raw = i64::from(toi.0);
        let orig = to_arr(self.origin);
        let mut sat = Sat::default();
        let pt = [0, 1, 2].map(|i| {
            // Both factors are i32. Round half away from zero as before.
            let product = i64::from(self.dir_q30[i]) * toi_raw;
            let step = (product + product.signum() * (1 << 29)) / (1 << 30);
            sat.narrow(i64::from(orig[i]) + step).0
        });
        let (ax, sg) = hit_face.unwrap_or_else(|| {
            let d = self.dir_q30.map(i32::unsigned_abs);
            let ax = usize::from(d[1] > d[0]).max(usize::from(d[2] > d[0] && d[2] > d[1]) * 2);
            (ax, if self.dir_q30[ax] >= 0 { -1 } else { 1 })
        });
        let (point, normal) = (from_arr(pt), axis_normal(ax, sg));
        Some(RayHit3 { toi, point, normal })
    }
}

/// Plane with Q2.30 unit inward normal (`n . p + dist >= 0` is inside).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Plane3 {
    pub normal_q30: [i32; 3],
    pub dist: Fx,
}

impl Plane3 {
    pub fn signed_distance(self, p: Vec3Fx) -> Fx {
        let (n, v) = (self.normal_q30, to_arr(p));
        let dot =
            n[0] as i128 * v[0] as i128 + n[1] as i128 * v[1] as i128 + n[2] as i128 * v[2] as i128;
        Sat::default().narrow_wide(round_div_sym(dot, 1i128 << 30) + i128::from(self.dist.0))
    }
}

fn norm3_q30(mut v: [i128; 3]) -> [i32; 3] {
    let peak = v.into_iter().map(i128::unsigned_abs).max().unwrap_or(0);
    if peak == 0 {
        return [0, 0, -(1 << 30)];
    }
    let top = 127 - peak.leading_zeros();
    v = if top < 59 {
        v.map(|c| c << (59 - top))
    } else {
        v.map(|c| c >> (top - 59))
    };
    let sq: u128 =
        v[0].unsigned_abs().pow(2) + v[1].unsigned_abs().pow(2) + v[2].unsigned_abs().pow(2);
    let len = i128::from(isqrt_u128(sq));
    v.map(|c| round_div_sym(c << 30, len) as i32)
}

fn rotate_q30(q: QuatFx, v: [i32; 3]) -> [i32; 3] {
    let [qx, qy, qz, qw] = q.components_q30().map(i128::from);
    let [vx, vy, vz] = v.map(i128::from);
    let (tx, ty, tz) = (
        2 * (qy * vz - qz * vy),
        2 * (qz * vx - qx * vz),
        2 * (qx * vy - qy * vx),
    );
    let (cx, cy, cz) = (qy * tz - qz * ty, qz * tx - qx * tz, qx * ty - qy * tx);
    [
        round_div_sym((vx << 60) + qw * tx + cx, 1i128 << 60) as i32,
        round_div_sym((vy << 60) + qw * ty + cy, 1i128 << 60) as i32,
        round_div_sym((vz << 60) + qw * tz + cz, 1i128 << 60) as i32,
    ]
}

/// Six inward-pointing camera-relative frustum planes (`[near, far, left, right, bottom, top]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Frustum3 {
    pub planes: [Plane3; 6],
}

fn build_frustum(q: QuatFx, specs: [([i32; 3], Fx); 6]) -> Frustum3 {
    Frustum3 {
        planes: specs.map(|(n, dist)| Plane3 {
            normal_q30: rotate_q30(q, n),
            dist,
        }),
    }
}

impl Frustum3 {
    pub fn from_perspective(q: QuatFx, fov_y: Angle, aspect: Fx, near: Fx, far: Fx) -> Frustum3 {
        let (s, c) = Angle(fov_y.0 >> 1).sin_cos();
        let (s, c, asp) = (
            s.0.max(1) as i128,
            c.0.max(1) as i128,
            aspect.0.max(1) as i128,
        );
        let lr = norm3_q30([c << 16, 0, -(asp * s)]);
        let bt = norm3_q30([0, c << 16, -(s << 16)]);
        let unit = 1 << 30;
        build_frustum(
            q,
            [
                ([0, 0, -unit], -near),
                ([0, 0, unit], far),
                (lr, Fx::ZERO),
                ([-lr[0], lr[1], lr[2]], Fx::ZERO),
                (bt, Fx::ZERO),
                ([bt[0], -bt[1], bt[2]], Fx::ZERO),
            ],
        )
    }

    pub fn from_orthographic(q: QuatFx, half_w: Fx, half_h: Fx, near: Fx, far: Fx) -> Frustum3 {
        let u = 1 << 30;
        build_frustum(
            q,
            [
                ([0, 0, -u], -near),
                ([0, 0, u], far),
                ([u, 0, 0], half_w),
                ([-u, 0, 0], half_w),
                ([0, u, 0], half_h),
                ([0, -u, 0], half_h),
            ],
        )
    }

    pub fn intersects_aabb(self, camera_rel_box: Aabb3) -> bool {
        let [lo, hi] = [camera_rel_box.min, camera_rel_box.max].map(to_arr);
        self.planes.into_iter().all(|p| {
            let pv = from_arr([0, 1, 2].map(|i| if p.normal_q30[i] >= 0 { hi[i] } else { lo[i] }));
            p.signed_distance(pv).0 >= 0
        })
    }
}

#[test]
fn extreme_slabs_match_wide_ratios() {
    for (origin, dir, near, far) in [
        (i32::MIN, i32::MAX, -10, i32::MAX),
        (i32::MAX, i32::MIN, i32::MIN, 0),
        (i32::MIN, 1, i32::MAX, i32::MAX),
        (-1, 1 << 30, 0, 1),
        (i32::MAX, i32::MIN, i32::MIN, i32::MIN),
        (1, -(1 << 30), -1, 0),
    ] {
        let v = |x| Vec3Fx::new(Fx(x), Fx::ZERO, Fx::ZERO);
        let ray = Ray3 {
            origin: v(origin),
            dir_q30: [dir, 0, 0],
            max_dist: Fx(i32::MAX),
        };
        let bounds = Aabb3 {
            min: v(near),
            max: v(far),
        };
        let face = if dir > 0 { near } else { far };
        let numerator = (i128::from(face) - i128::from(origin)).abs() << 30;
        let denominator = i128::from(dir).abs();
        let expected = (numerator <= i128::from(i32::MAX) * denominator)
            .then(|| Fx(round_div_sym(numerator, denominator) as i32));
        assert_eq!(ray.aabb_entry(bounds), expected);
        if let Some(hit) = ray.intersect_aabb(bounds) {
            let step = round_div_sym(i128::from(dir) * i128::from(hit.toi.0), 1 << 30);
            assert_eq!(
                hit.point.x,
                Sat::default().narrow_wide(i128::from(origin) + step)
            );
        }
    }
}
