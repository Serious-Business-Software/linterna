//! Character step policy: half-unit steps need clearance and support across the minimum depth.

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

fn solid(id: u64, owner: u64, offset: Vec2Fx, shape: ConvexShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose {
                offset,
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

fn floor() -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx::from_int(8), Fx(Fx::ONE.0 / 2)),
    }
}

fn step(half_width: Fx) -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(half_width, Fx(16_384)),
    }
}

fn ceiling() -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx::from_int(4), Fx(4096)),
    }
}

fn movement() -> CharacterMove {
    CharacterMove {
        collider: ColliderId(2),
        delta: Vec2Fx::new(Fx::from_int(2), Fx::ZERO),
        skin: Fx(128),
        min_ground_dot: Fx(46_341),
        max_step_height: Fx(32_768),
        min_step_depth: Fx(16_384),
        snap_down: Fx(8192),
        drop_through: None,
    }
}

fn setup(half_width: Fx, ceiling_height: Option<Fx>) -> Vec<PhysicsCommand> {
    let mut setup = vec![
        body(1, BodyKind::Static, units(0, -1)),
        body(2, BodyKind::Kinematic, raw(128)),
        body(3, BodyKind::Static, units(0, 0)),
        solid(1, 1, Vec2Fx::ZERO, floor()),
        solid(2, 2, Vec2Fx::ZERO, circle()),
        solid(
            3,
            3,
            Vec2Fx::new(Fx::from_int(2), Fx(-16_384)),
            step(half_width),
        ),
    ];
    if let Some(height) = ceiling_height {
        setup.push(body(4, BodyKind::Static, units(0, 0)));
        setup.push(solid(4, 4, Vec2Fx::new(Fx::ZERO, height), ceiling()));
    }
    setup
}

fn walk(setup: Vec<PhysicsCommand>) -> CharacterResult {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let state = CommandState::default()
        .stage(&config, &setup)
        .expect("valid setup")
        .state;
    move_character(&config, &state, &movement()).expect("character moves")
}

#[test]
fn a_half_unit_step_is_climbed_with_walkable_support() {
    let result = walk(setup(Fx::ONE, None));
    assert_eq!(
        result.moved,
        Vec2Fx::new(Fx(131_011), Fx(32_768)),
        "{:?}",
        result
    );
    assert_eq!(
        result.ground,
        Some(GroundHit {
            collider: ColliderId(3),
            normal: Vec2Fx::new(Fx(-1), Fx::ONE),
        })
    );
}

#[test]
fn a_step_narrower_than_the_minimum_depth_is_rejected() {
    let result = walk(setup(Fx(4096), None));
    assert!(result.moved.x < Fx(100_000), "{:?}", result);
    assert_eq!(result.moved.y, Fx::ZERO, "{:?}", result);
    assert_eq!(result.ground.unwrap().collider, ColliderId(1));
}

#[test]
fn a_step_without_headroom_is_rejected() {
    let result = walk(setup(Fx::ONE, Some(Fx(49_152))));
    assert!(result.moved.x < Fx(100_000), "{:?}", result);
    assert_eq!(result.moved.y, Fx::ZERO, "{:?}", result);
    assert_eq!(result.ground.unwrap().collider, ColliderId(1));
}
