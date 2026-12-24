#![cfg(feature = "skel3d")]

use assets3d::Socket3d;
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use scene3d::{Scene3d, Transform3d};
use skel3d::{Bone3dId, BoneData3d, Skeleton3d, SkeletonData3d};

fn build_rig_and_skel() -> (SkeletonData3d, Skeleton3d, Vec3Fx) {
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
        local_rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN),
    }]);

    let mut skel = Skeleton3d::new();
    let mut pose = rig.setup_pose_eval();
    pose.local[0].rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN);
    skel.set_pose_override(Some(pose));

    let model_sock = skel
        .socket_world_pose(
            &rig,
            Pose3d {
                pos: WorldPos3::ORIGIN,
                rot: QuatFx::IDENTITY,
            },
            "hand_r",
        )
        .expect("socket");
    let raw = WorldPos3::ORIGIN.delta_raw(model_sock.pos);
    let model_sock_pos = Vec3Fx::new(Fx(raw[0] as i32), Fx(raw[1] as i32), Fx(raw[2] as i32));
    (rig, skel, model_sock_pos)
}

#[test]
fn attach_to_socket_applies_uniform_and_non_uniform_model_scale() {
    let (rig, skel, model_sock_pos) = build_rig_and_skel();
    let mut scene = Scene3d::new(WorldPos3::ORIGIN);

    // Uniform scale 2, moved and rotated.
    let hero_u = scene
        .spawn(
            "hero_uniform",
            Transform3d {
                pos: Vec3Fx::new(Fx::from_int(5), Fx::from_int(1), Fx::from_int(-2)),
                rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN),
                scale: Vec3Fx::splat(Fx::from_int(2)),
            },
        )
        .expect("spawn hero_uniform");
    let item_u = scene
        .spawn("item_uniform", Transform3d::IDENTITY)
        .expect("spawn item_uniform");
    assert!(
        scene
            .attach_to_socket(item_u, hero_u, &skel, &rig, "hand_r")
            .expect("attach uniform")
    );
    let exp_u = scene
        .world_affine(hero_u)
        .expect("hero_u affine")
        .apply(model_sock_pos);
    let (pos_u, _, _) = scene.world_pose(item_u).expect("item_u world pose");
    let got_u = WorldPos3::ORIGIN.delta_raw(pos_u);
    assert_eq!(
        got_u,
        [
            i64::from(exp_u.x.0),
            i64::from(exp_u.y.0),
            i64::from(exp_u.z.0)
        ]
    );

    // Non-uniform scale (2, 3, 1), moved and rotated.
    let hero_n = scene
        .spawn(
            "hero_non_uniform",
            Transform3d {
                pos: Vec3Fx::new(Fx::from_int(-3), Fx::from_int(2), Fx::from_int(4)),
                rot: QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(30)),
                scale: Vec3Fx::new(Fx::from_int(2), Fx::from_int(3), Fx::ONE),
            },
        )
        .expect("spawn hero_non_uniform");
    let item_n = scene
        .spawn("item_non_uniform", Transform3d::IDENTITY)
        .expect("spawn item_non_uniform");
    assert!(
        scene
            .attach_to_socket(item_n, hero_n, &skel, &rig, "hand_r")
            .expect("attach non-uniform")
    );
    let exp_n = scene
        .world_affine(hero_n)
        .expect("hero_n affine")
        .apply(model_sock_pos);
    let (pos_n, _, _) = scene.world_pose(item_n).expect("item_n world pose");
    let got_n = WorldPos3::ORIGIN.delta_raw(pos_n);
    assert_eq!(
        got_n,
        [
            i64::from(exp_n.x.0),
            i64::from(exp_n.y.0),
            i64::from(exp_n.z.0)
        ]
    );
}
