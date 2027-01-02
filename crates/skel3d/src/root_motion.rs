//! Wrap-safe root motion extraction, weighted root-motion blending and pose stripping.

use crate::anim::Pose3dEval;
use crate::blend::round_div_i128;
use crate::data::{Bone3dId, Clip3dId, SkeletonData3d};
use crate::sync::SyncStep3d;
use fixed::{Fx, QuatFx, Vec3Fx};
use game::d3::Pose3d;
use serde::{Deserialize, Serialize};

/// How much of the root bone's rotation is extracted into root motion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RootRotation3d {
    None,
    #[default]
    YawOnly,
    Full,
}

/// Which components of a root bone's animation are converted into character movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootMotionConfig3d {
    pub bone: Bone3dId,
    pub extract_xz: bool,
    pub extract_y: bool,
    pub extract_rotation: RootRotation3d,
    pub strip_from_pose: bool,
}

impl RootMotionConfig3d {
    /// Standard grounded locomotion config: extracts XZ translation and yaw, keeping vertical bob and lean on the pose.
    pub const fn horizontal(bone: Bone3dId) -> Self {
        Self {
            bone,
            extract_xz: true,
            extract_y: false,
            extract_rotation: RootRotation3d::YawOnly,
            strip_from_pose: true,
        }
    }

    /// Full 3D root motion (for climbs, leaps or airborne animations).
    pub const fn full(bone: Bone3dId) -> Self {
        Self {
            bone,
            extract_xz: true,
            extract_y: true,
            extract_rotation: RootRotation3d::Full,
            strip_from_pose: true,
        }
    }
}

/// One tick's character-space movement delta extracted from skeletal animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootMotion3d {
    #[serde(with = "game::serde_vec3")]
    pub delta_pos: Vec3Fx,
    #[serde(with = "game::serde_quat")]
    pub delta_rot: QuatFx,
}

impl Default for RootMotion3d {
    fn default() -> Self {
        Self::ZERO
    }
}

impl RootMotion3d {
    pub const ZERO: Self = Self {
        delta_pos: Vec3Fx::ZERO,
        delta_rot: QuatFx::IDENTITY,
    };

    /// Applies this character-local delta to a world-space character root pose.
    pub fn apply_to_pose(self, root: Pose3d) -> Pose3d {
        Pose3d {
            pos: root.pos.offset(root.rot.rotate(self.delta_pos)),
            rot: root.rot.mul(self.delta_rot),
        }
    }

    /// Composes two sequential root-motion deltas (`self` followed by `next`).
    pub fn then(self, next: Self) -> Self {
        Self {
            delta_pos: self
                .delta_pos
                .add_sat(self.delta_rot.rotate(next.delta_pos)),
            delta_rot: self.delta_rot.mul(next.delta_rot),
        }
    }

    /// Blends two root-motion deltas by `t` clamped to `0..=Fx::ONE`.
    pub fn blend(a: Self, b: Self, t: Fx) -> Self {
        let f = Fx(t.0.clamp(0, Fx::ONE.0));
        Self {
            delta_pos: a
                .delta_pos
                .add_sat(b.delta_pos.sub_sat(a.delta_pos).scale_sat(f)),
            delta_rot: a.delta_rot.slerp(b.delta_rot, f),
        }
    }

    /// Blends multiple root-motion deltas using positive weights (normalized by their sum).
    pub fn blend_weighted(items: &[(Self, Fx)]) -> Self {
        let active: Vec<_> = items
            .iter()
            .filter(|(_, w)| w.0 > 0)
            .map(|&(rm, w)| (rm, i128::from(w.0)))
            .collect();
        match active.as_slice() {
            [] => Self::ZERO,
            [(rm, _)] => *rm,
            [(a, wa), (b, wb)] => Self::blend(
                *a,
                *b,
                Fx(round_div_i128(*wb << 16, wa + wb).clamp(0, 65_536)),
            ),
            many => {
                let total: i128 = many.iter().map(|x| x.1).sum();
                let dom = many
                    .iter()
                    .enumerate()
                    .max_by_key(|x| x.1.1)
                    .map_or(0, |x| x.0);
                let mut pos = [0i128; 3];
                let anchor = many[dom].0.delta_rot.components_q30();
                let mut rot = [0i128; 4];
                for &(rm, w) in many {
                    for (acc, c) in
                        pos.iter_mut()
                            .zip([rm.delta_pos.x, rm.delta_pos.y, rm.delta_pos.z])
                    {
                        *acc += w * i128::from(c.0);
                    }
                    let q = rm.delta_rot.components_q30();
                    let dot: i128 = (0..4)
                        .map(|k| i128::from(anchor[k]) * i128::from(q[k]))
                        .sum();
                    let sw = if dot < 0 { -w } else { w };
                    for k in 0..4 {
                        rot[k] += sw * i128::from(q[k]);
                    }
                }
                let f = |v| Fx(round_div_i128(v, total));
                let peak = rot.iter().map(|c| c.unsigned_abs()).max().unwrap_or(0);
                let delta_rot = if peak == 0 {
                    many[dom].0.delta_rot
                } else {
                    let sh = (128 - peak.leading_zeros()).saturating_sub(30);
                    let c = rot.map(|v| (v >> sh) as i32);
                    QuatFx::from_q30_normalized(c[0], c[1], c[2], c[3])
                };
                Self {
                    delta_pos: Vec3Fx::new(f(pos[0]), f(pos[1]), f(pos[2])),
                    delta_rot,
                }
            }
        }
    }
}

