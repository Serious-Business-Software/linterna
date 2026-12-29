//! Hulls that do not contain their own zero point, and where a fast body touches dug ground.

mod on_ground;

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use on_ground::*;
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, Physics3dBackend,
    Pose3, Velocity3,
};

/// A block from `low` to `high` along Y and half a metre to each side, in millimetres.
fn block(low: i32, high: i32) -> Convex3 {
    let corners = (0..8).map(|i| {
        let side = |bit: i32| if i >> bit & 1 == 0 { -500 } else { 500 };
        at(side(0), if i >> 1 & 1 == 0 { low } else { high }, side(2))
    });
    Convex3::Hull {
        points: corners.collect(),
    }
}

#[test]
fn a_hull_rests_on_its_own_points() {
    for (low, high, turn) in [
        (1000, 2000, 0),
        (-500, 500, 0),
        (-2000, -1000, 0),
        (1000, 2000, 1 << 29),
    ] {
        let mut w = world();
        w.add_field(flat(), mm(600)).unwrap();
        let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(turn));
        let id = drop(&mut w, block(low, high), at(40, 200 - low, 70), turn);
        run(&mut w, 240);
        near(place(&w, id), at(40, -low, 70), 30);
        assert!(asleep(&w, id), "{low}: {:?}", w.body_state(id));
    }
}

#[test]
fn a_hull_above_the_ground_can_go_down_to_it() {
    let mut w = world();
    w.add_field(flat(), mm(600)).unwrap();
    let pose = Pose3 {
        position: WorldPos3::ORIGIN.offset(at(40, -500, 70)),
        rotation: QuatFx::IDENTITY,
    };
    let down = at(0, -1000, 0);
    let hit = w.shape_cast(&block(1000, 2000), pose, down, CollisionFilter::ALL);
    let fraction = hit.unwrap().fraction;
    assert!((fraction - mm(500)).abs() < mm(5), "{fraction:?}");
}

#[test]
fn a_fast_ball_goes_on_or_bounces_off_without_a_spin() {
    // The ground is made before the ball, and after it: the pair is then the other way around.
    for (ground_first, bounce) in [(true, 0), (false, 0), (true, 800), (false, 800)] {
        let mut w = world();
        if ground_first {
            w.add_field(flat(), Fx::ZERO).unwrap();
        }
        let kind = BodyKind3d::Dynamic {
            mass: m(1),
            ccd: true,
            can_sleep: true,
        };
        let id = w.add_body(Body3dDef {
            kind,
            pose: Pose3 {
                position: WorldPos3::ORIGIN.offset(at(-1000, 1050, 40)),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3 {
                linear: at(20_000, -20_000, 0),
                angular: Vec3Fx::ZERO,
            },
        });
        w.add_collider(Collider3dDef {
            body: id,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(ball(100)),
            filter: CollisionFilter::ALL,
            friction: Fx::ZERO,
            restitution: mm(bounce),
            is_sensor: false,
        })
        .unwrap();
        if !ground_first {
            w.add_field(flat(), Fx::ZERO).unwrap();
        }
        for _ in 0..4 {
            w.step_world();
            let velocity = w.body_state(id).unwrap().velocity;
            assert!(velocity.angular.length() < mm(50), "{velocity:?}");
            assert!(place(&w, id).y > mm(80), "{:?}", place(&w, id));
        }
        // The air takes a little of the speed in every tick.
        let speed = w.body_state(id).unwrap().velocity.linear;
        assert!((speed.x - m(20)).abs() < mm(400), "{speed:?}");
        assert!((speed.y - mm(20 * bounce)).abs() < mm(500), "{speed:?}");
    }
}

#[test]
fn many_fast_bodies_do_not_hold_up_the_others() {
    let mut w = world();
    w.add_field(flat(), mm(600)).unwrap();
    for i in 0..40 {
        let from = at(i % 8 * 500 - 2000, 300, i / 8 * 500 - 1000);
        shoot(&mut w, ball(100), from, at(0, -30_000, 0));
    }
    let pose = Pose3 {
        position: WorldPos3::ORIGIN.offset(at(-3000, 5000, 0)),
        rotation: QuatFx::IDENTITY,
    };
    let kind = BodyKind3d::Dynamic {
        mass: m(1),
        ccd: false,
        can_sleep: true,
    };
    let free = body(&mut w, kind, ball(100), pose);
    let mut velocity = w.body_state(free).unwrap().velocity;
    velocity.linear = at(30_000, 0, 0);
    w.set_body_velocity(free, velocity);
    w.step_world();
    near(place(&w, free), at(-2500, 5000, 0), 10);
    // And none of the fast ones is in the ground, then or later.
    run(&mut w, 30);
    let mut list = game::d3::SpatialWorld3d::new();
    w.describe_spatial(&mut list);
    let lowest = list.bodies.iter().map(|b| b.shape.bounds().min.y).min();
    assert!(lowest.unwrap() > mm(-20), "{lowest:?}");
}
