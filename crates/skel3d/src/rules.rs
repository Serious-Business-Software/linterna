//! Limits, springs and colliders as a model's file has them (joint limits and springs contract, JSP-36 and JSP-49).

use crate::collide::{SpringCollider3d, SpringFeel3d};
use crate::data::{Bone3dId, Skel3dError, SkeletonData3d};
use crate::limits::{JointLimit3d, JointLimits3d};
use crate::springs::{SpringBone3d, SpringRig3d};
use assets3d::{JointRules3d, LimitKind3d, RuleFrom3d, RulesView3d};

/// Finds the bones of the rules' joints, if they were made for a skeleton like this one.
fn bones<'a>(
    rig: &'a SkeletonData3d,
    rules: RulesView3d<'_>,
) -> Result<impl Fn(u16) -> Result<Bone3dId, Skel3dError> + 'a, Skel3dError> {
    let (joints, bones) = (rules.joints.joints, rig.bones().len());
    if !rules.is_empty() && joints as usize != bones {
        return Err(Skel3dError::RulesOfAnother { joints, bones });
    }
    Ok(move |joint| {
        rig.mapped_bone(joint).ok_or(Skel3dError::BadJoint {
            bone: Bone3dId(joint),
            problem: "is not there, but has a limit, a spring or a collider",
        })
    })
}

impl JointLimits3d {
    /// The limits in a model's file. See [`JointRules3d::decode`].
    pub fn from_rules(rig: &SkeletonData3d, rules: &JointRules3d) -> Result<Self, Skel3dError> {
        let bone = bones(rig, rules.into())?;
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
    /// The springs in a model's file, for a game of `tick_rate`. A `&BodyRules3d` gives them their colliders and what they
    /// feel, and a `&JointRules3d` has none of that. See [`BodyRules3d::decode`].
    ///
    /// [`BodyRules3d::decode`]: assets3d::BodyRules3d::decode
    pub fn from_rules<'a>(
        rig: &SkeletonData3d,
        tick_rate: u32,
        rules: impl Into<RulesView3d<'a>>,
    ) -> Result<Self, Skel3dError> {
        let rules = rules.into();
        let bone = bones(rig, rules)?;
        let colliders = rules.colliders.iter().map(|rule| {
            Ok(SpringCollider3d {
                bone: bone(rule.joint)?,
                from: rule.from,
                to: rule.to,
                radius: rule.radius,
                groups: rule.groups,
            })
        });
        let feels = rules.feels.iter().map(|rule| {
            Ok(SpringFeel3d {
                bone: bone(rule.joint)?,
                radius: rule.radius,
                groups: rule.groups,
                wind: rule.wind,
            })
        });
        let colliders = colliders.collect::<Result<Vec<_>, Skel3dError>>()?;
        let feels = feels.collect::<Result<Vec<_>, Skel3dError>>()?;
        let made = rules.joints.springs.iter().map(|rule| {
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
        )?
        .with_colliders(rig, colliders)?
        .feeling(rig, feels)
    }
}