/// Extracts exact wrap-safe root motion for one clip advancing from `prev_us` to `next_us` with `wraps` cycle wraps.
pub fn extract_clip_root_motion(
    rig: &SkeletonData3d,
    cfg: &RootMotionConfig3d,
    clip_id: Clip3dId,
    prev_us: u64,
    next_us: u64,
    wraps: u32,
) -> RootMotion3d {
    let bi = usize::from(cfg.bone.0);
    let (Some(clip), Some(rest)) = (rig.clip(clip_id), rig.bones().get(bi)) else {
        return RootMotion3d::ZERO;
    };
    let rest_rot = rest.rest_rot;
    let sample = |t: u64| {
        let mut local = rig.rest_local_trs();
        clip.sample(t, &mut local, &mut []);
        (
            local[bi].pos,
            extract_rot(rest_rot, local[bi].rot, cfg.extract_rotation),
        )
    };
    let segment = |t0: u64, t1: u64| {
        let ((p0, r0), (p1, r1)) = (sample(t0), sample(t1));
        let dp = mask_pos(p1.sub_sat(p0), cfg);
        RootMotion3d {
            delta_pos: r0.conjugate().rotate(dp),
            delta_rot: r0.conjugate().mul(r1),
        }
    };
    if wraps == 0 {
        return segment(prev_us, next_us);
    }
    let dur = clip.duration_us;
    let mut total = segment(prev_us, dur);
    if wraps > 1 {
        let full = segment(0, dur);
        for _ in 1..wraps {
            total = total.then(full);
        }
    }
    total.then(segment(0, next_us))
}

/// Extracts blended root motion from a synchronized blend step.
pub fn extract_sync_root_motion(
    rig: &SkeletonData3d,
    cfg: &RootMotionConfig3d,
    step: &SyncStep3d,
) -> RootMotion3d {
    let items: Vec<_> = step
        .clips
        .iter()
        .map(|c| {
            let rm =
                extract_clip_root_motion(rig, cfg, c.clip, c.prev_time_us, c.next_time_us, c.wraps);
            (rm, c.weight)
        })
        .collect();
    RootMotion3d::blend_weighted(&items)
}

/// Removes the extracted root-motion components from an evaluated pose so the character does not double-move.
pub fn strip_root_motion(rig: &SkeletonData3d, cfg: &RootMotionConfig3d, pose: &mut Pose3dEval) {
    if !cfg.strip_from_pose {
        return;
    }
    let bi = usize::from(cfg.bone.0);
    let (Some(dst), Some(rest)) = (pose.local.get_mut(bi), rig.bones().get(bi)) else {
        return;
    };
    if cfg.extract_xz {
        dst.pos.x = rest.rest_pos.x;
        dst.pos.z = rest.rest_pos.z;
    }
    if cfg.extract_y {
        dst.pos.y = rest.rest_pos.y;
    }
    match cfg.extract_rotation {
        RootRotation3d::None => {}
        RootRotation3d::Full => dst.rot = rest.rest_rot,
        RootRotation3d::YawOnly => {
            let rel = rest.rest_rot.conjugate().mul(dst.rot);
            let yaw = yaw_only(rel);
            dst.rot = rest.rest_rot.mul(yaw.conjugate().mul(rel));
        }
    }
}

fn mask_pos(v: Vec3Fx, cfg: &RootMotionConfig3d) -> Vec3Fx {
    Vec3Fx::new(
        if cfg.extract_xz { v.x } else { Fx::ZERO },
        if cfg.extract_y { v.y } else { Fx::ZERO },
        if cfg.extract_xz { v.z } else { Fx::ZERO },
    )
}

fn extract_rot(rest_rot: QuatFx, q: QuatFx, mode: RootRotation3d) -> QuatFx {
    match mode {
        RootRotation3d::None => QuatFx::IDENTITY,
        RootRotation3d::Full => rest_rot.conjugate().mul(q),
        RootRotation3d::YawOnly => yaw_only(rest_rot.conjugate().mul(q)),
    }
}

fn yaw_only(q: QuatFx) -> QuatFx {
    let [_, y, _, w] = q.components_q30();
    if y == 0 && w == 0 {
        QuatFx::IDENTITY
    } else {
        QuatFx::from_q30_normalized(0, y, 0, w)
    }
}
