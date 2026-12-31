//! Limits that count from a straight joint and not from the bone's pose at rest (JSP-21 to JSP-23).

use crate::data::{Bone3dId, Skel3dError, SkeletonData3d};
use crate::limits::JointLimits3d;
use crate::q30::{self, Dir};
use crate::springs::bone_end;
use fixed::{QuatFx, Vec3Fx};
use serde::{Deserialize, Serialize};

/// The rotation of a bone at which its limit counts 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Straight {
    pub bone: Bone3dId,
    #[serde(with = "game::serde_quat")]
    pub rot: QuatFx,
}

fn wrong<T>(bone: Bone3dId, problem: &'static str) -> Result<T, Skel3dError> {
    Err(Skel3dError::BadJoint { bone, problem })
}

/// The part of `v` that is square to `axis`, as a direction. Nothing if `v` is within a degree of it.
fn square_part(v: Dir, axis: Dir) -> Option<Dir> {
    let along = q30::dot(v, axis);
    let off: [i64; 3] =
        std::array::from_fn(|i| i64::from(v[i]) - ((i64::from(axis[i]) * along) >> 30));
    q30::unit(off).filter(|_| off.iter().any(|c| c.abs() > q30::ONE / 64))
}

impl JointLimits3d {
    /// Counts the limit of `bone` from `rotation`, which is a rotation in its parent as [`BoneData3d::rest_rot`] is, and
    /// not from its rest. The limit's directions are then the bone's own axes in that pose.
    ///
    /// [`BoneData3d::rest_rot`]: crate::BoneData3d::rest_rot
    pub fn counted_from(mut self, bone: Bone3dId, rotation: QuatFx) -> Result<Self, Skel3dError> {
        if self.get(bone).is_none() {
            return wrong(bone, "has no limit that could count from there");
        }
        let rot = rotation;
        match self.straight.binary_search_by_key(&bone, |s| s.bone) {
            Ok(at) => self.straight[at].rot = rot,
            Err(at) => self.straight.insert(at, Straight { bone, rot }),
        }
        Ok(self)
    }

    /// Counts the limit of `bone` from where the bone points along `way`, a direction in its parent's axes. So an elbow
    /// that was modelled bent can have the range 0 to 150. `ZERO` is the way from the parent's start to the bone's, which
    /// for a forearm is the upper arm.
    ///
    /// A bone with a hinge is turned about it from its rest until it points as near to `way` as it can, and runs to its
    /// first child, as a spring does. One with a cone is turned the shortest way that brings the cone's axis there.
    pub fn straight_along(
        self,
        rig: &SkeletonData3d,
        bone: Bone3dId,
        way: Vec3Fx,
    ) -> Result<Self, Skel3dError> {
        let (Some(limit), Some(data)) = (self.get(bone), rig.bones().get(usize::from(bone.0)))
        else {
            return wrong(bone, "has no limit that could count from there");
        };
        let way = if way == Vec3Fx::ZERO {
            data.rest_pos
        } else {
            way
        };
        let Some(way) = q30::of(way) else {
            return wrong(
                bone,
                "starts where its parent does, so it needs a direction",
            );
        };
        let rest = data.rest_rot;
        let rot = if let Some((axis, _)) = limit.as_hinge() {
            let hinge = q30::rotate(rest, axis);
            let points = q30::of(bone_end(rig, bone)).map(|d| q30::rotate(rest, d));
            let across = points.and_then(|d| square_part(d, hinge));
            let (Some(from), Some(to)) = (across, square_part(way, hinge)) else {
                return wrong(bone, "runs along its hinge, or is to be straight along it");
            };
            let angle = i64::from(q30::angle(from, to).0);
            let back = q30::cross(from, to)
                .iter()
                .zip(hinge)
                .map(|(&c, h)| i128::from(c) * i128::from(h))
                .sum::<i128>()
                < 0;
            rest.mul(q30::about(axis, if back { -angle } else { angle }))
        } else {
            let axis = limit.length_axis().unwrap_or(way);
            q30::turn_between(q30::rotate(rest, axis), way).mul(rest)
        };
        self.counted_from(bone, rot)
    }
}
