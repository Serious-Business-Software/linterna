//! The springs of a model's file come with their colliders and with what they feel.

use assets3d::{BodyRules3d, ColliderRule3d, FeelRule3d, JointRules3d, SpringRule3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use skel3d::{
    Bone3dId, BoneData3d, Skel3dError, SkeletonData3d, SpringBone3d, SpringCollider3d,
    SpringFeel3d, SpringRig3d,
};

/// A leg whose joints are listed from the foot up: joint 2 is bone 0, and joint 0 is bone 2.
fn leg() -> SkeletonData3d {
    let bone = |name: &str, parent: Option<u16>| BoneData3d {
        name: name.into(),
        parent: parent.map(Bone3dId),
        rest_pos: Vec3Fx::X,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    let bones = vec![
        bone("hem", Some(1)),
        bone("coat", Some(2)),
        bone("hip", None),
    ];
    SkeletonData3d::new(bones).unwrap()
}

fn rules() -> BodyRules3d {
    let spring = |joint| SpringRule3d {
        joint,
        tail: Vec3Fx::Y,
        hertz: Fx::from_int(5),
        damping: Fx::ratio(1, 2),
        gravity: Fx::ZERO,
        drag: Fx::ONE,
        parent_drag: Fx::ONE,
        max_angle: Angle::from_degrees(25),
        max_twist: Angle::ZERO,
    };
    let ball = ColliderRule3d {
        joint: 2,
        from: Vec3Fx::Z,
        to: Vec3Fx::Z,
        radius: Fx::ratio(1, 4),
        groups: 0b100,
    };
    let thigh = ColliderRule3d {
        to: Vec3Fx::Y,
        groups: 1,
        ..ball
    };
    BodyRules3d {
        joints: JointRules3d {
            joints: 3,
            limits: Vec::new(),
            springs: vec![spring(0), spring(1)],
        },
        colliders: vec![ball, thigh],
        feels: vec![FeelRule3d {
            joint: 0,
            radius: Fx::ratio(1, 50),
            groups: 0b101,
            wind: Fx::ratio(3, 2),
        }],
    }
}

fn plain(rig: &SkeletonData3d) -> SpringRig3d {
    let spring = |name: &str| SpringBone3d {
        tail: Vec3Fx::Y,
        hertz: Fx::from_int(5),
        drag: Fx::ONE,
        max_angle: Angle::from_degrees(25),
        ..SpringBone3d::new(rig.bone_id(name).unwrap())
    };
    SpringRig3d::new(rig, 60, [spring("coat"), spring("hem")]).unwrap()
}

#[test]
fn rules_give_what_the_calls_give() {
    let rig = leg();
    let hip = rig.bone_id("hip").unwrap();
    let quarter = Fx::ratio(1, 4);
    let colliders = [
        SpringCollider3d::sphere(hip, Vec3Fx::Z, quarter).in_groups(0b100),
        SpringCollider3d::capsule(hip, Vec3Fx::Z, Vec3Fx::Y, quarter),
    ];
    let hem = SpringFeel3d {
        bone: rig.bone_id("hem").unwrap(),
        radius: Fx::ratio(1, 50),
        groups: 0b101,
        wind: Fx::ratio(3, 2),
    };
    let wanted = plain(&rig).with_colliders(&rig, colliders).unwrap();
    let wanted = wanted.feeling(&rig, [hem]).unwrap();
    let rules = rules();
    assert_eq!(SpringRig3d::from_rules(&rig, 60, &rules).unwrap(), wanted);
    // The limits and springs alone have none of it.
    let alone = SpringRig3d::from_rules(&rig, 60, &rules.joints).unwrap();
    assert_eq!(alone, plain(&rig));
    assert_ne!(alone, wanted);
}

#[test]
fn colliders_of_another_skeleton_are_refused() {
    let rig = leg();
    let mut other = rules();
    other.joints = JointRules3d {
        joints: 4,
        ..JointRules3d::default()
    };
    other.feels.clear();
    let is = SpringRig3d::from_rules(&rig, 60, &other);
    let (joints, bones) = (4, 3);
    assert_eq!(is, Err(Skel3dError::RulesOfAnother { joints, bones }));
    // Rules that no file has, since the reader refuses them.
    let mut gone = rules();
    gone.colliders[1].joint = 7;
    let is = SpringRig3d::from_rules(&rig, 60, &gone);
    assert!(matches!(is, Err(Skel3dError::BadJoint { .. })), "{is:?}");
    let mut flat = rules();
    flat.colliders[0].radius = Fx::ZERO;
    let is = SpringRig3d::from_rules(&rig, 60, &flat);
    assert!(matches!(is, Err(Skel3dError::BadJoint { .. })), "{is:?}");
}
