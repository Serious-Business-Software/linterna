//! A world with no solid tiles skips the search for tile walls. Bodies must move as if it had been made.

use physics::*;
use std::sync::Arc;

const BODIES: u64 = 24;

fn tiles(at: i32, kind: ColliderKind) -> [PhysicsCommand; 2] {
    let min = TileCoord { x: at, y: -40 };
    let solid = (-40..40).map(|y| TileCoord { x: at, y }).collect();
    let body = BodyDef {
        kind: BodyKind::Static,
        pose: Pose::default(),
        velocity: Velocity::default(),
    };
    let collider = ColliderDef {
        body: BodyId(1000),
        local_pose: LocalPose::default(),
        shape: ColliderShape::TileMap {
            bounds: TileRect { min, size: [1, 80] },
            solid,
        },
        filter: CollisionFilter::ALL,
        material: Material::default(),
        kind,
    };
    [
        PhysicsCommand::InsertBody(BodyId(1000), body),
        PhysicsCommand::InsertCollider(ColliderId(1000), collider),
    ]
}

/// Bodies that fly to the right at different speeds, some into each other.
fn world() -> PhysicsWorld {
    let factory = Arc::new(FixedFactory::default());
    let mut world =
        PhysicsWorld::new(factory, fixed_backend_id(), PhysicsConfig::default()).unwrap();
    let mut commands = Vec::new();
    for n in 1..=BODIES {
        let (row, place) = (n as i32 / 4, n as i32 % 4);
        let at = WorldPos::from_units(Fx::from_int(-3 * place), Fx::from_int(row * 2));
        let kind = BodyKind::Dynamic {
            mass: Fx::ONE,
            inertia: Fx::ONE,
            ccd: n % 3 == 0,
            can_sleep: false,
        };
        let velocity = Velocity {
            linear: Vec2Fx::new(Fx::from_int(4 + 5 * place), Fx::ZERO),
            angular: Fx::ZERO,
        };
        let pose = Pose {
            position: at,
            ..Pose::default()
        };
        let body = BodyDef {
            kind,
            pose,
            velocity,
        };
        let collider = ColliderDef {
            body: BodyId(n),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Circle {
                radius: Fx::ONE.div(Fx::from_int(2)),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        };
        commands.push(PhysicsCommand::InsertBody(BodyId(n), body));
        commands.push(PhysicsCommand::InsertCollider(ColliderId(n), collider));
    }
    world.step(&commands).unwrap();
    world
}

fn bodies(world: &PhysicsWorld) -> Vec<BodyState> {
    (1..=BODIES)
        .map(|n| world.body(BodyId(n)).unwrap())
        .collect()
}

fn rightmost(world: &PhysicsWorld) -> i64 {
    let config = PhysicsConfig::default();
    let x = |body: BodyState| config.relative_raw(body.pose.position).unwrap()[0];
    bodies(world).into_iter().map(x).max().unwrap()
}

#[test]
fn far_tiles_and_sensor_tiles_change_no_body() {
    let (mut none, mut far, mut sensor) = (world(), world(), world());
    far.step(&tiles(500, ColliderKind::Solid)).unwrap();
    sensor.step(&tiles(6, ColliderKind::Sensor)).unwrap();
    none.step(&[]).unwrap();
    for tick in 0..90 {
        for world in [&mut none, &mut far, &mut sensor] {
            world.step(&[]).unwrap();
        }
        assert_eq!(bodies(&none), bodies(&far), "far tiles, tick {tick}");
        assert_eq!(bodies(&none), bodies(&sensor), "sensor tiles, tick {tick}");
    }
    assert!(rightmost(&none) > 6 * i64::from(Fx::ONE.raw()));
}

/// At 240 units a second a body crosses 4 tiles in a tick, so contacts alone cannot stop it.
#[test]
fn a_wall_that_comes_later_stops_fast_bodies() {
    let mut world = world();
    for _ in 0..10 {
        world.step(&[]).unwrap();
    }
    let mut commands = tiles(12, ColliderKind::Solid).to_vec();
    let fast = Velocity {
        linear: Vec2Fx::new(Fx::from_int(240), Fx::ZERO),
        angular: Fx::ZERO,
    };
    commands.extend((1..=BODIES).map(|n| PhysicsCommand::SetVelocity(BodyId(n), fast)));
    world.step(&commands).unwrap();
    for tick in 0..60 {
        world.step(&[]).unwrap();
        // Bodies that hit together can press into the wall for a tick, but not reach its other side.
        let x = rightmost(&world);
        assert!(x < 13 * i64::from(Fx::ONE.raw()), "tick {tick}: {x}");
    }
    assert!(rightmost(&world) < 12 * i64::from(Fx::ONE.raw()));
}
