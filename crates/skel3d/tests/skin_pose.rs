//! The matrices of a character's joints, for a cloud of splats that moves with it: the same that a mesh gets.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::d3::{DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Pose3d};
use skel3d::{Bone3dId, BoneData3d, Skeleton3d, SkeletonData3d};

static PACK: ModelPack = ModelPack { blobs: &[] };

fn up(y: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ZERO, Fx::from_int(y), Fx::ZERO)
}

/// Two bones, the second 2 above the first, in a file that is 3 too high.
fn rig() -> SkeletonData3d {
    let bone = |parent, y, back| BoneData3d {
        name: format!("bone{y}"),
        parent,
        rest_pos: up(y),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::from_trs(up(back), QuatFx::IDENTITY, Vec3Fx::ONE),
    };
    let bones = vec![bone(None, 0, 0), bone(Some(Bone3dId(0)), 2, -2)];
    let root = Affine3::from_trs(up(3), QuatFx::IDENTITY, Vec3Fx::ONE);
    let rig = SkeletonData3d::new(bones).unwrap();
    rig.with_root_transform(root)
}

fn bent(rig: &SkeletonData3d) -> Skeleton3d {
    let mut skeleton = Skeleton3d::new();
    let mut pose = skeleton.evaluate(rig);
    pose.local[1].rot = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(90));
    skeleton.set_pose_override(Some(pose));
    skeleton
}

#[test]
fn a_joint_at_rest_only_has_the_place_of_the_file() {
    let rig = rig();
    let found = Skeleton3d::new().skin_matrices(&rig);
    let rest = Affine3::from_trs(up(3), QuatFx::IDENTITY, Vec3Fx::ONE);
    assert_eq!(found, [rest; 2]);
}

#[test]
fn a_cloud_gets_the_bones_that_a_mesh_gets() {
    let rig = rig();
    let skeleton = bent(&rig);
    let mut list = DrawList3d::new();
    let alone = skeleton.skin_pose(&rig, &mut list);
    let mesh = Mesh3dId {
        pack: &PACK,
        index: 0,
    };
    skeleton.draw(1, Pose3d::default(), Vec3Fx::ONE, mesh, &rig, &mut list);
    let DrawItem3d::SkinnedMesh { skin_pose, .. } = list.items()[0].2 else {
        panic!("a mesh");
    };
    assert_ne!(alone, skin_pose, "each has its own slice");
    assert_eq!(list.skin_slice(alone), list.skin_slice(skin_pose));
    assert_eq!(list.skin_slice(alone), skeleton.skin_matrices(&rig));
    // The upper bone turns about its own foot, 2 above the first one.
    let tip = list.skin_slice(alone)[1].apply(up(4));
    let off = tip
        .add_sat(up(-5))
        .add_sat(Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::ZERO));
    assert!(
        [off.x, off.y, off.z].iter().all(|v| v.raw().abs() < 64),
        "{tip:?}"
    );
}
