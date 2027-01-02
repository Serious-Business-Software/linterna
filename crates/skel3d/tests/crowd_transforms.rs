//! Many colliders and many skins are placed in one go, with the numbers that each bone has by itself.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::d3::{DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Pose3d};
use skel3d::{
    Bone3dId, BoneData3d, Pose3dEval, Skeleton3d, SkeletonData3d, SpringCollider3d, SpringRig3d,
};

static PACK: ModelPack = ModelPack { blobs: &[] };

fn turn(degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(degrees))
}

fn root() -> Affine3 {
    Affine3::from_trs(Vec3Fx::Y, turn(13), Vec3Fx::ONE)
}

/// 32 bones that branch, each turned, moved and resized, so that every other order of joining them rounds differently.
fn rig() -> SkeletonData3d {
    let bones = (0..32u16)
        .map(|i| BoneData3d {
            name: format!("b{i}"),
            parent: i.checked_sub(1).map(|p| Bone3dId(p / 2)),
            rest_pos: Vec3Fx::Z * Fx::ratio(i32::from(i), 31),
            rest_rot: turn(i32::from(i) - 12),
            rest_scale: Vec3Fx::new(Fx::ONE, Fx::ratio(7, 8), Fx::ONE),
            inverse_bind: Affine3::from_trs(Vec3Fx::Y, turn(4), Vec3Fx::ONE),
        })
        .collect();
    let rig = SkeletonData3d::new(bones).unwrap();
    rig.with_root_transform(root())
}

/// Places all the colliders together, and then each of them alone, which walks up from its own bone.
fn placed_together_and_alone(rig: &SkeletonData3d, pose: &Pose3dEval) {
    let colliders = [2, 4, 4, 7, 13, 19, 26, 31]
        .map(|i| SpringCollider3d::capsule(Bone3dId(i), Vec3Fx::X, Vec3Fx::Y, Fx::ONE));
    let place = |set: &[SpringCollider3d]| {
        let springs = SpringRig3d::new(rig, 60, []).unwrap();
        let springs = springs.with_colliders(rig, set.iter().copied()).unwrap();
        let placed = springs.colliders_in_world(rig, Pose3d::default(), pose);
        placed.collect::<Vec<_>>()
    };
    let alone: Vec<_> = colliders.iter().flat_map(|c| place(&[*c])).collect();
    assert_eq!(alone.len(), 8);
    assert_eq!(place(&colliders), alone);
}

#[test]
fn colliders_are_where_their_bones_are() {
    let rig = rig();
    placed_together_and_alone(&rig, &Skeleton3d::new().evaluate(&rig));
}

/// Only a broken save has a bone before its parent.
#[test]
fn colliders_of_a_broken_save_are_placed_bone_by_bone() {
    let rig = rig();
    let mut saved = serde_json::to_value(Skeleton3d::new().evaluate(&rig)).unwrap();
    saved["parents"][7] = 20.into();
    saved["parents"][19] = 500.into();
    let pose: Pose3dEval = serde_json::from_value(saved).unwrap();
    placed_together_and_alone(&rig, &pose);
}

#[test]
fn a_skin_goes_behind_what_the_list_has() {
    let rig = rig();
    let mut list = DrawList3d::new();
    let first = list.alloc_skin_pose(&[root()]);
    let next = Skeleton3d::new().skin_pose(&rig, &mut list);
    let expected = rig.skinning_matrices(&rig.setup_world_transforms());
    assert_eq!(list.skin_slice(first), [root()]);
    assert_eq!(list.skin_slice(next), expected);
    assert_eq!(Skeleton3d::new().skin_matrices(&rig), expected);
}

/// A pose that is set by hand is drawn without a copy, unless a morph that is set by hand changes it.
#[test]
fn a_pose_and_morphs_set_by_hand_are_both_drawn() {
    let rig = rig();
    let mut body = Skeleton3d::new();
    let mut pose = body.evaluate(&rig);
    pose.local[3].rot = turn(50);
    pose.morphs = vec![Fx::ZERO, Fx::ratio(1, 4)];
    body.set_pose_override(Some(pose));
    let drawn = |body: &Skeleton3d| {
        let mut list = DrawList3d::new();
        let mesh = Mesh3dId {
            pack: &PACK,
            index: 0,
        };
        body.draw(1, Pose3d::default(), Vec3Fx::ONE, mesh, &rig, &mut list);
        let DrawItem3d::SkinnedMesh {
            skin_pose,
            morph_weights,
            ..
        } = list.items()[0].2
        else {
            panic!("a mesh");
        };
        let morphs = list.morph_slice(morph_weights).to_vec();
        (list.skin_slice(skin_pose).to_vec(), morphs)
    };
    let (bones, morphs) = drawn(&body);
    assert_ne!(bones, Skeleton3d::new().skin_matrices(&rig));
    assert!(morphs.contains(&(1, Fx::ratio(1, 4))));
    body.set_morph(0, Fx::ONE);
    let (same, morphs) = drawn(&body);
    assert_eq!(same, bones);
    assert!(morphs.contains(&(0, Fx::ONE)) && morphs.contains(&(1, Fx::ratio(1, 4))));
}
