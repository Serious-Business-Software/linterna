use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use physics3d::ragdoll::{
    RAGDOLL_DEFAULT_FILTER, RagdollJoint, propose_ragdoll, propose_ragdoll_with,
};
use skel3d::{Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, SkeletonData3d};

fn bone(name: &str, parent: Option<u16>, pos: [i32; 3]) -> BoneData3d {
    BoneData3d {
        name: name.into(),
        parent: parent.map(Bone3dId),
        rest_pos: Vec3Fx::new(
            Fx::ratio(pos[0], 100),
            Fx::ratio(pos[1], 100),
            Fx::ratio(pos[2], 100),
        ),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    }
}

fn humanoid_rig() -> SkeletonData3d {
    SkeletonData3d::new(vec![
        bone("pelvis", None, [0, 90, 0]),
        bone("torso", Some(0), [0, 45, 0]),
        bone("head", Some(1), [0, 35, 0]),
        bone("thigh_l", Some(0), [-14, -5, 0]),
        bone("shin_l", Some(3), [0, -42, 0]),
        bone("foot_l", Some(4), [0, -43, 0]),
        bone("thigh_r", Some(0), [14, -5, 0]),
        bone("shin_r", Some(6), [0, -42, 0]),
        bone("foot_r", Some(7), [0, -43, 0]),
        bone("arm_r", Some(1), [26, 10, 0]),
        bone("forearm_r", Some(9), [0, -30, 0]),
        bone("hand_r", Some(10), [0, -25, 0]),
        bone("socket_helper", Some(11), [0, 0, 0]),
    ])
    .expect("humanoid")
    .bound_at_rest()
    .expect("bound")
}

#[test]
fn propose_builds_valid_ragdoll_for_humanoid_single_and_oriented_chains() {
    let rig = humanoid_rig();
    let def = propose_ragdoll(&rig).expect("propose humanoid");
    assert_eq!(def.validate(&rig), Ok(()));
    assert_eq!(def.filter, RAGDOLL_DEFAULT_FILTER);
    assert!(
        def.body_index(rig.bone_id("socket_helper").unwrap())
            .is_none()
    );
    assert!(def.bodies.len() >= 10, "got {}", def.bodies.len());
    assert!(def.bodies[0].joint.is_none());
    for body in &def.bodies[1..] {
        assert!(body.mass > Fx::ZERO);
        assert!(body.shape.is_valid());
        assert!(
            matches!(
                body.joint,
                Some(RagdollJoint::Hinge {
                    limits: Some(_),
                    ..
                })
            ),
            "expected limited hinge while ball swing limits are absent: {body:?}"
        );
    }

    let single = SkeletonData3d::new(vec![bone("root", None, [0, 0, 0])])
        .expect("single")
        .bound_at_rest()
        .expect("bound");
    let single_def = propose_ragdoll(&single).expect("single def");
    assert_eq!(single_def.validate(&single), Ok(()));
    assert_eq!(single_def.bodies.len(), 1);
    assert!(single_def.bodies[0].joint.is_none());

    // Horizontal chain along +X verifies capsule orientation aligns +Y to +X.
    let horiz = SkeletonData3d::new(vec![
        bone("b0", None, [0, 100, 0]),
        bone("b1", Some(0), [40, 0, 0]),
        bone("b2", Some(1), [40, 0, 0]),
    ])
    .expect("horiz")
    .bound_at_rest()
    .expect("bound");
    let horiz_def = propose_ragdoll(&horiz).expect("horiz def");
    assert_eq!(horiz_def.validate(&horiz), Ok(()));
    let axis = horiz_def.bodies[0].local_rot.rotate(Vec3Fx::Y);
    assert!(
        axis.sub_sat(Vec3Fx::X).length() < Fx::ratio(1, 50),
        "expected capsule Y axis aligned with +X, got {axis:?}"
    );
}

#[test]
fn propose_with_limits_keeps_hinges_and_converts_cones_to_limited_hinges() {
    let rig = humanoid_rig();
    let shin = rig.bone_id("shin_l").unwrap();
    let thigh = rig.bone_id("thigh_l").unwrap();
    let hand = rig.bone_id("hand_r").unwrap();
    let limits = JointLimits3d::new(
        &rig,
        [
            (shin, JointLimit3d::hinge(Vec3Fx::X, -130, 0)),
            (thigh, JointLimit3d::cone(Vec3Fx::Y, 70, 25)),
            (hand, JointLimit3d::oval(Vec3Fx::Y, 55, Vec3Fx::X, 25, 10)),
        ],
    )
    .expect("limits");

    let def = propose_ragdoll_with(&rig, Some(&limits)).expect("propose with limits");
    assert_eq!(def.validate(&rig), Ok(()));

    let shin_body = def.bodies.iter().find(|b| b.bone == shin).expect("shin");
    assert_eq!(
        shin_body.joint,
        Some(RagdollJoint::Hinge {
            axis: Vec3Fx::X,
            limits: Some([Angle::from_degrees(-130), Angle::from_degrees(0)]),
        })
    );

    let thigh_body = def.bodies.iter().find(|b| b.bone == thigh).expect("thigh");
    match thigh_body.joint {
        Some(RagdollJoint::Hinge {
            axis,
            limits: Some([lo, hi]),
        }) => {
            assert_ne!(axis, Vec3Fx::ZERO);
            assert_eq!(lo, Angle::from_degrees(-70));
            assert_eq!(hi, Angle::from_degrees(70));
        }
        other => panic!("expected cone to become limited hinge, got {other:?}"),
    }

    let hand_body = def.bodies.iter().find(|b| b.bone == hand).expect("hand");
    match hand_body.joint {
        Some(RagdollJoint::Hinge {
            limits: Some([lo, hi]),
            ..
        }) => {
            assert_eq!(lo, Angle::from_degrees(-55));
            assert_eq!(hi, Angle::from_degrees(55));
        }
        other => panic!("expected oval to become limited hinge, got {other:?}"),
    }
}
