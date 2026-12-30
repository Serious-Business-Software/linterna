//! How far each joint may bend (joint limits and springs contract, JSP-1 to JSP-6).

use crate::anim::Pose3dEval;
use crate::data::{Bone3dId, Skel3dError, SkeletonData3d};
use crate::q30::{self, Dir};
use fixed::{Angle, QuatFx, Vec3Fx};
use game::StateHasher;
use serde::{Deserialize, Serialize};

/// What a joint allows, counted from the bone's pose at rest. Directions are in the bone's own axes at rest. The bounds are
/// signed: `Angle::from_degrees(-90)` is 90 degrees the other way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JointLimit3d {
    /// Turns about one axis only, like an elbow or a knee.
    Hinge {
        #[serde(with = "game::serde_vec3")]
        axis: Vec3Fx,
        #[serde(with = "angle_serde")]
        min: Angle,
        #[serde(with = "angle_serde")]
        max: Angle,
    },
}

/// The sine of half a fiftieth of a degree, with 30 digits. A bone that is outside by less is left alone, since sines and
/// square roots are not exact.
const SLACK_SIN: u32 = 187_403;

fn low(a: Angle) -> i64 {
    i64::from(a.0 as i32)
}

fn high(a: Angle) -> i64 {
    // Half a turn is both -180 and 180 degrees.
    if a == Angle::HALF_TURN {
        1 << 31
    } else {
        low(a)
    }
}

/// `turn`, or the end of the range that is nearer going round.
pub(crate) fn nearest(turn: i64, [min, max]: [i64; 2]) -> i64 {
    let past = |from: i64, to: i64| (to - from).rem_euclid(1 << 32);
    if (min..=max).contains(&turn) {
        turn
    } else if past(max, turn) < past(turn, min) {
        max
    } else {
        min
    }
}

/// How far `q` turns about `axis`, from -2^31 to 2^31.
pub(crate) fn twist(q: QuatFx, axis: Dir) -> i64 {
    let [x, y, z, w] = q.components_q30();
    let along = q30::dot([x, y, z], axis).clamp(-q30::ONE, q30::ONE);
    2 * low(Angle::atan2(fixed::Fx(along as i32), fixed::Fx(w)))
}

fn same(a: QuatFx, b: QuatFx) -> bool {
    let [x, y, z, _] = a.conjugate().mul(b).components_q30();
    [x, y, z].iter().all(|c| c.unsigned_abs() <= SLACK_SIN)
}

impl JointLimit3d {
    /// Turns about `axis` from `min_degrees` to `max_degrees`, both within -180 to 180.
    pub fn hinge(axis: Vec3Fx, min_degrees: i32, max_degrees: i32) -> Self {
        Self::Hinge {
            axis,
            min: Angle::from_degrees(min_degrees),
            max: Angle::from_degrees(max_degrees),
        }
    }

    fn check(&self) -> Result<(), &'static str> {
        let Self::Hinge { axis, min, max } = *self;
        if axis == Vec3Fx::ZERO {
            return Err("has a limit about a direction of length 0");
        }
        if low(min) > high(max) {
            return Err("has a limit whose lower end is above the upper one");
        }
        Ok(())
    }

    /// The axis and range of a hinge.
    pub(crate) fn as_hinge(&self) -> Option<(Dir, [i64; 2])> {
        let Self::Hinge { axis, min, max } = *self;
        Some((q30::of(axis)?, [low(min), high(max)]))
    }

    /// `local`, or the nearest that the joint allows for a bone that is at `rest` when nothing moves it.
    pub(crate) fn clamp(&self, rest: QuatFx, local: QuatFx) -> QuatFx {
        let turned = rest.conjugate().mul(local);
        let Some((axis, range)) = self.as_hinge() else {
            return local;
        };
        let within = q30::about(axis, nearest(twist(turned, axis), range));
        if same(turned, within) {
            local
        } else {
            rest.mul(within)
        }
    }
}

/// The limits of one skeleton. Keep it beside the [`SkeletonData3d`]. A bone without one bends freely.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JointLimits3d {
    by_bone: Vec<(Bone3dId, JointLimit3d)>,
}

impl JointLimits3d {
    pub fn new(
        rig: &SkeletonData3d,
        limits: impl IntoIterator<Item = (Bone3dId, JointLimit3d)>,
    ) -> Result<Self, Skel3dError> {
        let mut by_bone: Vec<_> = limits.into_iter().collect();
        by_bone.sort_by_key(|&(bone, _)| bone);
        check_bones(rig, by_bone.iter().map(|&(bone, _)| bone))?;
        for &(bone, limit) in &by_bone {
            limit
                .check()
                .map_err(|problem| Skel3dError::BadJoint { bone, problem })?;
        }
        Ok(Self { by_bone })
    }

    pub fn get(&self, bone: Bone3dId) -> Option<&JointLimit3d> {
        let at = self.by_bone.binary_search_by_key(&bone, |&(b, _)| b).ok()?;
        Some(&self.by_bone[at].1)
    }

    /// Brings every bone of `pose` within its limit. Call it last, after inverse kinematics and springs.
    pub fn clamp(&self, rig: &SkeletonData3d, pose: &mut Pose3dEval) {
        for &(bone, _) in &self.by_bone {
            self.clamp_bone(rig, pose, bone);
        }
    }

    pub(crate) fn clamp_bone(&self, rig: &SkeletonData3d, pose: &mut Pose3dEval, bone: Bone3dId) {
        let i = usize::from(bone.0);
        if let (Some(limit), Some(at), Some(data)) =
            (self.get(bone), pose.local.get_mut(i), rig.bones().get(i))
        {
            at.rot = limit.clamp(data.rest_rot, at.rot);
        }
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(self.by_bone.len() as u32);
        for &(bone, limit) in &self.by_bone {
            let JointLimit3d::Hinge { axis, min, max } = limit;
            h.write_u32(u32::from(bone.0));
            [axis.x, axis.y, axis.z]
                .into_iter()
                .for_each(|c| h.write_fx(c));
            [min, max].into_iter().for_each(|a| h.write_u32(a.0));
        }
    }
}

/// Refuses a bone that the skeleton does not have, and one that comes twice in a row.
pub(crate) fn check_bones(
    rig: &SkeletonData3d,
    bones: impl IntoIterator<Item = Bone3dId>,
) -> Result<(), Skel3dError> {
    let mut last = None;
    for bone in bones {
        let problem = if usize::from(bone.0) >= rig.bones().len() {
            "is not in the skeleton"
        } else if last == Some(bone) {
            "is listed twice"
        } else {
            last = Some(bone);
            continue;
        };
        return Err(Skel3dError::BadJoint { bone, problem });
    }
    Ok(())
}

pub(crate) mod angle_serde {
    use fixed::Angle;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Angle, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u32(v.0)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Angle, D::Error> {
        Ok(Angle(u32::deserialize(d)?))
    }
}
