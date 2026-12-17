//! Skeletal animation contract test 13 (rule 17): one- and two-bone IK reach or point at the target, both bend
//! directions, under a reflected ancestor, at mix 0, one half and 1, with a game-set target, and with the target at
//! the parent's position. (The flip case comes with flips in SK-8a.)

use fixed::{Affine, Angle, Fx, Vec2Fx};
use skel::conformance::ik_arm;
use skel::{Animation, Curve, Key, Pose, Skeleton, SkeletonData, SkeletonId, Timeline, TrackPlay};

const U: i32 = 65536;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn bone(data: &SkeletonData, name: &str) -> usize {
    data.bone(name).expect(name).index()
}

fn tip(data: &SkeletonData, pose: &Pose) -> Vec2Fx {
    let lower = bone(data, "lower");
    pose.bones[lower].apply(Vec2Fx::new(data.bones[lower].length, Fx::ZERO))
}

fn near(a: Vec2Fx, b: Vec2Fx, within: i32) -> bool {
    (a.x.raw() - b.x.raw()).abs() <= within && (a.y.raw() - b.y.raw()).abs() <= within
}

fn degrees(m: Affine) -> i32 {
    m.rotation().to_degrees_fx().raw()
}

/// The child's world rotation relative to its parent's, in degrees as a raw `Fx`.
fn bend(data: &SkeletonData, pose: &Pose) -> i32 {
    let (upper, lower) = (bone(data, "upper"), bone(data, "lower"));
    let rel = Angle(
        pose.bones[lower]
            .rotation()
            .0
            .wrapping_sub(pose.bones[upper].rotation().0),
    );
    rel.to_degrees_fx().raw()
}

/// The chain is 4 units long: a reachable tip lands within 4/256 of a unit of its target.
const CLOSE: i32 = 4 * U / 256;

#[test]
fn two_bones_reach_both_ways_or_point_when_out_of_reach() {
    for bend_positive in [true, false] {
        let mut data = ik_arm();
        data.ik[0].bend_positive = bend_positive;
        let id = SkeletonId::leak(data);
        let data = id.data();
        let pose = Skeleton::new(id, 0, 60, 0).pose();
        assert!(
            near(tip(data, &pose), v(3 * U, U), CLOSE),
            "{:?}",
            tip(data, &pose)
        );
        assert_eq!(bend(data, &pose) > 0, bend_positive);
        assert_eq!(pose.saturations, 0);
    }
    let mut data = ik_arm();
    let target = bone(&data, "target");
    data.bones[target].setup.x = Fx(10 * U);
    data.bones[target].setup.y = Fx(0);
    let id = SkeletonId::leak(data);
    let pose = Skeleton::new(id, 0, 60, 0).pose();
    let (upper, lower) = (bone(id.data(), "upper"), bone(id.data(), "lower"));
    assert_eq!(
        (degrees(pose.bones[upper]), degrees(pose.bones[lower])),
        (0, 0)
    );
    assert!(near(tip(id.data(), &pose), v(4 * U, 0), 2));
}

#[test]
fn one_bone_points_and_a_target_on_the_parent_keeps_the_pose() {
    let id = SkeletonId::leak(ik_arm());
    let data = id.data();
    let pose = Skeleton::new(id, 0, 60, 0).pose();
    // `pointer` at (-3, 0) points at `aim` at (-3, 2): straight up.
    assert!((degrees(pose.bones[bone(data, "pointer")]) - 90 * U).abs() <= 2);
    let mut sk = Skeleton::new(id, 0, 60, 0);
    let reach = data.ik_constraint("reach").expect("reach");
    sk.set_ik_target(reach, Some(v(0, 0)));
    let pose = sk.pose();
    assert_eq!(
        pose.bones[bone(data, "lower")],
        data.setup_world().0[bone(data, "lower")]
    );
    sk.set_ik_target(reach, Some(v(U, 3 * U)));
    assert!(near(tip(data, &sk.pose()), v(U, 3 * U), CLOSE));
    sk.set_ik_target(reach, None);
    assert!(near(tip(data, &sk.pose()), v(3 * U, U), CLOSE));
}

#[test]
fn a_reflected_ancestor_mirrors_the_bend() {
    let mut data = ik_arm();
    let shoulder = bone(&data, "shoulder");
    data.bones[shoulder].setup.scale_y = Fx(-U);
    let id = SkeletonId::leak(data);
    let pose = Skeleton::new(id, 0, 60, 0).pose();
    assert!(
        near(tip(id.data(), &pose), v(3 * U, U), CLOSE),
        "{:?}",
        tip(id.data(), &pose)
    );
    // In world space the reflection mirrors the bend: the child turns the other way.
    assert!(bend(id.data(), &pose) < 0);
}

#[test]
fn mix_blends_from_the_animated_rotation() {
    let mut data = ik_arm();
    data.animations.push(Animation {
        name: "half".to_string(),
        duration_us: 1_000_000,
        timelines: vec![Timeline::IkMix {
            constraint: 1,
            keys: vec![Key {
                time_us: 0,
                value: 32768,
                curve: Curve::Linear,
            }],
        }],
    });
    data.animations.sort_by(|a, b| a.name.cmp(&b.name));
    data.ik[1].mix = Fx::ZERO;
    let id = SkeletonId::leak(data);
    let pointer = bone(id.data(), "pointer");
    let mut sk = Skeleton::new(id, 0, 60, 0);
    assert_eq!(degrees(sk.pose().bones[pointer]), 0);
    let half = id.data().animation("half").expect("half");
    sk.set(0, half, TrackPlay::default());
    assert!((degrees(sk.pose().bones[pointer]) - 45 * U).abs() <= 2);
}
