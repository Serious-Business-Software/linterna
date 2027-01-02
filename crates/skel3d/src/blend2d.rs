//! 2D blend spaces using exact integer Delaunay triangulation and barycentric weights.

use crate::anim::Pose3dEval;
use crate::blend::{BlendSample3d, fx_serde, round_div_i128, sample_weighted_clips};
use crate::data::{Clip3dId, Skel3dError, SkeletonData3d};
use fixed::{Angle, Fx, Vec2Fx};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A clip placed in a 2D blend space (`x` = strafe right, `y` = forward speed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlendPoint2d {
    pub clip: Clip3dId,
    #[serde(with = "vec2_serde")]
    pub pos: Vec2Fx,
    #[serde(with = "fx_serde")]
    pub speed: Fx,
}

impl BlendPoint2d {
    pub const fn new(clip: Clip3dId, pos: Vec2Fx) -> Self {
        Self {
            clip,
            pos,
            speed: Fx::ONE,
        }
    }

    pub const fn with_speed(mut self, speed: Fx) -> Self {
        self.speed = speed;
        self
    }
}

/// A 2D blend space mapping `(x, y)` or `(direction, speed)` to barycentric clip weights.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlendSpace2d {
    points: Vec<BlendPoint2d>,
    triangles: Vec<[usize; 3]>,
    hull: Vec<usize>,
}

impl Serialize for BlendSpace2d {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.points.serialize(s)
    }
}

