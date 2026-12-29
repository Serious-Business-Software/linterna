//! Boxes stand on dug ground as they stand on any other.

mod on_ground;

use field3d::{FieldEdit3, Shape3};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::HeightField3;
use on_ground::*;
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, Pose3, Velocity3,
};

#[test]
fn a_box_rests_as_on_a_flat_height_field() {
    let mut on_field = world();
    on_field.add_field(flat(), mm(600));
    let mut on_grid = world();
    let floor = on_grid.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(m(-8), Fx::ZERO, m(-8)),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let grid = HeightField3::new_positive_z(17, 17, m(1), vec![Fx::ZERO; 17 * 17]).unwrap();
    on_grid.add_collider(Collider3dDef {
        body: floor,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::HeightField(grid),
        filter: CollisionFilter::ALL,
        friction: mm(600),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(1 << 29));
    for (size, x) in [(500, -3000), (300, 100), (900, 3300)] {
        let from = at(x, size + 100, 700);
        let [a, b] = [&mut on_field, &mut on_grid].map(|w| drop(w, cube(size), from, turn));
        run(&mut on_field, 120);
        run(&mut on_grid, 120);
        let (a, b) = (
            on_field.body_state(a).unwrap(),
            on_grid.body_state(b).unwrap(),
        );
        assert!(
            a.sleeping && b.sleeping,
            "{size}: {} {}",
            a.sleeping,
            b.sleeping
        );
        // The height is the same. A box slides a little on the height field, and not at all on the field.
        assert!((a.pose.position.delta_to(b.pose.position).y).abs() <= mm(5));
        let moved = WorldPos3::ORIGIN.offset(from).delta_to(a.pose.position);
        near(moved, Vec3Fx::new(Fx::ZERO, moved.y, Fx::ZERO), 2);
        near(moved, at(0, -100, 0), 6);
        let level = a.pose.rotation.rotate(Vec3Fx::Y);
        near(level, Vec3Fx::Y, 5);
    }
}

#[test]
fn a_leaning_box_falls_flat() {
    let mut w = world();
    w.add_field(flat(), mm(600));
    for (i, axis) in [Vec3Fx::X, Vec3Fx::Z, Vec3Fx::new(m(1), Fx::ZERO, m(1))]
        .into_iter()
        .enumerate()
    {
        let turn = QuatFx::from_axis_angle(axis.normalize_or_zero(), Angle::from_bits(1 << 28));
        let id = drop(&mut w, cube(300), at(i as i32 * 2000 - 2000, 500, 70), turn);
        run(&mut w, 240);
        assert!(asleep(&w, id), "{i}: {:?}", w.body_state(id));
        assert!((place(&w, id).y - mm(300)).abs() < mm(8));
    }
}

#[test]
fn a_crate_falls_when_its_ground_is_dug() {
    let mut w = world();
    let field = w.add_field(flat(), mm(600)).unwrap();
    let id = drop(&mut w, cube(400), at(0, 450, 0), QuatFx::IDENTITY);
    run(&mut w, 90);
    assert!(asleep(&w, id));
    let hole = Shape3::block(at(1200, 1000, 1200), Fx::ZERO).at(at(0, -500, 0));
    w.edit_field(field, &FieldEdit3::carve(hole)).unwrap();
    run(&mut w, 150);
    near(place(&w, id), at(0, -1100, 0), 60);
    assert!(asleep(&w, id));
}

#[test]
fn the_far_side_of_a_wall_does_not_touch() {
    // A wall one cell thick, from 0.125 to 0.375 metres, that a crate in the air reaches a part of the way into.
    let wall = Shape3::block(at(125, 3000, 3000), Fx::ZERO).at(at(250, 0, 0));
    for depth in [5, 100, 200] {
        let mut w = world();
        w.add_field(ground(wall.clone()), Fx::ZERO);
        drop(&mut w, cube(500), at(depth - 375, 0, 0), QuatFx::IDENTITY);
        let sides = w.collect_manifolds();
        assert_eq!(sides.len(), 1, "{depth}: {sides:?}");
        assert_eq!(
            sides[0].normal,
            Vec3Fx::X,
            "from the wall's front, against the field"
        );
        let deep = sides[0].points.iter().map(|p| p.depth).max().unwrap();
        assert!((deep - mm(depth)).abs() < mm(3), "{depth}: {deep:?}");
    }
}

#[test]
fn a_box_half_over_an_edge_is_held_up_and_not_pushed_off() {
    // The end of a step: its top is flat to 0.375 metres before the end, and its side goes down under the box.
    let step = Shape3::block(at(2000, 1000, 3000), Fx::ZERO).at(at(-2000, -1000, 0));
    let mut w = world();
    w.add_field(ground(step), Fx::ZERO);
    let id = drop(&mut w, cube(500), at(-550, 510, 0), QuatFx::IDENTITY);
    run(&mut w, 90);
    near(place(&w, id), at(-550, 500, 0), 10);
    assert!(asleep(&w, id));
}

#[test]
fn a_box_on_a_ridge_is_held_by_both_slopes() {
    // A ridge along Z: the corner of a turned block, with slopes of 45 degrees.
    let turn = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_bits(1 << 29));
    let ridge = Shape3::block(at(2000, 2000, 3000), Fx::ZERO).turned(turn);
    let mut w = world();
    w.add_field(ground(ridge.at(at(0, -2828, 0))), mm(600));
    let id = drop(&mut w, cube(500), at(-10, 400, 0), QuatFx::IDENTITY);
    run(&mut w, 20);
    // The ridge ends half a cell lower than the formula. In time the box tips over, but it is not pushed off.
    let now = place(&w, id);
    near(now, Vec3Fx::new(mm(-10), now.y, Fx::ZERO), 10);
    assert!(now.y > mm(360), "{now:?}");
}
