//! A body that touches several sides of dug ground at once rests against all of them.

mod on_ground;

use field3d::Shape3;
use fixed::{Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use on_ground::*;
use physics3d::{Body3dId, FixedPhysics3d, Physics3dBackend, Physics3dEvent};

/// Ground with a pit that has a floor at -2 metres and walls that go straight down 1.5 metres from the zero point.
fn pit() -> Shape3 {
    let hole = Shape3::block(at(1500, 2000, 1500), Fx::ZERO);
    Shape3::ground(Fx::ZERO).subtract(hole, Fx::ZERO)
}

fn hash(w: &FixedPhysics3d) -> String {
    let mut h = StateHasher::new();
    w.hash_into(&mut h);
    h.finish().to_hex()
}

/// A crate pushed into the corner of the pit, whose sides are cut off a little by the size of the cells.
fn crate_in_corner(w: &mut FixedPhysics3d) -> Body3dId {
    w.add_field(ground(pit()), mm(600)).unwrap();
    let id = drop(w, cube(400), at(1080, -1590, 1080), QuatFx::IDENTITY);
    let mut velocity = w.body_state(id).unwrap().velocity;
    velocity.linear = at(1000, 0, 1000);
    w.set_body_velocity(id, velocity);
    id
}

#[test]
fn a_crate_in_a_corner_rests_against_the_floor_and_the_walls() {
    let mut w = world();
    let id = crate_in_corner(&mut w);
    run(&mut w, 12);
    let sides = w.collect_manifolds();
    assert_eq!(sides.len(), 3, "{sides:?}");
    run(&mut w, 120);
    assert!(asleep(&w, id), "{:?}", w.body_state(id));
    let rests = place(&w, id);
    near(rests, at(1100, -1600, 1100), 15);
    let up = w.body_state(id).unwrap().pose.rotation.rotate(Vec3Fx::Y);
    near(up, Vec3Fx::Y, 10);
    run(&mut w, 60);
    assert_eq!(place(&w, id), rests);
}

#[test]
fn a_ball_lies_still_in_a_round_trough() {
    // The trough is a little wider than the ball, so many triangles are near it.
    let axis = QuatFx::from_axis_angle(Vec3Fx::X, fixed::Angle::from_bits(1 << 30));
    let trough = Shape3::capsule(at(0, -5000, 0), at(0, 5000, 0), mm(700)).turned(axis);
    for radius in [300, 500, 650] {
        let mut w = world();
        let shape = Shape3::ground(Fx::ZERO).subtract(trough.clone(), Fx::ZERO);
        w.add_field(ground(shape), mm(600)).unwrap();
        let id = drop(
            &mut w,
            ball(radius),
            at(30, radius - 680, 20),
            QuatFx::IDENTITY,
        );
        run(&mut w, 300);
        let rests = place(&w, id);
        assert!(asleep(&w, id), "{radius}: {:?}", w.body_state(id));
        near(rests, Vec3Fx::new(Fx::ZERO, mm(radius - 700), rests.z), 60);
        run(&mut w, 60);
        assert_eq!(place(&w, id), rests);
    }
}

#[test]
fn a_pair_gives_one_event_however_many_sides_touch() {
    let mut w = world();
    crate_in_corner(&mut w);
    for _ in 0..40 {
        let contact = |e: &Physics3dEvent| matches!(e, Physics3dEvent::Contact { .. });
        assert!(w.step_world().into_iter().filter(contact).count() <= 1);
    }
}

#[test]
fn a_save_keeps_all_sides() {
    let mut w = world();
    let id = crate_in_corner(&mut w);
    run(&mut w, 12);
    let mut copy: FixedPhysics3d =
        serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
    assert!(copy == w);
    assert_eq!(hash(&copy), hash(&w));
    run(&mut w, 30);
    run(&mut copy, 30);
    assert_eq!(hash(&copy), hash(&w));
    // Nothing of the pair is left behind.
    assert!(w.remove_body(id));
    let text = serde_json::to_string(&w).unwrap();
    assert!(!text.contains("more_sets"));
}
