//! A skeleton made in code fits a mesh that was made around its pose at rest, without a matrix written by hand.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use skel3d::{Bone3dId, BoneData3d, Skel3dError, SkeletonData3d};

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

fn bone(parent: Option<u16>, at: Vec3Fx, degrees: i32, scale: Vec3Fx) -> BoneData3d {
    BoneData3d {
        name: String::new(),
        parent: parent.map(Bone3dId),
        rest_pos: at,
        rest_rot: QuatFx::from_axis_angle(v(3, 10, 5), Angle::from_degrees(degrees)),
        rest_scale: scale,
        inverse_bind: Affine3::IDENTITY,
    }
}

/// How far a place moves, in 65,536 parts of a unit.
fn moved(by: Affine3, from: Vec3Fx) -> i32 {
    let to = by.apply(from).sub_sat(from);
    [to.x, to.y, to.z].iter().map(|n| n.0.abs()).max().unwrap()
}

#[test]
fn nothing_moves_at_rest_and_a_bone_turns_around_itself() {
    let bones = vec![
        bone(None, v(10, 20, 0), 30, Vec3Fx::ONE),
        bone(Some(0), v(0, 10, 3), -70, v(20, 10, 5)),
        bone(Some(1), v(4, 10, 0), 45, Vec3Fx::ONE),
    ];
    let mut rig = SkeletonData3d::new(bones).unwrap().bound_at_rest().unwrap();
    let rest = rig.setup_world_transforms();
    let corners = [v(0, 0, 0), v(30, -20, 10), v(-15, 40, 25)];
    for skin in rig.skinning_matrices(&rest) {
        for corner in corners {
            assert!(moved(skin, corner) < 40, "{}", moved(skin, corner));
        }
    }
    // Turned about its own joint, the last bone keeps that in place and moves what is away from it.
    let turn = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(90));
    let mut posed = rest.clone();
    posed[2] = rest[2].then(Affine3::from_trs(Vec3Fx::ZERO, turn, Vec3Fx::ONE));
    let skin = rig.skinning_matrices(&posed)[2];
    let joint = rest[2].translation;
    assert!(moved(skin, joint) < 40);
    assert!(moved(skin, joint.add_sat(v(0, 10, 0))) > 20_000);
    // Doing it again changes nothing.
    let once = rig.clone();
    rig = rig.bound_at_rest().unwrap();
    assert_eq!(rig, once);
}

#[test]
fn a_flat_bone_is_named() {
    let bones = vec![
        bone(None, Vec3Fx::ZERO, 0, Vec3Fx::ONE),
        bone(Some(0), Vec3Fx::Y, 0, v(10, 0, 10)),
    ];
    let error = SkeletonData3d::new(bones).unwrap().bound_at_rest();
    assert_eq!(error, Err(Skel3dError::FlatBone { bone: 1 }));
}
