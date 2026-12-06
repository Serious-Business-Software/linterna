//! Character slope policy: 45 degree faces are walkable, steeper faces are not climbed.

use physics::*;

fn units(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn raw(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx(x), Fx(y))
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

fn solid(id: u64, owner: u64, shape: ConvexShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(shape),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn at(x: Fx, y: Fx) -> WorldPos {
    WorldPos::from_units(x, y)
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

fn slope(rise: i32) -> ConvexShape {
    ConvexShape::Polygon {
        vertices: vec![
            Vec2Fx::new(Fx::ZERO, Fx::ZERO),
            Vec2Fx::new(Fx::from_int(4), Fx::ZERO),
            Vec2Fx::new(Fx::from_int(4), Fx::from_int(rise)),
        ],
    }
}

fn movement(delta: Vec2Fx, min_ground_dot: Fx) -> CharacterMove {
    CharacterMove {
        collider: ColliderId(2),
        delta,
        skin: Fx(128),
        min_ground_dot,
        max_step_height: Fx(32_768),
        min_step_depth: Fx(16_384),
        snap_down: Fx(8192),
        drop_through: None,
    }
}

fn walk(setup: Vec<PhysicsCommand>, request: CharacterMove) -> CharacterResult {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let state = CommandState::default()
        .stage(&config, &setup)
        .expect("valid setup")
        .state;
    move_character(&config, &state, &request).expect("character moves")
}

fn slope_setup(rise: i32, start: WorldPos) -> Vec<PhysicsCommand> {
    vec![
        body(1, BodyKind::Static, units(0, -1)),
        body(2, BodyKind::Kinematic, start),
        body(3, BodyKind::Static, units(0, 0)),
        solid(1, 1, floor()),
        solid(2, 2, circle()),
        solid(3, 3, slope(rise)),
    ]
}

#[test]
fn a_forty_five_degree_slope_is_walkable_and_grounded() {
    let result = walk(
        slope_setup(4, raw(-131_072, 128)),
        movement(Vec2Fx::new(Fx::from_int(3), Fx::ZERO), Fx(46_213)),
    );
    assert_eq!(
        result.moved,
        Vec2Fx::new(Fx(117_445), Fx(32_768)),
        "{:?}",
        result
    );
    assert_eq!(
        result.ground,
        Some(GroundHit {
            collider: ColliderId(3),
            normal: Vec2Fx::new(Fx(-46_344), Fx(46_338)),
        })
    );
}

#[test]
fn a_steeper_slope_is_not_climbed() {
    let result = walk(
        slope_setup(8, raw(-131_072, 128)),
        movement(Vec2Fx::new(Fx::from_int(3), Fx::ZERO), Fx(46_341)),
    );
    assert!(result.moved.x < Fx(100_000), "{:?}", result);
    assert_eq!(result.moved.y, Fx::ZERO, "{:?}", result);
    assert_eq!(result.ground.unwrap().collider, ColliderId(1));
}

#[test]
fn the_ground_threshold_holds_on_both_sides_of_forty_five_degrees() {
    let start = at(Fx::from_int(2), Fx::from_int(3));
    for (threshold, expected) in [(Fx(46_000), true), (Fx(46_600), false)] {
        let result = walk(
            slope_setup(4, start),
            movement(Vec2Fx::new(Fx::ZERO, Fx(-65_536)), threshold),
        );
        assert_eq!(result.ground.is_some(), expected, "{:?}", result);
        if expected {
            assert_eq!(result.ground.unwrap().collider, ColliderId(3));
        }
    }
}
