//! What is covered with soil comes out of it, and what is in the air above sharp ground feels nothing.

mod on_ground;

use field3d::{FieldEdit3, Shape3};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use on_ground::*;
use physics3d::{CollisionFilter, Physics3dBackend, Pose3};

#[test]
fn what_is_buried_comes_out_and_rests() {
    for (shape, low) in [(cube(400), 400), (ball(300), 300), (capsule(), 900)] {
        let mut w = world();
        let soil = w.add_field(flat(), mm(600)).unwrap();
        let id = drop(&mut w, shape.clone(), at(40, low, 70), QuatFx::IDENTITY);
        run(&mut w, 60);
        // It begins below the surface: soil that only touches the ground leaves a crack between the two.
        let heap = Shape3::block(at(3000, 1250, 3000), Fx::ZERO).at(at(0, 750, 0));
        let edited = w.edit_field(soil, &FieldEdit3::fill(heap)).unwrap();
        assert_eq!(edited.bodies, [id]);
        assert!(!asleep(&w, id));
        let mut fastest = Fx::ZERO;
        for _ in 0..240 {
            w.step_world();
            assert!(place(&w, id).y >= mm(low - 20), "{:?}", place(&w, id));
            fastest = fastest.max(w.body_state(id).unwrap().velocity.linear.length());
        }
        near(place(&w, id), at(40, 2000 + low, 70), 60);
        assert!(fastest < mm(1800), "{fastest:?}");
        assert!(asleep(&w, id), "{:?}", w.body_state(id));
    }
}

#[test]
fn a_small_ball_above_a_sharp_ridge_feels_nothing() {
    let turn = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_bits(1 << 29));
    let ridge = Shape3::block(at(2000, 2000, 6000), Fx::ZERO).turned(turn);
    let mut w = world();
    w.add_field(ground(ridge.at(at(0, -2828, 0))), mm(600))
        .unwrap();
    let down = at(0, -1000, 0);
    for x in [-300, -120, -40, 0, 25, 90, 250] {
        let from = WorldPos3::ORIGIN.offset(at(x, 500, 30));
        let hit = w.raycast(from, down, m(3), CollisionFilter::ALL).unwrap();
        // The ball hangs 5 mm above the ground along the normal.
        let place = hit.point.offset(hit.normal.scale_sat(mm(35)));
        let place = WorldPos3::ORIGIN.delta_to(place);
        let id = drop(&mut w, ball(30), place, QuatFx::IDENTITY);
        assert!(w.collect_manifolds().is_empty(), "{x}");
        assert!(w.remove_body(id));
    }
}

#[test]
fn a_sweep_from_inside_can_only_leave() {
    let mut w = world();
    w.add_field(flat(), mm(600)).unwrap();
    let pose = Pose3 {
        position: WorldPos3::ORIGIN.offset(at(50, -2000, 0)),
        rotation: QuatFx::IDENTITY,
    };
    let cast = |by| w.shape_cast(&ball(300), pose, by, CollisionFilter::ALL);
    let hit = cast(at(0, -500, 0)).unwrap();
    assert_eq!((hit.fraction, hit.normal), (Fx::ZERO, Vec3Fx::Y));
    assert!(cast(at(0, 5000, 0)).is_none() && cast(at(100, 0, 0)).is_none());
}

#[test]
fn a_body_under_a_filled_tunnel_leaves_by_the_nearer_side() {
    // A crate in a tunnel close to a cliff, which is then filled: the cliff is nearer than the sky.
    let cliff = Shape3::block(at(3000, 3500, 7000), Fx::ZERO).at(at(-3000, 0, 0));
    let mut w = world();
    let soil = w.add_field(ground(cliff), mm(600)).unwrap();
    let id = drop(&mut w, cube(300), at(-1000, 0, 0), QuatFx::IDENTITY);
    let fill = FieldEdit3::fill(Shape3::ball(mm(500)).at(at(-1000, 0, 0)));
    w.edit_field(soil, &fill).unwrap();
    run(&mut w, 120);
    assert!(place(&w, id).x > mm(250), "{:?}", place(&w, id));
}
