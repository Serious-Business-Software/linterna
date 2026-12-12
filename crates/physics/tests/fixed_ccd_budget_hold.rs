//! PF-1: from `fixed` revision 2, CCD bodies past `ccd_budget` are held at their last safe pose and
//! reported in `ccd_clamped` (physics fixed rule 5). Revision 1 keeps its recorded behavior.

use physics::*;
use std::sync::Arc;

/// 0.9 units, rounded toward zero.
const START_X: i32 = 58_982;
/// The wall's near face (x = 10 - 1/32) less the bullet radius (1/8): 9.84375 units.
const REST_X: i64 = 645_120;

fn world(id: BackendId, ccd_budget: u32) -> PhysicsWorld {
    let mut config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    config.solver.ccd_budget = ccd_budget;
    PhysicsWorld::new(Arc::new(FixedFactory::default()), id, config).unwrap()
}

fn pose(x: Fx, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(x, Fx::from_int(y)),
        ..Pose::default()
    }
}

fn body(id: u64, kind: BodyKind, at: Pose, velocity: Velocity) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: at,
            velocity,
        },
    )
}

fn collider(id: u64, shape: ConvexShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(id),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(shape),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

/// Two bullets (IDs 1 and 2) at y = 0 and y = 20 heading for their own thin walls (IDs 3 and 4).
fn scene() -> Vec<PhysicsCommand> {
    let bullet = BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: true,
        can_sleep: false,
    };
    let fast = Velocity {
        linear: Vec2Fx::new(Fx::from_int(120), Fx::ZERO),
        angular: Fx::ZERO,
    };
    let wall = ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx::ratio(1, 32), Fx::from_int(4)),
    };
    let round = ConvexShape::Circle {
        radius: Fx::ratio(1, 8),
    };
    // IDs are allocated in ascending order, so every body goes in before its collider.
    let mut commands = Vec::new();
    for (id, y) in [(1, 0), (2, 20)] {
        commands.push(body(id, bullet, pose(Fx(START_X), y), fast));
    }
    for (id, y) in [(3, 0), (4, 20)] {
        let at = pose(Fx::from_int(10), y);
        commands.push(body(id, BodyKind::Static, at, Velocity::default()));
    }
    for id in 1..=4 {
        let shape = if id <= 2 { &round } else { &wall };
        commands.push(collider(id, shape.clone()));
    }
    commands
}

fn x(world: &PhysicsWorld, id: u64) -> i64 {
    world
        .config()
        .relative_raw(world.body(BodyId(id)).unwrap().pose.position)
        .unwrap()[0]
}

/// Runs ten ticks and returns each tick's bullet positions and `ccd_clamped`.
fn run(id: BackendId, ccd_budget: u32) -> Vec<(i64, i64, Vec<BodyId>)> {
    let mut world = world(id, ccd_budget);
    let mut ticks = Vec::new();
    for tick in 0..10 {
        let commands = if tick == 0 { scene() } else { Vec::new() };
        let result = world.step(&commands).unwrap();
        ticks.push((x(&world, 1), x(&world, 2), result.ccd_clamped));
    }
    ticks
}

#[test]
fn ccd_bodies_past_the_budget_are_held_and_reported() {
    let held = run(fixed_backend_id_latest(), 1);
    let step = 131_040; // 120 units per second at dt = 1,092 raw.
    for (tick, (first, second, clamped)) in held.iter().enumerate() {
        let n = tick as i64 + 1;
        if n < 5 {
            assert_eq!(*first, i64::from(START_X) + n * step, "tick {n}");
            assert_eq!(
                *second,
                i64::from(START_X),
                "tick {n}: the second bullet is held"
            );
            assert_eq!(clamped, &vec![BodyId(2)], "tick {n}");
        } else if n == 5 {
            assert_eq!(*first, REST_X, "the first bullet stops at its wall");
            assert_eq!(*second, i64::from(START_X), "tick 5: still held");
            assert_eq!(clamped, &vec![BodyId(1), BodyId(2)]);
        } else {
            // The first bullet rests with no speed, so it spends no budget and the second moves.
            assert_eq!(*first, REST_X, "tick {n}");
            let expected = (i64::from(START_X) + (n - 5) * step).min(REST_X);
            assert_eq!(*second, expected, "tick {n}");
            let reported = if n == 10 { vec![BodyId(2)] } else { Vec::new() };
            assert_eq!(clamped, &reported, "tick {n}");
        }
    }
    assert_eq!(held[9].1, REST_X, "the second bullet never passes its wall");

    // The default budget sweeps both every tick, and both stop at their walls on tick 5.
    let free = run(fixed_backend_id_latest(), 64);
    assert_eq!((free[9].0, free[9].1), (REST_X, REST_X));
    assert_eq!(free[4].2, vec![BodyId(1), BodyId(2)]);
}

#[test]
fn revision_one_keeps_its_recorded_budget_behavior() {
    let old = run(fixed_backend_id(), 1);
    assert_eq!(old[9].0, REST_X);
    assert_eq!(
        old[9].1, 1_369_382,
        "revision 1 moves the second bullet unswept"
    );
    assert!(old.iter().all(|tick| !tick.2.contains(&BodyId(2))));
}

#[test]
fn the_fixed_factory_serves_only_known_revisions() {
    let factory = FixedFactory::default();
    let config = PhysicsConfig::default();
    for revision in 1..=FIXED_REVISION_LATEST {
        let id = BackendId::new("fixed", revision, 1);
        assert_eq!(factory.create(&id, &config).unwrap().id(), &id);
    }
    for id in [
        BackendId::new("fixed", 0, 1),
        BackendId::new("fixed", FIXED_REVISION_LATEST + 1, 1),
        BackendId::new("fixed", 1, 2),
        BackendId::new("other", 1, 1),
    ] {
        assert!(matches!(
            factory.create(&id, &config),
            Err(PhysicsError::UnsupportedBackend(_))
        ));
    }
}
