//! Character sweeps, tangential slides, and grounded support.

use physics::*;

fn units(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn raw(y: i32) -> WorldPos {
    WorldPos::from_units(Fx::ZERO, Fx(y))
}

fn body(id: u64, kind: BodyKind, at: WorldPos) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: at,
                rotation: Angle(0),
            },
            velocity: Velocity::default(),
        },
    )
}

fn solid(id: u64, owner: u64, at: Vec2Fx, shape: ConvexShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose {
                offset: at,
                rotation: Angle(0),
            },
            shape: ColliderShape::Convex(shape),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn circle() -> ConvexShape {
    ConvexShape::Circle {
        radius: Fx(Fx::ONE.0 / 2),
    }
}

fn wall() -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx(Fx::ONE.0 / 2), Fx::from_int(2)),
    }
}

fn floor() -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx::from_int(8), Fx(Fx::ONE.0 / 2)),
    }
}

fn movement(delta: Vec2Fx) -> CharacterMove {
    CharacterMove {
        collider: ColliderId(2),
        delta,
        skin: Fx(128),
        min_ground_dot: Fx(46_341),
        max_step_height: Fx(32_768),
        min_step_depth: Fx(16_384),
        snap_down: Fx(8192),
        drop_through: None,
    }
}

fn staged(setup: Vec<PhysicsCommand>) -> (PhysicsConfig, CommandState) {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let state = CommandState::default()
        .stage(&config, &setup)
        .expect("valid setup")
        .state;
    (config, state)
}

fn walk(setup: Vec<PhysicsCommand>, delta: Vec2Fx) -> CharacterResult {
    let (config, state) = staged(setup);
    move_character(&config, &state, &movement(delta)).expect("character moves")
}

fn character(id: u64, at: WorldPos) -> PhysicsCommand {
    body(id, BodyKind::Kinematic, at)
}

#[test]
fn sweeps_along_the_floor_and_reports_ground() {
    let result = walk(
        vec![
            body(1, BodyKind::Static, units(0, -1)),
            character(2, raw(128)),
            solid(1, 1, Vec2Fx::ZERO, floor()),
            solid(2, 2, Vec2Fx::ZERO, circle()),
        ],
        Vec2Fx::new(Fx::from_int(2), Fx::ZERO),
    );
    assert_eq!(result.collider, ColliderId(2));
    assert_eq!(result.moved, Vec2Fx::new(Fx::from_int(2), Fx::ZERO));
    assert_eq!(
        result.ground,
        Some(GroundHit {
            collider: ColliderId(1),
            normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
        })
    );
}

#[test]
fn zero_motion_probes_the_ground_below() {
    let result = walk(
        vec![
            body(1, BodyKind::Static, units(0, -1)),
            character(2, raw(128)),
            solid(1, 1, Vec2Fx::ZERO, floor()),
            solid(2, 2, Vec2Fx::ZERO, circle()),
        ],
        Vec2Fx::ZERO,
    );
    assert_eq!(result.moved, Vec2Fx::ZERO);
    assert_eq!(result.ground.unwrap().collider, ColliderId(1));
}

#[test]
fn a_wall_stops_the_sweep_at_its_skin_distance() {
    let result = walk(
        vec![
            body(1, BodyKind::Static, units(0, -1)),
            character(2, raw(128)),
            body(3, BodyKind::Static, units(3, 0)),
            solid(1, 1, Vec2Fx::ZERO, floor()),
            solid(2, 2, Vec2Fx::ZERO, circle()),
            solid(3, 3, Vec2Fx::ZERO, wall()),
        ],
        Vec2Fx::new(Fx::from_int(4), Fx::ZERO),
    );
    assert!(result.moved.x.0 <= 130_944);
    assert!(result.moved.x.0 >= 130_944 - 2, "{:?}", result);
    assert_eq!(result.moved.y, Fx::ZERO);
    assert_eq!(result.ground.unwrap().collider, ColliderId(1));
}

#[test]
fn a_wall_slides_tangentially_without_losing_forward_motion() {
    let result = walk(
        vec![
            body(1, BodyKind::Static, units(0, -1)),
            character(2, raw(128)),
            body(3, BodyKind::Static, units(3, 0)),
            solid(1, 1, Vec2Fx::ZERO, floor()),
            solid(2, 2, Vec2Fx::ZERO, circle()),
            solid(3, 3, Vec2Fx::ZERO, wall()),
        ],
        Vec2Fx::new(Fx::from_int(2), Fx::from_int(1)),
    );
    assert_eq!(result.moved.x, Fx(130_941), "{:?}", result);
    assert_eq!(result.moved.y, Fx::from_int(1));
}
