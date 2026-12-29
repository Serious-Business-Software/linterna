//! Large zones on dug ground, and what an edit far from a buried body means to it.

mod on_ground;

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use on_ground::*;
use physics3d::{
    Body3dDef, Body3dId, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter,
    FixedPhysics3d, Pose3, Velocity3,
};

/// A sensor that stands still.
fn zone(w: &mut FixedPhysics3d, shape: Convex3, at: Vec3Fx, rotation: QuatFx) -> Body3dId {
    let body = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::ORIGIN.offset(at),
            rotation,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(shape),
        filter: CollisionFilter::ALL,
        friction: Fx::ZERO,
        restitution: Fx::ZERO,
        is_sensor: true,
    })
    .unwrap();
    body
}

/// How many contacts a zone has with the ground.
fn met(shape: Convex3, at: Vec3Fx, turn: i32) -> usize {
    let mut w = world();
    w.add_field(flat(), mm(600)).unwrap();
    let turn = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(turn));
    zone(&mut w, shape, at, turn);
    let sets = w.collect_manifolds();
    sets.iter().map(|m| m.points.len()).sum()
}

#[test]
fn a_zone_only_asks_whether_it_touches() {
    let slab = || Convex3::Box3 {
        half_extents: at(5000, 300, 5000),
    };
    // Its middle is over the ground, so many triangles are in it and one is enough.
    assert_eq!(met(slab(), at(0, 200, 0), 0), 1);
    assert_eq!(met(slab(), at(0, 400, 0), 0), 0);
    // Turned, only its lower end is in the ground.
    assert_eq!(met(slab(), at(0, 1000, 0), 20), 1);
    assert_eq!(met(slab(), at(0, 2400, 0), 20), 0);
    for shape in [ball(1000), cube(1000)] {
        assert_eq!(met(shape.clone(), at(0, 900, 0), 0), 1);
        assert_eq!(met(shape.clone(), at(0, 1100, 0), 0), 0);
        assert_eq!(
            met(shape, at(0, -2000, 0), 0),
            1,
            "all of it is in the ground"
        );
    }
    assert_eq!(met(capsule(), at(0, 850, 0), 0), 1);
    assert_eq!(met(capsule(), at(0, 950, 0), 0), 0);
}

#[test]
fn a_box_as_large_as_the_world_is_no_trouble() {
    let huge = || Convex3::Box3 {
        half_extents: Vec3Fx::splat(m(30_000)),
    };
    let mut w = world();
    let ground = Field3::new(FieldDef3 {
        cell: CellSize3::One,
        samples: [64, 32, 64],
        origin: WorldPos3::from_units(m(-32), m(-16), m(-32)),
        base: Shape3::ground(Fx::ZERO),
        edited_chunks: 32,
    });
    w.add_field(ground.unwrap(), mm(600)).unwrap();
    let turn = QuatFx::from_axis_angle(
        at(300, 900, 200).normalize_or_zero(),
        Angle::from_degrees(20),
    );
    let pose = Pose3 {
        position: WorldPos3::ORIGIN.offset(Vec3Fx::new(Fx::ZERO, m(30_000), Fx::ZERO)),
        rotation: turn,
    };
    let kind = BodyKind3d::Dynamic {
        mass: m(1),
        ccd: false,
        can_sleep: true,
    };
    body(&mut w, kind, huge(), pose);
    zone(&mut w, huge(), at(0, 1000, 0), turn);
    run(&mut w, 2);
}

/// A lid in the ground that does not move. What is buried under it cannot come out.
fn held_down(w: &mut FixedPhysics3d) -> Body3dId {
    let lid = Pose3 {
        position: WorldPos3::ORIGIN.offset(at(0, -400, 0)),
        rotation: QuatFx::IDENTITY,
    };
    let plate = Convex3::Box3 {
        half_extents: at(2000, 200, 2000),
    };
    body(w, BodyKind3d::Static, plate, lid)
}

#[test]
fn a_tunnel_beside_a_buried_crate_wakes_it() {
    let mut w = world();
    let soil = w.add_field(flat(), mm(600)).unwrap();
    held_down(&mut w);
    let id = drop(&mut w, cube(300), at(0, -1500, 0), QuatFx::IDENTITY);
    let other = drop(&mut w, ball(300), at(-3000, 300, 0), QuatFx::IDENTITY);
    run(&mut w, 600);
    assert!(asleep(&w, id) && asleep(&w, other));
    let dig = FieldEdit3::carve(Shape3::ball(m(1)).at(at(1800, -1500, 0)));
    let edited = w.edit_field(soil, &dig).unwrap();
    assert!(edited.bodies.contains(&id) && !asleep(&w, id));
    assert!(!edited.bodies.contains(&other) && asleep(&w, other));
}

#[test]
fn a_crate_that_was_held_down_is_not_shot_out() {
    let mut w = world();
    w.add_field(flat(), mm(600)).unwrap();
    let lid = held_down(&mut w);
    let id = drop(&mut w, cube(300), at(0, -1500, 0), QuatFx::IDENTITY);
    // Long enough for a push that grows in every tick to become huge.
    run(&mut w, 60);
    w.remove_body(lid);
    for _ in 0..240 {
        w.step_world();
        let speed = w.body_state(id).unwrap().velocity.linear.length();
        assert!(speed < m(5), "{speed:?}");
    }
    near(place(&w, id), at(0, 300, 0), 60);
}

#[test]
fn a_crate_pressed_against_a_ceiling_lies_still() {
    let mut w = world();
    let soil = w.add_field(flat(), mm(600)).unwrap();
    let ceiling = Pose3 {
        position: WorldPos3::ORIGIN.offset(at(0, 850, 0)),
        rotation: QuatFx::IDENTITY,
    };
    let slab = Convex3::Box3 {
        half_extents: at(2000, 200, 2000),
    };
    body(&mut w, BodyKind3d::Static, slab, ceiling);
    let id = drop(&mut w, cube(300), at(0, 310, 0), QuatFx::IDENTITY);
    run(&mut w, 60);
    // Soil under it, a fifth of a metre high. There is room for half a hand.
    let more = Shape3::block(at(1500, 500, 1500), Fx::ZERO).at(at(0, -300, 0));
    w.edit_field(soil, &FieldEdit3::fill(more)).unwrap();
    run(&mut w, 600);
    near(place(&w, id), at(0, 350, 0), 30);
    assert!(asleep(&w, id));
}
