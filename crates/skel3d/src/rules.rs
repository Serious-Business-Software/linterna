//! Limits and springs as a model's file has them (joint limits and springs contract, JSP-36).

use crate::data::{Bone3dId, Skel3dError, SkeletonData3d};
use crate::limits::{JointLimit3d, JointLimits3d};
use crate::springs::{SpringBone3d, SpringRig3d};
use assets3d::{JointRules3d, LimitKind3d, RuleFrom3d};

/// Finds the bones of the rules' joints, if they were made for a skeleton like this one.
fn bones<'a>(
    rig: &'a SkeletonData3d,
    rules: &JointRules3d,
) -> Result<impl Fn(u16) -> Result<Bone3dId, Skel3dError> + 'a, Skel3dError> {
    let (joints, bones) = (rules.joints, rig.bones().len());
    if !rules.is_empty() && joints as usize != bones {
        return Err(Skel3dError::RulesOfAnother { joints, bones });
    }
    Ok(move |joint| {
        rig.mapped_bone(joint).ok_or(Skel3dError::BadJoint {
            bone: Bone3dId(joint),
            problem: "is not there, but has a limit or a spring",
        })
    })
}

impl JointLimits3d {
    /// The limits in a model's file. See [`JointRules3d::decode`].
    pub fn from_rules(rig: &SkeletonData3d, rules: &JointRules3d) -> Result<Self, Skel3dError> {
        let bone = bones(rig, rules)?;
        let made = rules.limits.iter().map(|rule| {
            let limit = match rule.kind {
                LimitKind3d::Hinge { axis, min, max } => JointLimit3d::Hinge { axis, min, max },
                LimitKind3d::Cone {
                    axis,
                    center,
                    swing,
                    side: None,
                    twist_min,
                    twist_max,
                } => JointLimit3d::SwingTwist {
                    axis,
                    center,
                    swing,
                    twist_min,
                    twist_max,
                },
                LimitKind3d::Cone {
                    axis,
                    center,
                    swing,
                    side: Some((side, side_swing)),
                    twist_min,
                    twist_max,
                } => JointLimit3d::Oval {
                    axis,
                    center,
                    side,
                    swing,
                    side_swing,
                    twist_min,
                    twist_max,
                },
            };
            Ok((bone(rule.joint)?, limit))
        });
        let limits = Self::new(rig, made.collect::<Result<Vec<_>, Skel3dError>>()?)?;
        rules.limits.iter().try_fold(limits, |limits, rule| {
            let bone = bone(rule.joint)?;
            match rule.from {
                RuleFrom3d::Rest => Ok(limits),
                RuleFrom3d::Rotation(rotation) => limits.counted_from(bone, rotation),
                RuleFrom3d::Straight(way) => limits.straight_along(rig, bone, way),
            }
        })
    }
}

impl SpringRig3d {
    /// The springs in a model's file, for a game of `tick_rate`. See [`JointRules3d::decode`].
    pub fn from_rules(
        rig: &SkeletonData3d,
        tick_rate: u32,
        rules: &JointRules3d,
    ) -> Result<Self, Skel3dError> {
        let bone = bones(rig, rules)?;
        let made = rules.springs.iter().map(|rule| {
            Ok(SpringBone3d {
                bone: bone(rule.joint)?,
                tail: rule.tail,
                hertz: rule.hertz,
                damping: rule.damping,
                gravity: rule.gravity,
                max_angle: rule.max_angle,
                drag: rule.drag,
                parent_drag: rule.parent_drag,
                max_twist: rule.max_twist,
            })
        });
        Self::new(
            rig,
            tick_rate,
            made.collect::<Result<Vec<_>, Skel3dError>>()?,
        )
    }
}
