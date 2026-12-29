//! Fast bodies and swept shapes do not pass through dug ground, and what is only touched does not hold them.

mod on_ground;

use field3d::Shape3;
use fixed::{Aabb3, Fx, QuatFx, Vec3Fx, WorldPos3};
use on_ground::*;
use physics3d::{CollisionFilter, FixedPhysics3d, Physics3dBackend, Pose3, WorldCastHit3};

fn cast(
    w: &FixedPhysics3d,
    shape: geom3d::Convex3,
    from: Vec3Fx,
    by: Vec3Fx,
) -> Option<WorldCastHit3> {
    let pose = Pose3 {
        position: WorldPos3::ORIGIN.offset(from),
        rotation: QuatFx::IDENTITY,
    };
    w.shape_cast(&shape, pose, by, CollisionFilter::ALL)
}

/// A floor at zero with a wall across it that is one cell thick, from 1.875 metres to 2.125.
fn wall() -> Shape3 {
    let wall = Shape3::block(at(125, 3000, 7000), Fx::ZERO).at(at(2000, 0, 0));
    Shape3::ground(Fx::ZERO).union(wall, Fx::ZERO)
}

#[test]
fn a_swept_shape_stops_where_it_touches() {
    let mut w = world();
    let id = w.add_field(ground(wall()), mm(600)).unwrap();
    for (shape, low, wide) in [
        (ball(300), 300, 300),
        (capsule(), 900, 400),
        (cube(400), 400, 400),
    ] {
        let down = cast(&w, shape.clone(), at(-2030, 3000, 110), at(0, -4000, 0)).unwrap();
        assert_eq!((down.body, down.normal), (id, Vec3Fx::Y));
        let falls = down.fraction.mul_sat(m(4));
        assert!((falls - mm(3000 - low)).abs() < mm(3), "{falls:?}");
        let across = cast(&w, shape.clone(), at(-2030, 1500, 110), at(6000, 0, 0)).unwrap();
        assert_eq!(across.normal, Vec3Fx::X.neg());
        let moves = across.fraction.mul_sat(m(6));
        assert!((moves - mm(3905 - wide)).abs() < mm(3), "{moves:?}");
        // On the floor, a few millimetres in it: along it, up and slowly away from the wall it is free.
        let touching = at(1000, low - 4, 110);
        for by in [at(0, 0, 3000), at(0, 2000, 0), at(-3000, 0, 0)] {
            assert!(
                cast(&w, shape.clone(), touching, by).is_none(),
                "{shape:?} {by:?}"
            );
        }
        let into = cast(&w, shape, touching, at(0, -100, 0)).unwrap();
        assert_eq!((into.fraction, into.normal), (Fx::ZERO, Vec3Fx::Y));
    }
}

#[test]
fn a_long_sweep_finds_the_ground_of_a_far_world() {
    let mut w = world();
    w.add_field(flat(), mm(600)).unwrap();
    let hit = cast(&w, ball(500), at(0, 900_000, 0), at(0, -1_800_000, 0)).unwrap();
    assert!(
        (hit.fraction - Fx::ratio(8995, 18000)).abs() <= Fx(2),
        "{hit:?}"
    );
    assert!(cast(&w, ball(500), at(0, 900_000, 0), at(0, -800_000, 0)).is_none());
}

#[test]
fn a_fast_ball_never_passes_a_thin_wall() {
    for speed in [20, 60, 150, 400] {
        for radius in [60, 200, 500] {
            for height in [1500, radius] {
                let mut w = world();
                // From a little further each time, so that the wall comes at another part of a tick.
                let start = at(-3000 - speed, height, 110);
                let velocity = at(speed * 1000, 0, 0);
                // The ground has the lower id of the pair, and then the higher.
                let id = if height == radius {
                    let id = shoot(&mut w, ball(radius), start, velocity);
                    w.add_field(ground(wall()), mm(600)).unwrap();
                    id
                } else {
                    w.add_field(ground(wall()), mm(600)).unwrap();
                    shoot(&mut w, ball(radius), start, velocity)
                };
                for _ in 0..40 {
                    w.step_world();
                    let now = place(&w, id);
                    assert!(
                        now.x < mm(1885 - radius / 2),
                        "{speed} {radius} {height}: {now:?}"
                    );
                    assert!(now.y > mm(radius / 2), "{speed} {radius} {height}: {now:?}");
                }
            }
        }
    }
}

