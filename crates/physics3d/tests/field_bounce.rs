//! A body that is not checked for tunnels can be deep in dug ground when it first touches it. It bounces all the same.

mod on_ground;

use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use on_ground::*;
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, Pose3, Velocity3,
};

/// The speed upwards after a fall at `speed` metres a second onto level ground.
fn rebound(shape: Convex3, height: i32, speed: i32) -> Fx {
    let mut w = world();
    w.add_field(flat(), mm(600)).unwrap();
    let kind = BodyKind3d::Dynamic {
        mass: m(1),
        ccd: false,
        can_sleep: true,
    };
    let body = w.add_body(Body3dDef {
        kind,
        pose: Pose3 {
            position: WorldPos3::ORIGIN.offset(at(40, height, 70)),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3 {
            linear: at(0, -1000 * speed, 0),
            angular: Vec3Fx::ZERO,
        },
    });
    w.add_collider(Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(shape),
        filter: CollisionFilter::ALL,
        friction: mm(600),
        restitution: mm(800),
        is_sensor: false,
    })
    .unwrap();
    (0..6)
        .map(|_| {
            w.step_world();
            w.body_state(body).unwrap().velocity.linear.y
        })
        .max()
        .unwrap()
}

#[test]
fn how_deep_the_first_contact_is_does_not_change_the_bounce() {
    for shape in [ball(300), cube(300)] {
        for speed in [15, 20, 25, 30] {
            for height in [900, 800, 700, 600] {
                let up = rebound(shape.clone(), height, speed);
                let want = mm(800 * speed);
                let off = (up - want).abs();
                assert!(off < mm(700), "{shape:?} {height} {speed}: {up:?}");
            }
        }
    }
}
