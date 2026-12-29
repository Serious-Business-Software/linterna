//! Balls and capsules stand on dug ground as they stand on any other.

mod on_ground;

use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use on_ground::*;

#[test]
fn balls_and_capsules_rest_on_flat_ground() {
    let mut w = world();
    // Under the bodies, so that the ground has the lower and then the higher id of a pair.
    let large = drop(&mut w, ball(400), at(0, 600, 0), QuatFx::IDENTITY);
    w.add_field(flat(), mm(600));
    let lying = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_bits(1 << 30));
    let lies = drop(&mut w, capsule(), at(3000, 500, 0), lying);
    let small = drop(&mut w, ball(50), at(-3000, 100, 40), QuatFx::IDENTITY);
    run(&mut w, 120);
    near(place(&w, large), at(0, 400, 0), 8);
    near(place(&w, small), at(-3000, 50, 40), 8);
    near(place(&w, lies), at(3000, 400, 0), 8);
    assert!(asleep(&w, large) && asleep(&w, small) && asleep(&w, lies));
}

#[test]
fn a_capsule_that_stands_in_the_ground_is_pushed_straight_up() {
    let mut w = world();
    w.add_field(flat(), mm(600));
    // Its lower end is 0.3 metres under the ground.
    let id = drop(&mut w, capsule(), at(110, 200, 60), QuatFx::IDENTITY);
    w.step_world();
    let state = w.body_state(id).unwrap();
    assert!(state.velocity.linear.y > Fx::ZERO, "{state:?}");
    run(&mut w, 60);
    let now = place(&w, id);
    near(now, Vec3Fx::new(mm(110), now.y, mm(60)), 20);
    assert!(now.y > mm(850), "{now:?}");
}
