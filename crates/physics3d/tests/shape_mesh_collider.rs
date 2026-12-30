//! A shape made into a mesh is solid: a ball lies on top of an arch, and another passes under it.

use field3d::{CellSize3, Edges3, Shape3};
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::{Convex3, TriMesh3};
use physics3d::*;

fn m(n: i32) -> Fx {
    Fx::from_int(n)
}

fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(m(x), m(y), m(z))
}

/// Six metres wide and four high, with an opening of four metres that is round on top.
fn arch() -> TriMesh3 {
    let v = |x, y, z| Vec3Fx::new(m(x), m(y), m(z));
    let quarter = QuatFx::from_axis_angle(Vec3Fx::X, fixed::Angle::from_degrees(90));
    let wall = Shape3::block(v(3, 2, 1), Fx::ZERO).at(v(0, 2, 0));
    let bow = Shape3::cylinder(m(2), m(2)).turned(quarter).at(v(0, 1, 0));
    let door = Shape3::block(v(2, 2, 2), Fx::ZERO).at(v(0, -1, 0));
    let shape = wall.subtract(bow, Fx::ZERO).subtract(door, Fx::ZERO);
    let mesh = shape.to_mesh(CellSize3::Quarter, Edges3::Sharp).unwrap();
    TriMesh3::build(mesh.points, mesh.triangles).unwrap()
}

#[test]
fn a_ball_lies_on_an_arch_and_another_passes_under_it() {
    let mut config = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
    let mut place = |start: WorldPos3, speed: Vec3Fx, gravity: bool| {
        if !gravity {
            config.gravity = Vec3Fx::ZERO;
        }
        let mut world = FixedPhysics3d::new_world(config.clone());
        let mut add = |kind, position, shape, linear| {
            let body = world.add_body(Body3dDef {
                kind,
                pose: Pose3 {
                    position,
                    rotation: QuatFx::IDENTITY,
                },
                velocity: Velocity3 {
                    linear,
                    ..Velocity3::default()
                },
            });
            world.add_collider(Collider3dDef {
                body,
                local_pos: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                shape,
                filter: CollisionFilter::ALL,
                friction: Fx::ratio(1, 2),
                restitution: Fx::ZERO,
                is_sensor: false,
            });
            body
        };
        let still = Vec3Fx::ZERO;
        add(
            BodyKind3d::Static,
            WorldPos3::ORIGIN,
            ColliderShape3d::TriMesh(arch()),
            still,
        );
        let kind = BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: true,
        };
        let shape = Convex3::Sphere {
            radius: Fx::ratio(1, 2),
        };
        let ball = add(kind, start, ColliderShape3d::Convex(shape), speed);
        for _ in 0..180 {
            world.step();
        }
        let end = world.body_state(ball).unwrap().pose.position;
        WorldPos3::ORIGIN.delta_to(end)
    };
    let on_top = place(at(0, 5, 0), Vec3Fx::ZERO, true);
    let wanted = Vec3Fx::new(Fx::ZERO, Fx::ratio(9, 2), Fx::ZERO);
    assert!((on_top - wanted).length() < Fx::ratio(1, 20), "{on_top:?}");

    let south = Vec3Fx::new(Fx::ZERO, Fx::ZERO, m(6));
    let through = place(at(0, 1, -5), south, false);
    assert!(through.z > m(3), "nothing in the way: {through:?}");
    let stopped = place(at(-5, 1, 0), Vec3Fx::new(m(6), Fx::ZERO, Fx::ZERO), false);
    assert!(stopped.x < Fx::from_int(-3), "a wall: {stopped:?}");
}
