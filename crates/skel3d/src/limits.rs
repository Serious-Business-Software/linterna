//! How far each joint may bend (joint limits and springs contract, JSP-1 to JSP-6).

use crate::anim::Pose3dEval;
use crate::data::{Bone3dId, Skel3dError, SkeletonData3d};
use crate::oval::Oval;
use crate::q30::{self, Dir};
use crate::straight::Straight;
use fixed::{Angle, QuatFx, Vec3Fx};
use game::StateHasher;
use serde::{Deserialize, Serialize};

/// What a joint allows, counted from the bone's pose at rest, or from one given with [`JointLimits3d::straight_along`].
/// Directions are in the bone's own axes in that pose. The bounds are signed: `Angle::from_degrees(-90)` is 90 degrees the
/// other way.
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
    /// Points anywhere within `swing` of `center`, like a shoulder or a wrist, and turns about its own length, `axis`,
    /// within the twists.
    SwingTwist {
        #[serde(with = "game::serde_vec3")]
        axis: Vec3Fx,
        #[serde(with = "game::serde_vec3")]
        center: Vec3Fx,
        #[serde(with = "angle_serde")]
        swing: Angle,
        #[serde(with = "angle_serde")]
        twist_min: Angle,
        #[serde(with = "angle_serde")]
        twist_max: Angle,
    },
    /// As [`Self::SwingTwist`], but leans up to `side_swing` toward `side` and away from it, and up to `swing` square to
    /// that, like a wrist. Between the two the edge is an ellipse.
    Oval {
        #[serde(with = "game::serde_vec3")]
        axis: Vec3Fx,
        #[serde(with = "game::serde_vec3")]
        center: Vec3Fx,
        #[serde(with = "game::serde_vec3")]
        side: Vec3Fx,
        #[serde(with = "angle_serde")]
        swing: Angle,
        #[serde(with = "angle_serde")]
        side_swing: Angle,
        #[serde(with = "angle_serde")]
        twist_min: Angle,
        #[serde(with = "angle_serde")]
        twist_max: Angle,
    },
}

/// A fiftieth of a degree. A bone that is outside by less is left alone, since sines and square roots are not exact.
pub(crate) const SLACK: i64 = (1 << 32) / 360 / 50;
/// The sine of half of it, with 30 digits.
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

/// How far `q` turns about `axis`, from -2^31 up to but not 2^31, which is the same turn.
pub(crate) fn twist(q: QuatFx, axis: Dir) -> i64 {
    let [x, y, z, w] = q.components_q30();
    let along = q30::dot([x, y, z], axis).clamp(-q30::ONE, q30::ONE);
    // Twice an angle that `atan2` puts a few units past a quarter turn would be past every range.
    low(Angle(
        Angle::atan2(fixed::Fx(along as i32), fixed::Fx(w)).0 << 1,
    ))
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

    /// Leans up to `swing_degrees` from where `axis` points at rest, and turns up to `twist_degrees` either way about it.
    /// 180 leaves either free.
    pub fn cone(axis: Vec3Fx, swing_degrees: i32, twist_degrees: i32) -> Self {
        Self::SwingTwist {
            axis,
            center: axis,
            swing: Angle::from_degrees(swing_degrees),
            twist_min: Angle::from_degrees(-twist_degrees),
            twist_max: Angle::from_degrees(twist_degrees),
        }
    }

    /// A cone that leans up to `side_degrees` toward `side` and away from it, and up to `swing_degrees` square to that.
    pub fn oval(
        axis: Vec3Fx,
        swing_degrees: i32,
        side: Vec3Fx,
        side_degrees: i32,
        twist_degrees: i32,
    ) -> Self {
        Self::Oval {
            axis,
            center: axis,
            side,
            swing: Angle::from_degrees(swing_degrees),
            side_swing: Angle::from_degrees(side_degrees),
            twist_min: Angle::from_degrees(-twist_degrees),
            twist_max: Angle::from_degrees(twist_degrees),
        }
    }

    /// The same cone about another direction than the one the bone has at rest. A hinge has none and stays as it is.
    pub fn centered_on(mut self, middle: Vec3Fx) -> Self {
        if let Self::SwingTwist { center, .. } | Self::Oval { center, .. } = &mut self {
            *center = middle;
        }
        self
    }

    fn check(&self) -> Result<(), &'static str> {
        let (dirs, min, max) = match *self {
            Self::Hinge { axis, min, max } => ([axis; 3], min, max),
            Self::SwingTwist {
                axis,
                center,
                twist_min,
                twist_max,
                ..
            } => ([axis, axis, center], twist_min, twist_max),
            Self::Oval {
                axis,
                center,
                side,
                twist_min,
                twist_max,
                ..
            } => ([axis, side, center], twist_min, twist_max),
        };
        if dirs.contains(&Vec3Fx::ZERO) {
            return Err("has a limit about a direction of length 0");
        }
        if low(min) > high(max) {
            return Err("has a limit whose lower end is above the upper one");
        }
        if let (Self::Oval { .. }, [_, Some(side), Some(center)]) = (self, dirs.map(q30::of))
            && q30::square_part(side, center).is_none()
        {
            return Err("has an oval whose side runs along its middle");
        }
        Ok(())
    }

    /// The axis and range of a hinge.
    pub(crate) fn as_hinge(&self) -> Option<(Dir, [i64; 2])> {
        match *self {
            Self::Hinge { axis, min, max } => Some((q30::of(axis)?, [low(min), high(max)])),
            Self::SwingTwist { .. } | Self::Oval { .. } => None,
        }
    }

    /// The bone's length as a cone has it.
    pub(crate) fn length_axis(&self) -> Option<Dir> {
        match *self {
            Self::Hinge { .. } => None,
            Self::SwingTwist { axis, .. } | Self::Oval { axis, .. } => q30::of(axis),
        }
    }

    /// Where a cone holds a bone that points along `points`, or nothing for one that is in it.
    fn edge(&self, center: Dir, points: Dir) -> Option<Dir> {
        match *self {
            Self::Hinge { .. } => None,
            Self::SwingTwist { swing, .. } => {
                let swing = swing.min(Angle::HALF_TURN);
                let lean = i64::from(q30::angle(center, points).0);
                (lean > i64::from(swing.0) + SLACK).then(|| q30::at_angle(center, points, swing))
            }
            Self::Oval {
                side,
                swing,
                side_swing,
                ..
            } => {
                let (side, most) = (q30::of(side)?, [side_swing, swing]);
                Oval { center, side, most }.edge(points)
            }
        }
    }

    /// `local`, or the nearest that the joint allows, counted from `zero`.
    pub(crate) fn clamp(&self, zero: QuatFx, local: QuatFx) -> QuatFx {
        let turned = zero.conjugate().mul(local);
        let within = match *self {
            Self::Hinge { .. } => {
                let Some((axis, range)) = self.as_hinge() else {
                    return local;
                };
                q30::about(axis, nearest(twist(turned, axis), range))
            }
            Self::SwingTwist {
                axis,
                center,
                twist_min,
                twist_max,
                ..
            }
            | Self::Oval {
                axis,
                center,
                twist_min,
                twist_max,
                ..
            } => {
                let (Some(axis), Some(center)) = (q30::of(axis), q30::of(center)) else {
                    return local;
                };
                let roll = twist(turned, axis);
                let wanted = nearest(roll, [low(twist_min), high(twist_max)]);
                match self.edge(center, q30::rotate(turned, axis)) {
                    Some(edge) => q30::turn_between(axis, edge).mul(q30::about(axis, wanted)),
                    None => turned.mul(q30::about(axis, wanted - roll)),
                }
            }
        };
        if same(turned, within) {
            local
        } else {
            zero.mul(within)
        }
    }
}

