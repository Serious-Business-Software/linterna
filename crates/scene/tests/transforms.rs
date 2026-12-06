//! Fixed-point transform composition: translate, rotate and scale chains.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use scene::{NodeId, Position, Transform, WorldTransform, rotate, sin_cos};

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn raw(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn near(actual: Fx, expected: Fx, tolerance: i32) {
    assert!(
        actual.raw().abs_diff(expected.raw()) <= tolerance as u32,
        "actual {actual:?} expected {expected:?} within {tolerance} raw units"
    );
}

#[test]
fn ids_keep_their_slot_and_generation() {
    let a = NodeId::new(7, 3);
    assert_eq!(a.index(), 7);
    assert_eq!(a.generation(), 3);
    assert_eq!(NodeId::from_index(7).index(), 7);
    assert_ne!(a, NodeId::new(7, 4));
    assert_eq!(a.to_string(), "7:3");
}

#[test]
fn a_translated_child_adds_to_its_parent() {
    let root = WorldTransform::root(Transform::at(WorldPos::from_units(
        Fx::from_int(10),
        Fx::from_int(-2),
    )));
    let child = root.compose(Transform::offset(v(3, 4)));
    assert_eq!(
        child.position,
        WorldPos::from_units(Fx::from_int(13), Fx::from_int(2))
    );
    assert_eq!(child.rotation, Angle::ZERO);
    assert_eq!(child.scale, Vec2Fx::new(Fx::ONE, Fx::ONE));
}

#[test]
fn a_quarter_turn_turns_a_child_offset_counterclockwise() {
    let root =
        WorldTransform::root(Transform::at(WorldPos::default()).with_rotation(Angle::QUARTER_TURN));
    let child = root.compose(Transform::offset(v(1, 0)));
    assert_eq!(child.position, WorldPos::from_units(Fx::ZERO, Fx::ONE));
    assert_eq!(child.rotation, Angle::QUARTER_TURN);
    let grandchild = child.compose(Transform::offset(v(1, 0)));
    assert_eq!(
        grandchild.position,
        WorldPos::from_units(Fx::ZERO, Fx::from_int(2))
    );
    assert_eq!(grandchild.rotation, Angle::QUARTER_TURN);
}

#[test]
fn scale_is_applied_before_the_parent_rotation() {
    let root = WorldTransform::root(
        Transform::at(WorldPos::default())
            .with_rotation(Angle::QUARTER_TURN)
            .with_scale(v(2, 3)),
    );
    let child =
        root.compose(Transform::offset(v(1, 2)).with_uniform_scale(Fx::ONE.div(Fx::from_int(2))));
    assert_eq!(
        child.position,
        WorldPos::from_units(Fx::from_int(-6), Fx::from_int(2))
    );
    assert_eq!(child.scale, Vec2Fx::new(Fx::ONE, Fx(98_304)));
    let point = child.point(v(2, 0));
    assert_eq!(
        point,
        WorldPos::from_units(Fx::from_int(-6), Fx::from_int(4))
    );
    let back = child.inverse_point(point);
    near(back.x, Fx::from_int(2), 1);
    near(back.y, Fx::ZERO, 1);
}

#[test]
fn root_offsets_are_world_positions_from_the_origin() {
    let root = WorldTransform::root(Transform::offset(v(-4, 5)));
    assert_eq!(
        root.position,
        WorldPos::from_units(Fx::from_int(-4), Fx::from_int(5))
    );
    assert_eq!(
        Transform::default().position,
        Position::Offset(Vec2Fx::ZERO)
    );
}

#[test]
fn keep_world_local_reproduces_the_same_world_transform() {
    let parent = WorldTransform::root(
        Transform::at(WorldPos::from_units(Fx::from_int(5), Fx::from_int(3)))
            .with_rotation(Angle::QUARTER_TURN)
            .with_scale(v(2, 4)),
    );
    let world = parent.compose(
        Transform::offset(v(3, -1))
            .with_rotation(Angle(777))
            .with_scale(v(3, 2)),
    );
    let local = parent.local_from_world(world);
    let again = parent.compose(local);
    assert_eq!(again.rotation, world.rotation);
    assert_eq!(again.scale, world.scale);
    assert_eq!(again.position, world.position);
}

#[test]
fn trig_is_exact_at_quarter_turns() {
    assert_eq!(sin_cos(Angle::ZERO), (Fx::ZERO, Fx::ONE));
    assert_eq!(sin_cos(Angle::QUARTER_TURN), (Fx::ONE, Fx::ZERO));
    assert_eq!(sin_cos(Angle::HALF_TURN), (Fx::ZERO, Fx::ONE.neg()));
    let (sin, cos) = sin_cos(Angle(1 << 29));
    assert_eq!(sin, cos);
    assert_eq!(rotate(raw(65_536, 0), sin, cos), raw(sin.raw(), sin.raw()));
}

#[test]
fn transforms_round_trip_through_json() {
    let t = Transform::at(WorldPos::from_units(Fx::from_int(3), Fx::from_int(4)))
        .with_rotation(Angle(123))
        .with_scale(v(2, 5));
    let text = serde_json::to_string(&t).unwrap();
    let back: Transform = serde_json::from_str(&text).unwrap();
    assert_eq!(back, t);
}
