//! The limits and springs of a model are written as `docs/joint-rules-format.md` says, and nothing else is written.

use assets3d::{
    Asset3dError, JOINT_RULES_TAG, JointRules3d, LimitKind3d, LimitRule3d, RuleFrom3d, SpringRule3d,
};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};

const JOINTS: u32 = 4;

fn degrees(d: i32) -> Angle {
    Angle::from_degrees(d)
}

fn rules() -> JointRules3d {
    let cone = |side| LimitKind3d::Cone {
        axis: Vec3Fx::X,
        center: Vec3Fx::Y,
        swing: degrees(66),
        side,
        twist_min: degrees(-20),
        twist_max: Angle::HALF_TURN,
    };
    JointRules3d {
        joints: JOINTS,
        limits: vec![
            LimitRule3d {
                joint: 0,
                from: RuleFrom3d::Rest,
                kind: cone(None),
            },
            LimitRule3d {
                joint: 1,
                from: RuleFrom3d::Straight(Vec3Fx::ZERO),
                kind: LimitKind3d::Hinge {
                    axis: Vec3Fx::Z,
                    min: degrees(0),
                    max: degrees(150),
                },
            },
            LimitRule3d {
                joint: 3,
                from: RuleFrom3d::Rotation(QuatFx::from_axis_angle(Vec3Fx::Z, degrees(30))),
                kind: cone(Some((Vec3Fx::Z, degrees(30)))),
            },
        ],
        springs: vec![SpringRule3d {
            joint: 2,
            tail: Vec3Fx::X,
            hertz: Fx::from_int(8),
            damping: Fx::ratio(1, 2),
            gravity: Fx::from_int(-10),
            drag: Fx::ratio(1, 4),
            parent_drag: Fx::ONE,
            max_angle: degrees(25),
            max_twist: Angle::HALF_TURN,
        }],
    }
}

/// The chunk of [`rules`], written out from the format page.
fn chunk() -> Vec<u8> {
    let mut out = Vec::new();
    let mut words = |list: &[i32]| list.iter().for_each(|w| out.extend(w.to_le_bytes()));
    let turn = |d: i64| ((d << 32) + 180).div_euclid(360) as i32;
    let one = 1 << 16;
    // Version 1, 4 joints, 3 limits, 1 spring.
    words(&[1, 4, 3, 1]);
    // Joint, kind and where it counts from share a word.
    words(&[1 << 16, 0, 0, 0, 0, one, 0, 0, 0, one, 0, 0, 0, 0]);
    words(&[turn(-20), i32::MIN, turn(66), 0]);
    words(&[1 | 2 << 24, 0, 0, 0, 0, 0, 0, one, 0, 0, 0, 0, 0, 0]);
    words(&[0, turn(150), 0, 0]);
    let [_, _, z, w] = QuatFx::from_axis_angle(Vec3Fx::Z, degrees(30)).components_q30();
    words(&[
        3 | 2 << 16 | 1 << 24,
        0,
        0,
        z,
        w,
        one,
        0,
        0,
        0,
        one,
        0,
        0,
        0,
        one,
    ]);
    words(&[turn(-20), i32::MIN, turn(66), turn(30)]);
    words(&[
        2,
        one,
        0,
        0,
        8 * one,
        one / 2,
        -10 * one,
        one / 4,
        one,
        turn(25),
        i32::MIN,
    ]);
    out
}

#[test]
fn rules_are_the_bytes_of_the_format_page() {
    assert_eq!(rules().encode().unwrap(), chunk());
    assert_eq!(&JOINT_RULES_TAG, b"JNTR");
    assert!(JointRules3d::default().is_empty() && !rules().is_empty());
}

/// Why rules are not written after a change.
fn refused(change: impl Fn(&mut JointRules3d)) -> &'static str {
    let mut rules = rules();
    change(&mut rules);
    match rules.encode() {
        Err(Asset3dError::InvalidL3d(why)) => why,
        other => panic!("{other:?}"),
    }
}

