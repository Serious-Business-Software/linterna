//! Deterministic broad-phase candidates: conservative bounds and ascending collider-ID order.

use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn circle(center: Vec2Fx, radius: Fx) -> Convex {
    place_shape(
        &ConvexShape::Circle { radius },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn boxed(half_x: Fx, half_y: Fx, center: Vec2Fx, rotation: Angle) -> Convex {
    let shape = ConvexShape::Box {
        half_extents: Vec2Fx::new(half_x, half_y),
    };
    place_shape(&shape, center, rotation, LocalPose::default())
}

fn capsule(center: Vec2Fx, half_segment: Fx, radius: Fx, rotation: Angle) -> Convex {
    let shape = ConvexShape::Capsule {
        half_segment,
        radius,
    };
    place_shape(&shape, center, rotation, LocalPose::default())
}

fn polygon(vertices: &[Vec2Fx]) -> Convex {
    let shape = ConvexShape::Polygon {
        vertices: vertices.to_vec(),
    };
    place_shape(&shape, Vec2Fx::ZERO, Angle(0), LocalPose::default())
}

fn bounds(shape: &Convex) -> (Vec2Fx, Vec2Fx) {
    shape.bounds()
}

fn pair(a: u64, b: u64) -> (ColliderId, ColliderId) {
    (ColliderId(a), ColliderId(b))
}

fn populated(order: &[u64]) -> BroadPhase {
    let mut broad = BroadPhase::new();
    for &id in order {
        let shape = match id {
            1 => circle(v(0, 0), Fx::ONE),
            2 => circle(v(1, 0), Fx::ONE),
            3 => boxed(half(), half(), v(10, 0), Angle(0)),
            4 => circle(v(12, 0), Fx::ONE),
            5 => capsule(
                Vec2Fx::new(Fx::ZERO, Fx::ONE),
                Fx::ONE,
                half(),
                Angle(1 << 30),
            ),
            _ => boxed(half(), half(), v(30, 0), Angle(0)),
        };
        broad.insert(ColliderId(id), BodyId(id), &shape);
    }
    broad
}

#[test]
fn bounds_cover_the_core_and_its_radius() {
    assert_eq!(
        bounds(&circle(Vec2Fx::new(Fx::ONE, Fx::from_int(2)), half())),
        (
            Vec2Fx::new(half(), Fx(98_304)),
            Vec2Fx::new(Fx(98_304), Fx(163_840))
        )
    );
    let rotated = boxed(Fx::ONE, half(), Vec2Fx::ZERO, Angle(1 << 30));
    assert_eq!(
        bounds(&rotated),
        (
            Vec2Fx::new(Fx(-32_768), Fx::ONE.neg()),
            Vec2Fx::new(Fx(32_768), Fx::ONE)
        )
    );
    let lying = capsule(Vec2Fx::ZERO, Fx::ONE, half(), Angle(1 << 30));
    assert_eq!(
        bounds(&lying),
        (
            Vec2Fx::new(Fx(-98_304), Fx(-32_768)),
            Vec2Fx::new(Fx(98_304), Fx(32_768))
        )
    );
    assert_eq!(
        bounds(&polygon(&[v(0, 0), v(2, 0), v(0, 2)])),
        (Vec2Fx::ZERO, v(2, 2))
    );
}

#[test]
fn candidates_are_sorted_by_ascending_collider_id() {
    let mut broad = BroadPhase::new();
    for id in [5_u64, 9, 2] {
        broad.insert(
            ColliderId(id),
            BodyId(id),
            &circle(v(0, 0), Fx::from_int(2)),
        );
    }
    assert_eq!(broad.pairs(), vec![pair(2, 5), pair(2, 9), pair(5, 9)]);
    broad.insert(ColliderId(7), BodyId(7), &circle(v(40, 0), Fx::ONE));
    assert_eq!(broad.pairs(), vec![pair(2, 5), pair(2, 9), pair(5, 9)]);
}

#[test]
fn candidates_include_touching_bounds_and_skip_clear_ones() {
    let mut broad = BroadPhase::new();
    broad.insert(ColliderId(1), BodyId(1), &circle(v(0, 0), Fx::ONE));
    broad.insert(ColliderId(2), BodyId(2), &circle(v(2, 0), Fx::ONE));
    assert_eq!(broad.pairs(), vec![pair(1, 2)]);
    broad.insert(ColliderId(2), BodyId(2), &circle(v(3, 0), Fx::ONE));
    assert_eq!(broad.pairs(), Vec::new());
    broad.insert(
        ColliderId(2),
        BodyId(2),
        &circle(Vec2Fx::new(Fx(131_073), Fx::ZERO), Fx::ONE),
    );
    assert_eq!(broad.pairs(), Vec::new());
    broad.insert(
        ColliderId(2),
        BodyId(2),
        &circle(Vec2Fx::new(Fx(131_071), Fx::ZERO), Fx::ONE),
    );
    assert_eq!(broad.pairs(), vec![pair(1, 2)]);
}

#[test]
fn candidates_do_not_depend_on_insertion_order() {
    let forward = populated(&[1, 2, 3, 4, 5, 6]);
    let backward = populated(&[6, 5, 4, 3, 2, 1]);
    let mixed = populated(&[4, 1, 6, 3, 5, 2]);
    let expected = forward.pairs();
    assert_eq!(backward.pairs(), expected);
    assert_eq!(mixed.pairs(), expected);
    assert_eq!(expected, vec![pair(1, 2), pair(1, 5), pair(2, 5)]);
    assert!(expected.iter().all(|&(a, b)| a < b));
}

#[test]
fn bounds_of_rotated_boxes_stay_conservative() {
    let mut broad = BroadPhase::new();
    broad.insert(
        ColliderId(1),
        BodyId(1),
        &boxed(Fx(98_304), Fx(4_096), Vec2Fx::ZERO, Angle(1 << 29)),
    );
    broad.insert(
        ColliderId(2),
        BodyId(2),
        &boxed(
            Fx(98_304),
            Fx(4_096),
            Vec2Fx::new(Fx(131_072), Fx::ZERO),
            Angle(1 << 29),
        ),
    );
    assert_eq!(broad.pairs(), vec![pair(1, 2)]);
}

#[test]
fn removal_and_reinsertion_keep_the_order() {
    let mut broad = populated(&[1, 2, 5]);
    broad.remove(ColliderId(2));
    assert_eq!(broad.pairs(), vec![pair(1, 5)]);
    broad.insert(ColliderId(2), BodyId(2), &circle(v(50, 0), Fx::ONE));
    assert_eq!(broad.pairs(), vec![pair(1, 5)]);
    assert_eq!(broad.body(ColliderId(2)), Some(BodyId(2)));
    broad.remove(ColliderId(99));
    assert_eq!(broad.body(ColliderId(99)), None);
}
