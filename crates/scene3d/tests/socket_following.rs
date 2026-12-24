#![cfg(feature = "skel3d")]

use assets3d::Socket3d;
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use scene3d::{Scene3d, Scene3dError, Transform3d};
use skel3d::{Bone3dId, BoneData3d, Skeleton3d, SkeletonData3d};

#[test]
fn attach_to_socket_reparents_and_tracks_animated_bone_pose() {
    let rig = SkeletonData3d::new(vec![
        BoneData3d {
            name: "root".into(),
            parent: None,
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
        BoneData3d {
            name: "hand".into(),
            parent: Some(Bone3dId(0)),
            rest_pos: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-1)),
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
    ])
    .expect("valid rig")
    .with_sockets(vec![Socket3d {
        name: "hand_r".into(),
        bone: Some(1),
        local_pos: Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 2), Fx::ZERO),
        local_rot: QuatFx::IDENTITY,
    }]);

    let mut scene = Scene3d::new(WorldPos3::ORIGIN);
    let hero_rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN);
    let hero = scene
        .spawn(
            "hero",
            Transform3d {
                pos: Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::ZERO),
                rot: hero_rot,
                scale: Vec3Fx::ONE,
            },
        )
        .expect("spawn hero");
    let sword = scene
        .spawn("sword", Transform3d::IDENTITY)
        .expect("spawn sword");

    let mut skel = Skeleton3d::new();
    assert!(
        !scene
            .attach_to_socket(sword, hero, &skel, &rig, "missing")
            .expect("missing socket returns false")
    );
    assert!(matches!(
        scene.attach_to_socket(scene3d::Node3dId(999), hero, &skel, &rig, "hand_r"),
        Err(Scene3dError::UnknownNode(_))
    ));

    let mut pose = rig.setup_pose_eval();
    pose.local[0].rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN);
    skel.set_pose_override(Some(pose));

    assert!(
        scene
            .attach_to_socket(sword, hero, &skel, &rig, "hand_r")
            .expect("attach")
    );
    assert_eq!(scene.node(sword).and_then(|n| n.parent), Some(hero));

    let (hp, hr, _) = scene.world_pose(hero).expect("hero world pose");
    let expected = skel
        .socket_world_pose(&rig, Pose3d { pos: hp, rot: hr }, "hand_r")
        .expect("socket");
    let (sp, sr, _) = scene.world_pose(sword).expect("sword world pose");
    let delta = WorldPos3::ORIGIN.delta_raw(sp);
    let exp_delta = WorldPos3::ORIGIN.delta_raw(expected.pos);
    for axis in 0..3 {
        assert!((delta[axis] - exp_delta[axis]).abs() <= 64);
    }
    assert!(
        (sr.rotate(Vec3Fx::NEG_Z) - expected.rot.rotate(Vec3Fx::NEG_Z)).length()
            <= Fx::ratio(1, 100)
    );

    let mut pose2 = rig.setup_pose_eval();
    pose2.local[0].rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::HALF_TURN);
    skel.set_pose_override(Some(pose2));
    assert!(
        scene
            .attach_to_socket(sword, hero, &skel, &rig, "hand_r")
            .expect("re-attach")
    );
    let expected2 = skel
        .socket_world_pose(&rig, Pose3d { pos: hp, rot: hr }, "hand_r")
        .expect("socket2");
    let (sp2, sr2, _) = scene.world_pose(sword).expect("sword2");
    let delta2 = WorldPos3::ORIGIN.delta_raw(sp2);
    let exp2 = WorldPos3::ORIGIN.delta_raw(expected2.pos);
    for axis in 0..3 {
        assert!((delta2[axis] - exp2[axis]).abs() <= 64);
    }
    assert!(
        (sr2.rotate(Vec3Fx::NEG_Z) - expected2.rot.rotate(Vec3Fx::NEG_Z)).length()
            <= Fx::ratio(1, 100)
    );
}
