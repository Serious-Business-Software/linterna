//! World transforms follow the hierarchy and dirty flags keep clean siblings untouched.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use scene::{Node, Position, Scene, Transform, WorldTransform};

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn world_xy(world: WorldTransform) -> (i32, i32) {
    let delta = WorldPos::default().delta_to(world.position);
    (delta.x.raw(), delta.y.raw())
}

fn near(actual: Fx, expected: Fx, tolerance: i32) {
    assert!(
        actual.raw().abs_diff(expected.raw()) <= tolerance as u32,
        "actual {actual:?} expected {expected:?} within {tolerance} raw units"
    );
}

#[test]
fn moving_a_parent_updates_only_its_dirty_subtree() {
    let mut scene = Scene::<()>::new();
    let root = scene.add_root(Node::at("root", WorldPos::default()));
    let left = scene.add_child(root, Node::new("left")).unwrap();
    let left_child = scene
        .add_child(
            left,
            Node::new("leaf").with_transform(Transform::offset(v(1, 0))),
        )
        .unwrap();
    let right = scene.add_child(root, Node::new("right")).unwrap();
    let right_child = scene
        .add_child(
            right,
            Node::new("leaf").with_transform(Transform::offset(v(2, 0))),
        )
        .unwrap();

    for id in [root, left, left_child, right, right_child] {
        scene.world_transform(id).unwrap();
    }
    assert_eq!(scene.world_recomputes(), 5);

    scene.node_mut(left).unwrap().transform = Transform::offset(v(0, 5));
    let moved = scene.world_transform(left_child).unwrap();
    assert_eq!(world_xy(moved), (65536, 327680));
    assert_eq!(scene.world_recomputes(), 7, "left and its leaf recompute");

    let unchanged = scene.world_transform(right_child).unwrap();
    assert_eq!(world_xy(unchanged), (131072, 0));
    assert_eq!(
        scene.world_recomputes(),
        7,
        "the clean right subtree is not touched"
    );

    scene.node_mut(root).unwrap().transform = Transform::offset(v(10, 0));
    let after = scene.world_transform(right_child).unwrap();
    assert_eq!(world_xy(after), (786432, 0));
    assert_eq!(
        scene.world_recomputes(),
        10,
        "only the root-to-right chain recomputes"
    );

    let left_after = scene.world_transform(left_child).unwrap();
    assert_eq!(world_xy(left_after), (720896, 327680));
    assert_eq!(
        scene.world_recomputes(),
        12,
        "the left chain recomputes when read"
    );

    scene.world_transform(root).unwrap();
    assert_eq!(scene.world_recomputes(), 12, "a clean transform is cached");
}

#[test]
fn a_root_stores_an_absolute_position_and_a_child_a_local_offset() {
    let mut scene = Scene::<()>::new();
    let root = scene.add_root(Node::at(
        "root",
        WorldPos::from_units(Fx::from_int(5), Fx::from_int(-3)),
    ));
    let child = scene
        .add_child(
            root,
            Node::at(
                "child",
                WorldPos::from_units(Fx::from_int(8), Fx::from_int(1)),
            ),
        )
        .unwrap();
    assert!(matches!(
        scene.node(root).unwrap().transform.position,
        Position::World(_)
    ));
    assert_eq!(
        scene.node(child).unwrap().transform.position,
        Position::Offset(v(3, 4))
    );
    let world = scene.world_transform(child).unwrap();
    assert_eq!(
        world.position,
        WorldPos::from_units(Fx::from_int(8), Fx::from_int(1))
    );
}

#[test]
fn a_tank_hull_turret_and_barrel_tip_reach_the_expected_world_position() {
    let mut scene = Scene::<()>::new();
    let hull = scene.add_root(
        Node::at(
            "hull",
            WorldPos::from_units(Fx::from_int(10), Fx::from_int(20)),
        )
        .with_rotation(Angle(1 << 28)),
    );
    let turret = scene
        .add_child(
            hull,
            Node::new("turret")
                .with_transform(Transform::offset(v(4, 0)).with_rotation(Angle(1 << 29))),
        )
        .unwrap();
    let tip = scene
        .add_child(
            turret,
            Node::new("barrel_tip").with_transform(Transform::offset(v(3, 0))),
        )
        .unwrap();

    let hull_world = scene.world_transform(hull).unwrap();
    let turret_local = Transform::offset(v(4, 0)).with_rotation(Angle(1 << 29));
    let turret_world = hull_world.compose(turret_local);
    let expected = turret_world.point(v(3, 0));
    let actual = scene.world_transform(tip).unwrap().position;
    let error = expected.delta_to(actual);
    near(error.x, Fx::ZERO, 1);
    near(error.y, Fx::ZERO, 1);

    // A quarter turn of the hull and a quarter turn of the turret put the tip behind and left of the hull.
    scene.node_mut(hull).unwrap().transform.rotation = Angle::QUARTER_TURN;
    scene.node_mut(turret).unwrap().transform.rotation = Angle::QUARTER_TURN;
    let tip_world = scene.world_transform(tip).unwrap();
    assert_eq!(world_xy(tip_world), (458752, 1_572_864));
}
