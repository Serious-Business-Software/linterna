//! 1D blend spaces and fixed-point multi-pose blending.

use crate::anim::{Pose3dEval, blend_trs};
use crate::data::{Clip3dId, Skel3dError, SkeletonData3d};
use crate::timeline::BoneTrs3d;
use fixed::{Fx, QuatFx, Vec3Fx};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A clip placed along a 1D blend axis (for example speed from idle to walk to run).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlendPoint1d {
    pub clip: Clip3dId,
    #[serde(with = "fx_serde")]
    pub position: Fx,
    #[serde(with = "fx_serde")]
    pub speed: Fx,
}

impl BlendPoint1d {
    pub const fn new(clip: Clip3dId, position: Fx) -> Self {
        Self {
            clip,
            position,
            speed: Fx::ONE,
        }
    }

    pub const fn with_speed(mut self, speed: Fx) -> Self {
        self.speed = speed;
        self
    }
}

/// One active clip contribution returned by a 1D or 2D blend space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlendSample3d {
    pub index: usize,
    pub clip: Clip3dId,
    pub weight: Fx,
    pub speed: Fx,
}

/// A sorted 1D blend space that maps one fixed-point parameter to exact linear clip weights.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BlendSpace1d {
    points: Vec<BlendPoint1d>,
}

impl<'de> Deserialize<'de> for BlendSpace1d {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            points: Vec<BlendPoint1d>,
        }
        Self::new(Raw::deserialize(d)?.points).map_err(serde::de::Error::custom)
    }
}

impl BlendSpace1d {
    pub fn new(points: impl IntoIterator<Item = BlendPoint1d>) -> Result<Self, Skel3dError> {
        let mut pts: Vec<BlendPoint1d> = points.into_iter().collect();
        let err = |problem| Err(Skel3dError::InvalidBlendSpace { problem });
        if pts.is_empty() {
            return err("must contain at least one point");
        }
        if pts.iter().any(|p| p.speed < Fx::ZERO) {
            return err("point speed must be non-negative");
        }
        pts.sort_by_key(|p| p.position.0);
        if pts.windows(2).any(|w| w[0].position == w[1].position) {
            return err("points must have distinct positions");
        }
        Ok(Self { points: pts })
    }

    pub fn points(&self) -> &[BlendPoint1d] {
        &self.points
    }

    /// Computes 1 or 2 active samples whose weights are positive and sum to `Fx::ONE`.
    pub fn weights(&self, param: Fx) -> Vec<BlendSample3d> {
        let pick = |index: usize, weight: Fx| {
            let p = self.points[index];
            BlendSample3d {
                index,
                clip: p.clip,
                weight,
                speed: p.speed,
            }
        };
        let last = self.points.len() - 1;
        if last == 0 || param <= self.points[0].position {
            return vec![pick(0, Fx::ONE)];
        }
        if param >= self.points[last].position {
            return vec![pick(last, Fx::ONE)];
        }
        let hi = self.points.partition_point(|p| p.position < param);
        if self.points[hi].position == param {
            return vec![pick(hi, Fx::ONE)];
        }
        let lo = hi - 1;
        let span = i64::from(self.points[hi].position.0) - i64::from(self.points[lo].position.0);
        let num = i64::from(param.0) - i64::from(self.points[lo].position.0);
        let t = (((num << 16) + span / 2) / span).clamp(0, i64::from(Fx::ONE.0)) as i32;
        match t {
            0 => vec![pick(lo, Fx::ONE)],
            v if v == Fx::ONE.0 => vec![pick(hi, Fx::ONE)],
            v => vec![pick(lo, Fx(Fx::ONE.0 - v)), pick(hi, Fx(v))],
        }
    }

    /// Evaluates the blend space at a normalized phase in `0..=Fx::ONE`.
    pub fn sample_at_phase(&self, rig: &SkeletonData3d, param: Fx, phase: Fx) -> Pose3dEval {
        let p = u128::from(phase.0.clamp(0, Fx::ONE.0) as u32);
        self.sample_with_times(rig, param, |s| {
            let dur = rig.clip(s.clip).map_or(0, |c| c.duration_us);
            ((p * u128::from(dur)) >> 16) as u64
        })
    }

    /// Evaluates the blend space using caller-supplied per-sample clip times in microseconds.
    pub fn sample_with_times(
        &self,
        rig: &SkeletonData3d,
        param: Fx,
        mut time_for: impl FnMut(&BlendSample3d) -> u64,
    ) -> Pose3dEval {
        let samples = self.weights(param);
        let entries: Vec<_> = samples
            .iter()
            .map(|s| (s.clip, time_for(s), s.weight))
            .collect();
        sample_weighted_clips(rig, &entries)
    }
}