#[test]
fn a_fast_box_that_lands_on_a_corner_stays_above_a_thin_floor() {
    let floor = Shape3::block(at(7000, 125, 7000), Fx::ZERO);
    for angle in [0, 200_000_000, 500_000_000] {
        let mut w = world();
        w.add_field(ground(floor.clone()), mm(600)).unwrap();
        let axis = Vec3Fx::new(m(1), Fx::ZERO, m(1)).normalize_or_zero();
        let turn = QuatFx::from_axis_angle(axis, fixed::Angle::from_bits(angle));
        let id = shoot(&mut w, cube(250), at(40, 3000, 70), at(0, -60_000, 0));
        let pose = Pose3 {
            position: w.body_state(id).unwrap().pose.position,
            rotation: turn,
        };
        let velocity = w.body_state(id).unwrap().velocity;
        assert!(w.set_kinematic_target(id, pose) && w.set_body_velocity(id, velocity));
        for _ in 0..120 {
            w.step_world();
            let now = place(&w, id);
            // It jumps to the side and may leave the floor over its end.
            let beside = now.x.abs().max(now.z.abs()) > mm(6900);
            assert!(beside || now.y > mm(225), "{angle}: {now:?}");
        }
    }
}

#[test]
fn balls_in_troughs_do_not_hold_up_another_body() {
    let axis = QuatFx::from_axis_angle(Vec3Fx::X, fixed::Angle::from_bits(1 << 30));
    let trough = Shape3::capsule(at(0, -5000, 0), at(0, 5000, 0), mm(700)).turned(axis);
    let shape = (Shape3::ground(Fx::ZERO).subtract(trough.clone().at(at(-4000, 0, 0)), Fx::ZERO))
        .subtract(trough.at(at(4000, 0, 0)), Fx::ZERO);
    let mut w = world();
    w.add_field(ground(shape), mm(600)).unwrap();
    for x in [-4000, 4000] {
        shoot(&mut w, ball(690), at(x, 0, -4000), at(3000, -2000, 30_000));
    }
    let free = shoot(&mut w, ball(300), at(0, 3000, -6000), at(0, 0, 12_000));
    let mut before = place(&w, free);
    for _ in 0..12 {
        w.step_world();
        let now = place(&w, free);
        assert!(now.z - before.z > mm(180), "{before:?} {now:?}");
        before = now;
    }
}

#[test]
fn a_sweep_meets_what_a_test_of_every_triangle_meets() {
    let mut r = fixed::Rng::new(5);
    let mut field = flat();
    for _ in 0..30 {
        let place = at(
            r.range(-3000, 3000),
            r.range(-900, 900),
            r.range(-3000, 3000),
        );
        let hole = Shape3::ball(mm(r.range(300, 1200))).at(place);
        field.edit(&field3d::FieldEdit3::carve(hole)).unwrap();
    }
    let mut all = Vec::new();
    field.faces_in(
        Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(m(5))),
        &mut all,
    );
    let mut w = world();
    w.add_field(field, mm(600)).unwrap();
    let mut hits = 0;
    for i in 0..90 {
        let shape = [ball(250), capsule(), cube(300)][i % 3].clone();
        let from = at(r.range(-2000, 2000), 1200, r.range(-2000, 2000));
        let by = at(
            r.range(-1500, 1500),
            r.range(-3000, -200),
            r.range(-1500, 1500),
        );
        let one = QuatFx::IDENTITY;
        let facing = all.iter().filter(|t| by.dot_wide(t.normal) < 0);
        let each = facing.filter_map(|t| {
            let points = t.points.to_vec();
            let hull = geom3d::Convex3::Hull { points };
            geom3d::cast_convex3(&shape, from, one, by, &hull, Vec3Fx::ZERO, one)
        });
        let want = each.map(|hit| hit.fraction).min();
        let got = cast(&w, shape, from, by).map(|hit| hit.fraction);
        hits += usize::from(got.is_some());
        let apart = got.unwrap_or(Fx::ONE).sub(want.unwrap_or(Fx::ONE)).abs();
        assert!(apart < mm(3), "{i}: {got:?} {want:?}");
    }
    assert!(hits > 40, "{hits}");
}