/// The limits of one skeleton. Keep it beside the [`SkeletonData3d`]. A bone without one bends freely.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JointLimits3d {
    by_bone: Vec<(Bone3dId, JointLimit3d)>,
    /// Those that do not count from the bone's rest, in the order of the bones.
    #[serde(default)]
    pub(crate) straight: Vec<Straight>,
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
        Ok(Self {
            by_bone,
            straight: Vec::new(),
        })
    }

    pub fn get(&self, bone: Bone3dId) -> Option<&JointLimit3d> {
        let at = self.by_bone.binary_search_by_key(&bone, |&(b, _)| b).ok()?;
        Some(&self.by_bone[at].1)
    }

    /// The rotation at which the limit of `bone` counts 0, for a bone that has `rest` as its own.
    pub(crate) fn zero(&self, bone: Bone3dId, rest: QuatFx) -> QuatFx {
        let at = self.straight.binary_search_by_key(&bone, |s| s.bone);
        at.map_or(rest, |at| self.straight[at].rot)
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
            at.rot = limit.clamp(self.zero(bone, data.rest_rot), at.rot);
        }
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(self.by_bone.len() as u32);
        for &(bone, limit) in &self.by_bone {
            let (kind, dirs, angles) = match limit {
                JointLimit3d::Hinge { axis, min, max } => (0, [axis; 2], [min, max, Angle::ZERO]),
                JointLimit3d::SwingTwist {
                    axis,
                    center,
                    swing,
                    twist_min,
                    twist_max,
                } => (1, [axis, center], [twist_min, twist_max, swing]),
                JointLimit3d::Oval {
                    axis,
                    center,
                    swing,
                    twist_min,
                    twist_max,
                    ..
                } => (2, [axis, center], [twist_min, twist_max, swing]),
            };
            h.write_u32(u32::from(bone.0) | (kind << 16));
            for v in dirs {
                [v.x, v.y, v.z].into_iter().for_each(|c| h.write_fx(c));
            }
            angles.into_iter().for_each(|a| h.write_u32(a.0));
            if let JointLimit3d::Oval {
                side, side_swing, ..
            } = limit
            {
                [side.x, side.y, side.z]
                    .into_iter()
                    .for_each(|c| h.write_fx(c));
                h.write_u32(side_swing.0);
            }
        }
        for s in &self.straight {
            h.write_u32(u32::from(s.bone.0));
            s.rot
                .components_q30()
                .into_iter()
                .for_each(|c| h.write_i32(c));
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
