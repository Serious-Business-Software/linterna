//! Many bodies on ground full of holes: they come to rest, and none falls through.

mod on_ground;

use field3d::{FieldEdit3, Shape3};
use fixed::{Angle, QuatFx, Rng, Vec3Fx};
use on_ground::*;

#[test]
fn bodies_come_to_rest_on_rough_ground() {
    let mut r = Rng::new(7);
    let mut random = |low: i32, high: i32| r.range(low, high);
    let mut field = flat();
    for _ in 0..30 {
        let size = mm(random(400, 1500));
        let place = at(random(-6000, 6000), random(-600, 600), random(-6000, 6000));
        field
            .edit(&FieldEdit3::carve(Shape3::ball(size).at(place)))
            .unwrap();
    }
    let mut w = world();
    w.add_field(field, mm(600)).unwrap();
    let mut bodies = Vec::new();
    for i in 0..16 {
        let shape = if i % 4 == 0 {
            capsule()
        } else {
            cube(random(250, 600))
        };
        let place = at(i % 4 * 2500 - 4000, 1300, i / 4 * 2500 - 4000);
        let turn = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_bits(random(0, 1 << 30) as u32));
        bodies.push(drop(&mut w, shape, place, turn));
    }
    run(&mut w, 420);
    for id in &bodies {
        let y = place(&w, *id).y;
        assert!(y > mm(-2200) && y < mm(1500), "{id:?} {y:?}");
    }
    let awake: Vec<_> = bodies.iter().filter(|id| !asleep(&w, **id)).collect();
    // A capsule may still roll to and fro in a hole.
    assert!(awake.len() <= 1, "{awake:?}");
}

#[test]
fn two_bodies_beside_each_other_both_fall_asleep() {
    // Their boxes overlap and they do not touch. One came to rest before the other.
    let mut w = world();
    w.add_field(flat(), mm(600)).unwrap();
    let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(1 << 29));
    let first = drop(&mut w, cube(500), at(0, 505, 0), turn);
    run(&mut w, 15);
    let second = drop(&mut w, cube(500), at(1050, 505, 1050), turn);
    let third = drop(&mut w, ball(300), at(-700, 1200, -700), QuatFx::IDENTITY);
    run(&mut w, 120);
    assert!(asleep(&w, first) && asleep(&w, second) && asleep(&w, third));
    // What moves still wakes what it comes to.
    let bullet = shoot(&mut w, ball(200), at(-3000, 400, 0), at(9000, 0, 0));
    run(&mut w, 25);
    assert!(!asleep(&w, first) && !asleep(&w, bullet));
}
