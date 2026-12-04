//! Box against box contacts, including rotated and axis-aligned owners.

use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn unit(normal: Vec2Fx) -> bool {
    normal.length_raw().abs_diff(Fx::ONE.raw() as u32) <= 2
}

fn boxed(half_x: Fx, half_y: Fx, center: Vec2Fx, rotation: Angle) -> Convex {
    let shape = ConvexShape::Box {
        half_extents: Vec2Fx::new(half_x, half_y),
    };
    place_shape(&shape, center, rotation, LocalPose::default())
}

fn aabb(half_x: Fx, half_y: Fx, center: Vec2Fx, rotation: Angle, offset: Vec2Fx) -> Convex {
    let shape = ConvexShape::Aabb {
        half_extents: Vec2Fx::new(half_x, half_y),
    };
    let local = LocalPose {
        offset,
        rotation: Angle(0),
    };
    place_shape(&shape, center, rotation, local)
}

#[test]
fn two_boxes_touch_at_the_shared_face_centre() {
    let lower = boxed(Fx::ONE, half(), v(0, 0), Angle(0));
    let upper = boxed(Fx::ONE, half(), v(0, 1), Angle(0));
    let hit = contact(&upper, &lower).expect("stacked boxes");
    assert_eq!(hit.normal, v(0, 1));
    assert_eq!(hit.depth, Fx::ZERO);
    assert_eq!(hit.point, Vec2Fx::new(Fx::ZERO, half()));
    let sunk = boxed(Fx::ONE, half(), Vec2Fx::new(Fx::ZERO, Fx(57_344)), Angle(0));
    let hit = contact(&sunk, &lower).expect("sunk box");
    assert_eq!(hit.normal, v(0, 1));
    assert_eq!(hit.depth, Fx(8_192));
    let sideways = boxed(
        Fx::ONE,
        half(),
        Vec2Fx::new(Fx(32_768), Fx(57_344)),
        Angle(0),
    );
    let hit = contact(&sideways, &lower).expect("shallow diagonal box");
    assert_eq!(hit.normal, v(0, 1));
    assert_eq!(hit.depth, Fx(8_192));
    let apart = boxed(
        Fx::ONE,
        half(),
        Vec2Fx::new(Fx::ZERO, Fx(131_072)),
        Angle(0),
    );
    assert_eq!(contact(&apart, &lower), None);
}

#[test]
fn a_rotated_box_picks_the_shallowest_rotated_axis() {
    let upright = boxed(Fx::ONE, half(), v(0, 0), Angle(0));
    let tilted = boxed(
        Fx::ONE,
        half(),
        Vec2Fx::new(Fx::ZERO, Fx(73_000)),
        Angle(1 << 30),
    );
    // A quarter turn leaves world extents of half a unit along x and one along y.
    let hit = contact(&tilted, &upright).expect("tilted box on the upright one");
    assert_eq!(hit.depth, Fx(25_304));
    assert_eq!(hit.normal.x, Fx::ZERO);
    assert!(hit.normal.y > Fx::ZERO);
    assert!(unit(hit.normal));
}

#[test]
fn a_rotated_owner_prefers_its_own_feature_axes_on_ties() {
    let first = boxed(Fx::ONE, Fx::ONE, v(0, 0), Angle(0));
    let second = boxed(
        Fx::ONE,
        Fx::ONE,
        Vec2Fx::new(Fx::ZERO, Fx(98_304)),
        Angle(0),
    );
    let forward = contact(&first, &second).expect("overlapping squares");
    assert_eq!(forward.depth, Fx(32_768));
    assert_eq!(forward.normal, v(0, -1));
    let backward = contact(&second, &first).expect("flipped squares");
    assert_eq!(backward.normal, v(0, 1));
    assert_eq!(forward.depth, backward.depth);
    assert_eq!(forward.point, backward.point);
}

#[test]
fn an_aabb_contacts_on_world_axes_whatever_the_owner_rotation() {
    let fixed = aabb(Fx::ONE, half(), v(10, 0), Angle(1 << 30), v(2, 0));
    let upper = boxed(
        Fx::ONE,
        Fx(16_384),
        Vec2Fx::new(Fx::from_int(12), Fx(32_768)),
        Angle(0),
    );
    let hit = contact(&upper, &fixed).expect("box on the aabb");
    assert_eq!(hit.normal, v(0, 1));
    assert_eq!(hit.depth, Fx(16_384));
    let sideways = boxed(
        Fx(16_384),
        Fx::ONE,
        Vec2Fx::new(Fx(901_120), Fx::ZERO),
        Angle(0),
    );
    assert_eq!(contact(&sideways, &fixed), None);
}

#[test]
fn a_rotated_box_against_a_rotated_box_reports_the_shallow_axis() {
    let first = boxed(Fx::ONE, half(), v(0, 0), Angle(1 << 29));
    let second = boxed(
        Fx::ONE,
        half(),
        Vec2Fx::new(Fx(20_000), Fx(10_000)),
        Angle(1 << 29),
    );
    let hit = contact(&first, &second).expect("two tilted boxes");
    assert!(unit(hit.normal));
    assert!(hit.depth >= Fx::ZERO);
    assert!(hit.depth < Fx::from_int(2));
    let backward = contact(&second, &first).expect("tilted pair is symmetric");
    assert_eq!(backward.depth, hit.depth);
    assert_eq!(
        hit.normal,
        Vec2Fx::new(backward.normal.x.neg(), backward.normal.y.neg())
    );
}
