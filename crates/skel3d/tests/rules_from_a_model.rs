//! A game builds its limits and springs from what the model's file says, in two calls.

use assets3d::{JointRules3d, LimitKind3d, LimitRule3d, ModelAsset3d, RuleFrom3d, SpringRule3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, Skel3dError, SkeletonData3d, SpringBone3d,
    SpringRig3d, SpringState3d,
};

fn degrees(d: i32) -> Angle {
    Angle::from_degrees(d)
}

/// An arm whose joints are listed from the hand up: joint 2 is bone 0, and joint 0 is bone 2.
fn arm() -> SkeletonData3d {
    let bone = |name: &str, parent: Option<u16>| BoneData3d {
        name: name.into(),
        parent: parent.map(Bone3dId),
        rest_pos: Vec3Fx::X,
        rest_rot: QuatFx::from_axis_angle(Vec3Fx::Z, degrees(35)),
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    let bones = vec![
        bone("hand", Some(1)),
        bone("fore", Some(2)),
        bone("upper", None),
    ];
    SkeletonData3d::new(bones).unwrap()
}

fn rules() -> JointRules3d {
    let cone = |side| LimitKind3d::Cone {
        axis: Vec3Fx::X,
        center: Vec3Fx::Y,
        swing: degrees(66),
        side,
        twist_min: degrees(-20),
        twist_max: degrees(30),
    };
    let hinge = LimitKind3d::Hinge {
        axis: Vec3Fx::Z,
        min: degrees(0),
        max: degrees(150),
    };
    let limit = |joint, from, kind| LimitRule3d { joint, from, kind };
    let rotation = QuatFx::from_axis_angle(Vec3Fx::Y, degrees(12));
    let spring = |joint, hertz| SpringRule3d {
        joint,
        tail: Vec3Fx::Y,
        hertz: Fx::from_int(hertz),
        damping: Fx::ratio(3, 10),
        gravity: Fx::from_int(-9),
        drag: Fx::ratio(3, 4),
        parent_drag: Fx::ratio(1, 8),
        max_angle: degrees(25),
        max_twist: degrees(15),
    };
    JointRules3d {
        joints: 3,
        limits: vec![
            limit(0, RuleFrom3d::Rest, cone(Some((Vec3Fx::Z, degrees(30))))),
            limit(1, RuleFrom3d::Straight(Vec3Fx::ZERO), hinge),
            limit(2, RuleFrom3d::Rotation(rotation), cone(None)),
        ],
        springs: vec![spring(0, 8), spring(1, 5)],
    }
}

#[test]
fn rules_give_what_the_constructors_give() {
    let rig = arm();
    let [upper, fore, hand] = ["upper", "fore", "hand"].map(|n| rig.bone_id(n).unwrap());
    assert_eq!([upper, fore, hand].map(|b| b.0), [0, 1, 2]);
    let (twist_min, twist_max) = (degrees(-20), degrees(30));
    let (axis, center, swing) = (Vec3Fx::X, Vec3Fx::Y, degrees(66));
    let shoulder = JointLimit3d::SwingTwist {
        axis,
        center,
        swing,
        twist_min,
        twist_max,
    };
    let wrist = JointLimit3d::Oval {
        axis,
        center,
        side: Vec3Fx::Z,
        swing,
        side_swing: degrees(30),
        twist_min,
        twist_max,
    };
    let elbow = JointLimit3d::hinge(Vec3Fx::Z, 0, 150);
    let limits = JointLimits3d::new(&rig, [(upper, shoulder), (fore, elbow), (hand, wrist)]);
    let limits = limits.unwrap().straight_along(&rig, fore, Vec3Fx::ZERO);
    let rotation = QuatFx::from_axis_angle(Vec3Fx::Y, degrees(12));
    let limits = limits.unwrap().counted_from(upper, rotation).unwrap();
    assert_eq!(JointLimits3d::from_rules(&rig, &rules()).unwrap(), limits);

    let spring = |bone, hertz| SpringBone3d {
        bone,
        tail: Vec3Fx::Y,
        hertz: Fx::from_int(hertz),
        damping: Fx::ratio(3, 10),
        gravity: Fx::from_int(-9),
        max_angle: degrees(25),
        drag: Fx::ratio(3, 4),
        parent_drag: Fx::ratio(1, 8),
        max_twist: degrees(15),
    };
    let springs = SpringRig3d::new(&rig, 60, [spring(hand, 8), spring(fore, 5)]).unwrap();
    assert_eq!(
        SpringRig3d::from_rules(&rig, 60, &rules()).unwrap(),
        springs
    );
    let faster = SpringRig3d::from_rules(&rig, 120, &rules()).unwrap();
    assert_ne!(faster, springs);
}

#[test]
fn a_model_without_rules_has_limits_and_springs_that_do_nothing() {
    let (rig, none) = (arm(), JointRules3d::default());
    let limits = JointLimits3d::from_rules(&rig, &none).unwrap();
    let springs = SpringRig3d::from_rules(&rig, 60, &none).unwrap();
    assert_eq!(limits, JointLimits3d::default());
    let mut pose = rig.setup_pose_eval();
    pose.local[1].rot = QuatFx::from_axis_angle(Vec3Fx::Y, degrees(170));
    let given = pose.clone();
    let root = Pose3d {
        pos: WorldPos3::ORIGIN,
        rot: QuatFx::IDENTITY,
    };
    springs.step(&mut SpringState3d::new(), root, &mut pose);
    limits.clamp(&rig, &mut pose);
    assert_eq!(pose, given);
}

#[test]
fn rules_of_another_skeleton_and_hinges_without_a_straight_are_refused() {
    let rig = arm();
    for joints in [2, 4] {
        let other = JointRules3d { joints, ..rules() };
        let (bones, wanted) = (3, Skel3dError::RulesOfAnother { joints, bones: 3 });
        assert_eq!(rig.bones().len(), bones);
        assert_eq!(JointLimits3d::from_rules(&rig, &other).unwrap_err(), wanted);
        assert_eq!(
            SpringRig3d::from_rules(&rig, 60, &other).unwrap_err(),
            wanted
        );
    }
    let mut along = rules();
    along.limits[1].from = RuleFrom3d::Straight(Vec3Fx::Z);
    match JointLimits3d::from_rules(&rig, &along) {
        Err(Skel3dError::BadJoint { bone, .. }) => assert_eq!(bone, Bone3dId(1)),
        other => panic!("{other:?}"),
    }
    // Rules that a program made up may name a joint that is not there.
    let mut far = rules();
    far.springs[1].joint = 3;
    assert!(SpringRig3d::from_rules(&rig, 60, &far).is_err());
    far.limits[2].joint = 9;
    assert!(JointLimits3d::from_rules(&rig, &far).is_err());
}

#[test]
fn an_elbow_from_a_file_goes_from_0_to_150() {
    // The elbow is modelled bent by 113 degrees about x, and the model faces +z, which the import turns.
    let nodes = r#"[{"name": "upper", "children": [1]},
        {"name": "fore", "children": [2], "translation": [0, 1, 0], "rotation": [0.8338858, 0, 0, 0.5519370],
         "extras": {"linterna": {"limit": {"kind": "hinge", "axis": [1, 0, 0], "min": 0, "max": 150, "straight": [0, 0, 0]}}}},
        {"name": "hand", "translation": [0, 1, 0]}]"#;
    let json = format!(
        r#"{{"asset": {{"version": "2.0"}}, "scenes": [{{"nodes": [0]}}], "skins": [{{"joints": [0, 1, 2]}}], "nodes": {nodes}}}"#
    );
    let mut text = json.into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut glb = b"glTF".to_vec();
    for word in [2, 20 + text.len() as u32, text.len() as u32, 0x4E4F_534A] {
        glb.extend(word.to_le_bytes());
    }
    glb.extend(text);

    let model = ModelAsset3d::from_glb_bytes(&glb).unwrap().0;
    let rig = SkeletonData3d::from_model(&model).unwrap();
    let limits = JointLimits3d::from_rules(&rig, &JointRules3d::from_glb(&glb).unwrap()).unwrap();
    // The import turns x round, so a bend that was positive about the file's x is one about -x now.
    let bent = |d: i32| QuatFx::from_axis_angle(Vec3Fx::X.neg(), degrees(d));
    let off = rig.bones()[1]
        .rest_rot
        .angle_between(bent(113))
        .to_degrees_fx();
    assert!(off.abs() < Fx::ratio(1, 100), "{off:?}");
    for (given, wanted) in [(-40, 0), (1, 1), (113, 113), (149, 149), (200, 150)] {
        let mut pose = rig.setup_pose_eval();
        pose.local[1].rot = bent(given);
        limits.clamp(&rig, &mut pose);
        let off = pose.local[1]
            .rot
            .angle_between(bent(wanted))
            .to_degrees_fx();
        assert!(off.abs() < Fx::ratio(1, 30), "{given}: {off:?}");
    }
}