#[test]
fn rules_of_no_joint_or_two_of_one_are_not_written() {
    refused(|r| r.joints = 0);
    refused(|r| r.joints = 3);
    refused(|r| r.joints = 65_537);
    refused(|r| r.limits[1].joint = 0);
    refused(|r| r.limits.swap(0, 1));
    refused(|r| r.springs.push(r.springs[0]));
    refused(|r| r.springs[0].joint = 4);
}

#[test]
fn limits_that_say_nothing_sensible_are_not_written() {
    let limit = |kind| refused(|r| r.limits[0].kind = kind);
    let hinge = |axis, min, max| {
        let [min, max] = [min, max].map(degrees);
        LimitKind3d::Hinge { axis, min, max }
    };
    let length = "a direction of length 0";
    assert_eq!(limit(hinge(Vec3Fx::ZERO, 0, 9)), length);
    let ends = "the lower end is above the upper one";
    assert_eq!(limit(hinge(Vec3Fx::X, 10, 9)), ends);
    assert_eq!(limit(hinge(Vec3Fx::X, 179, -179)), ends);
    let cone = |center, swing, side, twist_min| LimitKind3d::Cone {
        axis: Vec3Fx::X,
        center,
        swing,
        side,
        twist_min: degrees(twist_min),
        twist_max: degrees(5),
    };
    let (swing, wide) = (degrees(9), Angle(0x8000_0001));
    assert_eq!(limit(cone(Vec3Fx::ZERO, swing, None, 0)), length);
    assert_eq!(limit(cone(Vec3Fx::Y, swing, None, 6)), ends);
    let far = "a swing above 180 degrees";
    assert_eq!(limit(cone(Vec3Fx::Y, wide, None, 0)), far);
    assert_eq!(
        limit(cone(Vec3Fx::Y, swing, Some((Vec3Fx::X, wide)), 0)),
        far
    );
    let none = Some((Vec3Fx::ZERO, swing));
    assert_eq!(limit(cone(Vec3Fx::Y, swing, none, 0)), length);
    for x in [0, 1_700, -1_700] {
        for y in [Fx::ONE, -Fx::ONE] {
            let side = Some((Vec3Fx::new(Fx(x), y, Fx::ZERO), swing));
            let why = limit(cone(Vec3Fx::Y, swing, side, 0));
            assert_eq!(why, "a side that runs along the middle of the cone");
        }
    }
}

#[test]
fn springs_out_of_their_range_are_not_written() {
    type Set = fn(&mut SpringRule3d, Fx);
    let set: [(&str, Set, Fx, Fx); 5] = [
        (
            "hertz",
            |s, v| s.hertz = v,
            Fx::ratio(1, 10),
            Fx::from_int(20),
        ),
        (
            "damping",
            |s, v| s.damping = v,
            Fx::ratio(1, 20),
            Fx::from_int(4),
        ),
        (
            "gravity",
            |s, v| s.gravity = v,
            Fx::from_int(-200),
            Fx::from_int(200),
        ),
        ("drag", |s, v| s.drag = v, Fx::ZERO, Fx::ONE),
        ("parent_drag", |s, v| s.parent_drag = v, Fx::ZERO, Fx::ONE),
    ];
    for (name, set, low, high) in set {
        for good in [low, high] {
            let mut rules = rules();
            set(&mut rules.springs[0], good);
            assert!(rules.encode().is_ok(), "{name}: {good:?}");
        }
        for bad in [Fx(i32::MIN), Fx(low.0 - 1), Fx(high.0 + 1), Fx(i32::MAX)] {
            let why = refused(|r| set(&mut r.springs[0], bad));
            assert!(why.starts_with(name), "{name}: {why}");
        }
    }
    let past = Angle(0x8000_0001);
    assert!(refused(|r| r.springs[0].max_angle = past).starts_with("max_angle"));
    assert!(refused(|r| r.springs[0].max_twist = past).starts_with("max_twist"));
}
