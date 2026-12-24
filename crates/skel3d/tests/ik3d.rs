mod support;

use fixed::{Angle, Fx, Vec3Fx};
use skel3d::{Bone3dId, LookAtIk3d, TwoBoneIk3d};

#[test]
fn two_bone_ik_clamps_out_of_reach_and_collinear_pole() {
    let rig = support::two_bone_arm_fixture();
    let mut pose = rig.setup_pose_eval();
    let reachable = Vec3Fx::new(Fx::ZERO, Fx::from_int(1), Fx::from_int(-1));
    pose.apply_two_bone_ik(
        &rig,
        &TwoBoneIk3d {
            upper: Bone3dId(0),
            lower: Bone3dId(1),
            effector: Bone3dId(2),
            target_local: reachable,
            pole_local: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::ONE),
            weight: Fx::ONE,
        },
    );
    assert!((pose.world_pos(Bone3dId(2)) - reachable).length() <= Fx::ratio(1, 50));

    pose.apply_two_bone_ik(
        &rig,
        &TwoBoneIk3d {
            upper: Bone3dId(0),
            lower: Bone3dId(1),
            effector: Bone3dId(2),
            target_local: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-5)),
            pole_local: Vec3Fx::ZERO,
            weight: Fx::ONE,
        },
    );
    assert!((pose.world_pos(Bone3dId(2)).z + Fx::from_int(2)).abs() <= Fx::ratio(1, 50));
}

#[test]
fn look_at_ik_reaches_clamps_and_blends() {
    let rig = support::two_bone_arm_fixture();
    let look = |target: Vec3Fx, weight: Fx| {
        let mut pose = rig.setup_pose_eval();
        pose.apply_look_at_ik(
            &rig,
            &LookAtIk3d {
                bone: Bone3dId(0),
                target_local: target,
                max_angle: Angle::from_degrees(60),
                weight,
            },
        );
        pose.world_rot(Bone3dId(0)).rotate(Vec3Fx::NEG_Z)
    };
    let near = |a: Vec3Fx, x: Fx, z: Fx| {
        (a.x - x).abs() <= Fx::ratio(1, 100) && (a.z - z).abs() <= Fx::ratio(1, 100)
    };
    let (sin45, sin60) = (Fx::ratio(7071, 10_000), Fx::ratio(8660, 10_000));
    assert!(near(
        look(
            Vec3Fx::new(Fx::from_int(3), Fx::ZERO, Fx::from_int(-3)),
            Fx::ONE
        ),
        sin45,
        -sin45,
    ));
    let side = Vec3Fx::new(Fx::from_int(3), Fx::ZERO, Fx::ZERO);
    assert!(near(look(side, Fx::ONE), sin60, -Fx::ratio(1, 2)));
    assert!(near(look(side, Fx::ratio(1, 2)), Fx::ratio(1, 2), -sin60,));
    assert_eq!(look(side, Fx::ZERO), Vec3Fx::NEG_Z);
    // 180-degree opposite target turns cleanly by at most max_angle (60 deg) instead of stalling.
    let behind = look(Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(4)), Fx::ONE);
    assert!((behind.z + Fx::ratio(1, 2)).abs() <= Fx::ratio(1, 100));
}

#[test]
fn two_bone_ik_handles_zero_weight_and_coincident_target() {
    let rig = support::two_bone_arm_fixture();
    let rest = rig.setup_pose_eval();
    let mut pose = rest.clone();
    pose.apply_two_bone_ik(
        &rig,
        &TwoBoneIk3d {
            upper: Bone3dId(0),
            lower: Bone3dId(1),
            effector: Bone3dId(2),
            target_local: Vec3Fx::new(Fx::ZERO, Fx::from_int(1), Fx::from_int(-1)),
            pole_local: Vec3Fx::Y,
            weight: Fx::ZERO,
        },
    );
    assert_eq!(pose, rest);

    pose.apply_two_bone_ik(
        &rig,
        &TwoBoneIk3d {
            upper: Bone3dId(0),
            lower: Bone3dId(1),
            effector: Bone3dId(2),
            target_local: Vec3Fx::ZERO,
            pole_local: Vec3Fx::Y,
            weight: Fx::ONE,
        },
    );
    assert!(pose.world_pos(Bone3dId(2)).length() <= Fx::ratio(1, 20));
}
