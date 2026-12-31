//! Limits, springs, colliders and cloth as a model's file has them (joint limits and springs contract, JSP-36 and JSP-49, and
//! cloth contract, CLO-33).

use crate::cloth::{ClothFeel3d, ClothRig3d, ClothRow3d, ClothSheet3d, MOST_BONES, bad};
use crate::collide::{SpringCollider3d, SpringFeel3d};
use crate::data::{Bone3dId, Skel3dError, SkeletonData3d};
use crate::limits::{JointLimit3d, JointLimits3d};
use crate::springs::{SpringBone3d, SpringRig3d, bone_end};
use assets3d::{
    BodyRules3d, ClothFeelRule3d, ClothRowRule3d, ClothRules3d, JointRules3d, LimitKind3d,
    RuleFrom3d, RulesView3d,
};
use fixed::Vec3Fx;

/// Finds the bones of the rules' joints, if they were made for a skeleton like this one.
fn bones<'a>(
    rig: &'a SkeletonData3d,
    rules: RulesView3d<'_>,
) -> Result<impl Fn(u16) -> Result<Bone3dId, Skel3dError> + 'a, Skel3dError> {
    made_for(rig, rules.joints.joints, rules.is_empty())?;
    Ok(move |joint| {
        rig.mapped_bone(joint).ok_or(Skel3dError::BadJoint {
            bone: Bone3dId(joint),
            problem: "is not there, but has a limit, a spring or a collider",
        })
    })
}

/// Refuses rules, unless there are none, that are for a skeleton with another number of joints.
fn made_for(rig: &SkeletonData3d, joints: u32, none: bool) -> Result<(), Skel3dError> {
    let bones = rig.bones().len();
    if !none && joints as usize != bones {
        return Err(Skel3dError::RulesOfAnother { joints, bones });
    }
    Ok(())
}

fn colliders(
    rules: RulesView3d<'_>,
    bone: impl Fn(u16) -> Result<Bone3dId, Skel3dError>,
) -> Result<Vec<SpringCollider3d>, Skel3dError> {
    let made = rules.colliders.iter().map(|rule| {
        Ok(SpringCollider3d {
            bone: bone(rule.joint)?,
            from: rule.from,
            to: rule.to,
            radius: rule.radius,
            groups: rule.groups,
        })
    });
    made.collect()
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
        let colliders = colliders(rules, &bone)?;
        let feels = rules.feels.iter().map(|rule| {
            Ok(SpringFeel3d {
                bone: bone(rule.joint)?,
                radius: rule.radius,
                groups: rule.groups,
                wind: rule.wind,
            })
        });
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

impl ClothRig3d {
    /// The cloth in a model's file, for a game of `tick_rate`, with the colliders that the file has for springs and cloth alike.
    /// See [`ClothRules3d::decode`] and [`BodyRules3d::decode`]. A model without cloth gives a rig that does nothing.
    pub fn from_rules(
        rig: &SkeletonData3d,
        tick_rate: u32,
        cloth: &ClothRules3d,
        body: &BodyRules3d,
    ) -> Result<Self, Skel3dError> {
        made_for(rig, cloth.joints, cloth.is_empty())?;
        let body = RulesView3d::from(body);
        let colliders = colliders(body, bones(rig, body)?)?;
        let sheets = cloth.sheets.iter().map(|sheet| {
            let rows = sheet.rows.iter().map(|rule| row(rig, rule));
            Ok(ClothSheet3d {
                rows: rows.collect::<Result<_, Skel3dError>>()?,
                closed: sheet.closed,
                feel: feel(&sheet.feel),
            })
        });
        let sheets = sheets.collect::<Result<_, Skel3dError>>()?;
        Self::new(rig, tick_rate, sheets)?.with_colliders(rig, colliders)
    }
}

/// The bones from the first of the row to the last, which are found by going up.
fn row(rig: &SkeletonData3d, rule: &ClothRowRule3d) -> Result<ClothRow3d, Skel3dError> {
    let bone = |joint| match rig.mapped_bone(joint) {
        Some(bone) => Ok(bone),
        None => bad(Bone3dId(joint), "is not there, but is in a cloth"),
    };
    let (first, last) = (bone(rule.first)?, bone(rule.last)?);
    let up = |b: &Bone3dId| rig.bones()[usize::from(b.0)].parent;
    let way = std::iter::successors(Some(last), up).take(MOST_BONES);
    let mut bones: Vec<Bone3dId> = way.collect();
    let Some(top) = bones.iter().position(|&b| b == first) else {
        return bad(
            last,
            "ends a row of cloth and is not one of the 16 bones from its first down",
        );
    };
    bones.truncate(top + 1);
    bones.reverse();
    let tail = match rule.tail {
        Vec3Fx::ZERO => bone_end(rig, last),
        given => given,
    };
    let out = rule.out;
    Ok(ClothRow3d { bones, tail, out })
}

fn feel(rule: &ClothFeelRule3d) -> ClothFeel3d {
    ClothFeel3d {
        hertz: rule.hertz,
        damping: rule.damping,
        gravity: rule.gravity,
        drag: rule.drag,
        wind: rule.wind,
        radius: rule.radius,
        groups: rule.groups,
        back: rule.back,
        bend: rule.bend,
        swing: rule.swing,
        fold: rule.fold,
        give: rule.give,
        shear: rule.shear,
    }
}
