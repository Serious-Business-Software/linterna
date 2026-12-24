#![allow(dead_code)]

use fixed::{Affine3, QuatFx, Vec3Fx};
use skel3d::{Bone3dId, BoneData3d, Skel3dError, SkeletonData3d};

pub fn cyclic_two_bone_rig() -> Result<SkeletonData3d, Skel3dError> {
    SkeletonData3d::new(vec![
        BoneData3d {
            name: "a".into(),
            parent: Some(Bone3dId(1)),
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
        BoneData3d {
            name: "b".into(),
            parent: Some(Bone3dId(0)),
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
    ])
}

pub fn two_bone_arm_fixture() -> SkeletonData3d {
    SkeletonData3d::new(vec![
        BoneData3d {
            name: "root".into(),
            parent: None,
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
        BoneData3d {
            name: "upper".into(),
            parent: Some(Bone3dId(0)),
            rest_pos: Vec3Fx::NEG_Z,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::from_trs(Vec3Fx::Z, QuatFx::IDENTITY, Vec3Fx::ONE),
        },
        BoneData3d {
            name: "lower".into(),
            parent: Some(Bone3dId(1)),
            rest_pos: Vec3Fx::NEG_Z,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::from_trs(
                Vec3Fx::new(fixed::Fx::ZERO, fixed::Fx::ZERO, fixed::Fx::from_int(2)),
                QuatFx::IDENTITY,
                Vec3Fx::ONE,
            ),
        },
    ])
    .expect("valid two-bone arm fixture")
}