impl<'de> Deserialize<'de> for BlendSpace2d {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::new(Vec::<BlendPoint2d>::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

impl BlendSpace2d {
    pub fn new(points: impl IntoIterator<Item = BlendPoint2d>) -> Result<Self, Skel3dError> {
        let mut pts: Vec<BlendPoint2d> = points.into_iter().collect();
        let err = |problem| Err(Skel3dError::InvalidBlendSpace { problem });
        if pts.is_empty() {
            return err("must contain at least one point");
        }
        if pts.iter().any(|p| p.speed < Fx::ZERO) {
            return err("point speed must be non-negative");
        }
        pts.sort_by_key(|p| (p.pos.x.0, p.pos.y.0));
        if pts.windows(2).any(|w| w[0].pos == w[1].pos) {
            return err("points must have distinct 2D positions");
        }
        let (triangles, hull) = triangulate(&pts);
        Ok(Self {
            points: pts,
            triangles,
            hull,
        })
    }

    pub fn points(&self) -> &[BlendPoint2d] {
        &self.points
    }

    pub fn triangles(&self) -> &[[usize; 3]] {
        &self.triangles
    }

    /// Computes 1 to 3 active samples whose weights are positive and sum to `Fx::ONE`.
    pub fn weights(&self, param: Vec2Fx) -> Vec<BlendSample3d> {
        if self.points.len() == 1 {
            return vec![self.sample(0, Fx::ONE)];
        }
        for &[a, b, c] in &self.triangles {
            let (pa, pb, pc) = (self.points[a].pos, self.points[b].pos, self.points[c].pos);
            let (w0, w1, w2) = (
                orient2d(pb, pc, param),
                orient2d(pc, pa, param),
                orient2d(pa, pb, param),
            );
            if w0 >= 0 && w1 >= 0 && w2 >= 0 {
                let area = orient2d(pa, pb, pc);
                let q0 = round_div_i128(w0 << 16, area).clamp(0, Fx::ONE.0);
                let q1 = round_div_i128(w1 << 16, area).clamp(0, Fx::ONE.0 - q0);
                let mut out = Vec::with_capacity(3);
                for (i, w) in [(a, q0), (b, q1), (c, Fx::ONE.0 - q0 - q1)] {
                    if w > 0 {
                        out.push(self.sample(i, Fx(w)));
                    }
                }
                return out;
            }
        }
        self.project_boundary(param)
    }

    /// Maps polar `(direction, speed)` where `Angle::ZERO` is `+Y` (forward) and `Angle::QUARTER_TURN` is `+X` (right).
    pub fn weights_polar(&self, direction: Angle, speed: Fx) -> Vec<BlendSample3d> {
        let s = speed.max(Fx::ZERO);
        let (sin, cos) = direction.sin_cos();
        self.weights(Vec2Fx::new(s.mul_sat(sin), s.mul_sat(cos)))
    }

    /// Evaluates the blend space at a normalized phase in `0..=Fx::ONE`.
    pub fn sample_at_phase(&self, rig: &SkeletonData3d, param: Vec2Fx, phase: Fx) -> Pose3dEval {
        let p = u128::from(phase.0.clamp(0, Fx::ONE.0) as u32);
        self.sample_with_times(rig, param, |s| {
            ((p * u128::from(rig.clip(s.clip).map_or(0, |c| c.duration_us))) >> 16) as u64
        })
    }

    /// Evaluates the blend space using caller-supplied per-sample clip times in microseconds.
    pub fn sample_with_times(
        &self,
        rig: &SkeletonData3d,
        param: Vec2Fx,
        mut time_for: impl FnMut(&BlendSample3d) -> u64,
    ) -> Pose3dEval {
        let entries: Vec<_> = self
            .weights(param)
            .iter()
            .map(|s| (s.clip, time_for(s), s.weight))
            .collect();
        sample_weighted_clips(rig, &entries)
    }

    fn sample(&self, index: usize, weight: Fx) -> BlendSample3d {
        let p = self.points[index];
        BlendSample3d {
            index,
            clip: p.clip,
            weight,
            speed: p.speed,
        }
    }

    fn project_boundary(&self, q: Vec2Fx) -> Vec<BlendSample3d> {
        let m = self.hull.len();
        let edges = if self.triangles.is_empty() { m - 1 } else { m };
        let mut best: Option<(u128, usize, usize, i32)> = None;
        for i in 0..edges {
            let (u, v) = (self.hull[i], self.hull[(i + 1) % m]);
            let (dx, dy) = delta2(self.points[v].pos, self.points[u].pos);
            let (qx, qy) = delta2(q, self.points[u].pos);
            let (len_sq, dot) = (dx * dx + dy * dy, qx * dx + qy * dy);
            let t = if len_sq == 0 || dot <= 0 {
                0
            } else if dot >= len_sq {
                Fx::ONE.0
            } else {
                round_div_i128(dot << 16, len_sq).clamp(0, Fx::ONE.0)
            };
            let (ex, ey) = (
                (qx << 16) - dx * i128::from(t),
                (qy << 16) - dy * i128::from(t),
            );
            let d2 = ex.unsigned_abs().pow(2) + ey.unsigned_abs().pow(2);
            if best.is_none_or(|b| d2 < b.0) {
                best = Some((d2, u, v, t));
            }
        }
        let (_, u, v, t) = best.unwrap_or((0, 0, 0, 0));
        match t {
            0 => vec![self.sample(u, Fx::ONE)],
            w if w == Fx::ONE.0 => vec![self.sample(v, Fx::ONE)],
            w => vec![self.sample(u, Fx(Fx::ONE.0 - w)), self.sample(v, Fx(w))],
        }
    }
}

fn delta2(a: Vec2Fx, b: Vec2Fx) -> (i128, i128) {
    (
        i128::from(a.x.0) - i128::from(b.x.0),
        i128::from(a.y.0) - i128::from(b.y.0),
    )
}

fn orient2d(a: Vec2Fx, b: Vec2Fx, c: Vec2Fx) -> i128 {
    let ((bx, by), (cx, cy)) = (delta2(b, a), delta2(c, a));
    bx * cy - by * cx
}

fn in_circle(a: Vec2Fx, b: Vec2Fx, c: Vec2Fx, d: Vec2Fx) -> i128 {
    let ((ax, ay), (bx, by), (cx, cy)) = (delta2(a, d), delta2(b, d), delta2(c, d));
    let raw = [ax, ay, bx, by, cx, cy];
    let peak = raw.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
    let sh = (128 - peak.leading_zeros()).saturating_sub(28);
    let [ax, ay, bx, by, cx, cy] = raw.map(|v| v >> sh);
    let (a2, b2, c2) = (ax * ax + ay * ay, bx * bx + by * by, cx * cx + cy * cy);
    a2 * (bx * cy - by * cx) - b2 * (ax * cy - ay * cx) + c2 * (ax * by - ay * bx)
}

fn triangulate(pts: &[BlendPoint2d]) -> (Vec<[usize; 3]>, Vec<usize>) {
    let n = pts.len();
    let Some(k) = (2..n).find(|&i| orient2d(pts[0].pos, pts[1].pos, pts[i].pos) != 0) else {
        return (Vec::new(), (0..n).collect());
    };
    let ccw = orient2d(pts[0].pos, pts[1].pos, pts[k].pos) > 0;
    let mut tris: Vec<_> = (0..k - 1)
        .map(|j| if ccw { [j, j + 1, k] } else { [j + 1, j, k] })
        .collect();
    let mut hull: Vec<_> = if ccw {
        (0..=k).collect()
    } else {
        (0..=k).rev().collect()
    };

    for (pi, pt) in pts.iter().enumerate().skip(k + 1) {
        let m = hull.len();
        let vis: Vec<_> = (0..m)
            .map(|i| orient2d(pts[hull[i]].pos, pts[hull[(i + 1) % m]].pos, pt.pos) < 0)
            .collect();
        let Some(start) = (0..m).find(|&i| vis[i] && !vis[(i + m - 1) % m]) else {
            continue;
        };
        let mut cur = start;
        while vis[cur] {
            let next = (cur + 1) % m;
            tris.push([hull[cur], pi, hull[next]]);
            cur = next;
        }
        let mut next_hull = Vec::with_capacity(m + 1);
        let mut idx = cur;
        loop {
            next_hull.push(hull[idx]);
            if idx == start {
                break;
            }
            idx = (idx + 1) % m;
        }
        next_hull.push(pi);
        hull = next_hull;
    }
    lawson_flip(pts, &mut tris);
    (tris, hull)
}

fn lawson_flip(pts: &[BlendPoint2d], tris: &mut [[usize; 3]]) {
    for _ in 0..tris.len().saturating_mul(tris.len()).max(1) {
        let mut flipped = false;
        'search: for i in 0..tris.len() {
            for e in 0..3 {
                let (a, b, c) = (tris[i][e], tris[i][(e + 1) % 3], tris[i][(e + 2) % 3]);
                for j in (i + 1)..tris.len() {
                    let Some(f) = (0..3).find(|&k| tris[j][k] == b && tris[j][(k + 1) % 3] == a)
                    else {
                        continue;
                    };
                    let d = tris[j][(f + 2) % 3];
                    let (pa, pb, pc, pd) = (pts[a].pos, pts[b].pos, pts[c].pos, pts[d].pos);
                    if orient2d(pc, pd, pa) > 0
                        && orient2d(pd, pc, pb) > 0
                        && in_circle(pa, pb, pc, pd) > 0
                    {
                        (tris[i], tris[j], flipped) = ([c, d, b], [d, c, a], true);
                        break 'search;
                    }
                }
            }
        }
        if !flipped {
            break;
        }
    }
}

mod vec2_serde {
    use super::*;
    pub fn serialize<S: Serializer>(v: &Vec2Fx, s: S) -> Result<S::Ok, S::Error> {
        [v.x.0, v.y.0].serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec2Fx, D::Error> {
        let [x, y] = <[i32; 2]>::deserialize(d)?;
        Ok(Vec2Fx::new(Fx(x), Fx(y)))
    }
}