pub(crate) fn sample_weighted_clips(
    rig: &SkeletonData3d,
    entries: &[(Clip3dId, u64, Fx)],
) -> Pose3dEval {
    let mut poses = Vec::with_capacity(entries.len());
    for &(clip, us, w) in entries {
        if w.0 > 0 {
            let mut pose = rig.setup_pose_eval();
            if let Some(c) = rig.clip(clip) {
                c.sample(us, &mut pose.local, &mut pose.morphs);
            }
            poses.push((pose, w));
        }
    }
    let refs: Vec<_> = poses.iter().map(|(p, w)| (p, *w)).collect();
    Pose3dEval::blend_weighted(rig, &refs)
}

impl Pose3dEval {
    /// Blends `self` toward `other` by `t` clamped to `0..=Fx::ONE`.
    pub fn blend(&self, other: &Pose3dEval, t: Fx) -> Pose3dEval {
        let a = Fx(t.0.clamp(0, Fx::ONE.0));
        if a == Fx::ZERO || a == Fx::ONE {
            return if a == Fx::ZERO { self } else { other }.clone();
        }
        let mut out = self.clone();
        for (l, &r) in out.local.iter_mut().zip(&other.local) {
            *l = blend_trs(*l, r, a);
        }
        for (l, &r) in out.morphs.iter_mut().zip(&other.morphs) {
            *l = l.add_sat(r.sub_sat(*l).mul_sat(a));
        }
        out
    }

    /// Blends multiple poses using positive weights (normalized by their sum).
    pub fn blend_weighted(rig: &SkeletonData3d, poses: &[(&Pose3dEval, Fx)]) -> Pose3dEval {
        let active: Vec<_> = poses
            .iter()
            .filter(|x| x.1.0 > 0)
            .map(|&(p, w)| (p, i128::from(w.0)))
            .collect();
        match active.as_slice() {
            [] => rig.setup_pose_eval(),
            [(p, _)] => (*p).clone(),
            [(a, wa), (b, wb)] => {
                a.blend(b, Fx(round_div_i128(*wb << 16, wa + wb).clamp(0, 65_536)))
            }
            many => blend_many(rig, many),
        }
    }
}

fn blend_many(rig: &SkeletonData3d, many: &[(&Pose3dEval, i128)]) -> Pose3dEval {
    let total: i128 = many.iter().map(|x| x.1).sum();
    let dom = many
        .iter()
        .enumerate()
        .max_by_key(|x| x.1.1)
        .map_or(0, |x| x.0);
    let mut out = many[dom].0.clone();
    for bi in 0..rig.bones().len().min(out.local.len()) {
        out.local[bi] = BoneTrs3d {
            pos: avg_v3(many, total, |p| p.local[bi].pos),
            rot: avg_quat(many, dom, bi),
            scale: avg_v3(many, total, |p| p.local[bi].scale),
        };
    }
    for mi in 0..rig.morph_count().min(out.morphs.len()) {
        let sum = many
            .iter()
            .map(|(p, w)| *w * i128::from(p.morphs[mi].0))
            .sum();
        out.morphs[mi] = Fx(round_div_i128(sum, total));
    }
    out
}

pub(crate) fn round_div_i128(num: i128, den: i128) -> i32 {
    let half = den / 2;
    let q = if num >= 0 {
        (num + half) / den
    } else {
        -((-num + half) / den)
    };
    q.clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32
}

fn avg_v3(
    many: &[(&Pose3dEval, i128)],
    total: i128,
    pick: impl Fn(&Pose3dEval) -> Vec3Fx,
) -> Vec3Fx {
    let mut s = [0i128; 3];
    for &(p, w) in many {
        let v = pick(p);
        for (acc, c) in s.iter_mut().zip([v.x, v.y, v.z]) {
            *acc += w * i128::from(c.0);
        }
    }
    let f = |v| Fx(round_div_i128(v, total));
    Vec3Fx::new(f(s[0]), f(s[1]), f(s[2]))
}

fn avg_quat(many: &[(&Pose3dEval, i128)], dom: usize, bone: usize) -> QuatFx {
    let anchor = many[dom].0.local[bone].rot.components_q30();
    let mut acc = [0i128; 4];
    for &(p, w) in many {
        let q = p.local[bone].rot.components_q30();
        let dot: i128 = (0..4)
            .map(|k| i128::from(anchor[k]) * i128::from(q[k]))
            .sum();
        let sw = if dot < 0 { -w } else { w };
        for k in 0..4 {
            acc[k] += sw * i128::from(q[k]);
        }
    }
    let peak = acc.iter().map(|c| c.unsigned_abs()).max().unwrap_or(0);
    if peak == 0 {
        return many[dom].0.local[bone].rot;
    }
    let sh = (128 - peak.leading_zeros()).saturating_sub(30);
    let c = acc.map(|v| (v >> sh) as i32);
    QuatFx::from_q30_normalized(c[0], c[1], c[2], c[3])
}

pub(crate) mod fx_serde {
    use super::*;
    pub fn serialize<S: Serializer>(v: &Fx, s: S) -> Result<S::Ok, S::Error> {
        v.0.serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Fx, D::Error> {
        Ok(Fx(i32::deserialize(d)?))
    }
}
