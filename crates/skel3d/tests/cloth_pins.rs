//! Pins that are inside a collider at rest are found (cloth contract, CLO-36).

mod cloth_kit;
mod coat_kit;

use cloth_kit::{ROOT, curtain, id, vec};
use fixed::{Fx, Vec3Fx};
use skel3d::{Bone3dId, ClothFeel3d, ClothRig3d, SkeletonData3d, SpringCollider3d};

/// A bone of the kit on which nothing hangs.
const SPARE: Bone3dId = Bone3dId(1);

/// The pins found of three rows at 0, 0.2 and 0.4 along X and at a height of 1, in a cloth a tenth thick.
fn found(colliders: Vec<SpringCollider3d>) -> Vec<(Bone3dId, Bone3dId)> {
    let feel = ClothFeel3d {
        radius: Fx::ratio(1, 10),
        groups: 2,
        ..ClothFeel3d::cloak()
    };
    let (rig, sheet) = curtain(3, 2, feel);
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
    let cloth = cloth.with_colliders(&rig, colliders).unwrap();
    cloth.pins_in_colliders(&rig)
}

fn ball(at: Vec3Fx, hundredths: i32) -> SpringCollider3d {
    SpringCollider3d::sphere(ROOT, at, Fx::ratio(hundredths, 100)).in_groups(2)
}

#[test]
fn the_thickness_of_the_sheet_counts() {
    // The pin is 0.3 from the middle.
    let at = vec(0, 100, 30);
    assert_eq!(found(vec![ball(at, 19)]), vec![]);
    assert_eq!(found(vec![ball(at, 21)]), vec![(id(0, 0, 2), ROOT)]);
}

#[test]
fn a_capsule_counts_from_end_to_end_and_no_further() {
    let along = |from: i32, to: i32| {
        let ends = [from, to].map(|x| vec(x, 100, 15));
        SpringCollider3d::capsule(SPARE, ends[0], ends[1], Fx::ratio(1, 10)).in_groups(2)
    };
    let all = [0, 1, 2].map(|r| (id(r, 0, 2), SPARE));
    assert_eq!(found(vec![along(-900, 900)]), all);
    assert_eq!(found(vec![along(20, 900)]), all[1..]);
    assert_eq!(found(vec![along(-900, 5)]), all[..1]);
}

#[test]
fn they_come_by_rows_and_then_by_colliders() {
    let one = SpringCollider3d::sphere(SPARE, vec(10, 100, 0), Fx::ratio(1, 10)).in_groups(6);
    let two = ball(vec(20, 100, 0), 5);
    let expected = [
        (id(0, 0, 2), SPARE),
        (id(1, 0, 2), SPARE),
        (id(1, 0, 2), ROOT),
    ];
    assert_eq!(found(vec![one, two]), expected);
}

#[test]
fn a_collider_that_does_not_push_the_sheet_is_no_matter() {
    assert_eq!(found(vec![ball(vec(0, 100, 0), 50).in_groups(1)]), vec![]);
    assert_eq!(found(vec![]), vec![]);
}

#[test]
fn the_scale_of_a_bone_at_rest_counts() {
    let (rig, sheet) = curtain(1, 1, ClothFeel3d::cloak());
    let mut bones = rig.bones().to_vec();
    bones[1].rest_scale = Vec3Fx::ONE.scale(Fx::from_int(2));
    let rig = SkeletonData3d::new(bones).unwrap();
    let feel = ClothFeel3d {
        groups: 1,
        ..sheet.feel
    };
    let sheet = skel3d::ClothSheet3d { feel, ..sheet };
    // At twice the size it is 0.2 from the pin and 0.2 thick.
    let ball = SpringCollider3d::sphere(SPARE, vec(0, 40, 0), Fx::ratio(1, 10));
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
    let cloth = cloth.with_colliders(&rig, vec![ball]).unwrap();
    assert_eq!(cloth.pins_in_colliders(&rig), vec![(id(0, 0, 1), SPARE)]);
}

#[test]
fn a_thick_coat_is_pinned_in_the_thighs_and_a_cloak_is_not() {
    let rig = coat_kit::skeleton();
    let pins = |hundredths: i32| {
        let feel = ClothFeel3d {
            radius: Fx::ratio(hundredths, 100),
            ..ClothFeel3d::cloak()
        };
        let cloth = ClothRig3d::new(&rig, 60, vec![coat_kit::sheet(feel)]).unwrap();
        let cloth = cloth.with_colliders(&rig, coat_kit::legs()).unwrap();
        cloth.pins_in_colliders(&rig).len()
    };
    assert_eq!(pins(2), 0);
    assert!(pins(10) > 8, "{}", pins(10));
}
