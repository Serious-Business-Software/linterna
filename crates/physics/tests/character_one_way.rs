//! One-way platforms: solid from the front plane, passable from behind and through a drop.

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

fn platform(offset: Fx, half_height: Fx) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(1),
        ColliderDef {
            body: BodyId(1),
            local_pose: LocalPose {
                offset: Vec2Fx::new(Fx::ZERO, offset),
                rotation: Angle(0),
            },
            shape: ColliderShape::Convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx::from_int(2), half_height),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::OneWay {
                local_normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
            },
        },
    )
}

fn circle() -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(2),
        ColliderDef {
            body: BodyId(2),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Circle {
                radius: Fx(Fx::ONE.0 / 2),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn setup(start: WorldPos, collider: PhysicsCommand) -> Vec<PhysicsCommand> {
    vec![
        body(1, BodyKind::Static, units(0, 0)),
        body(2, BodyKind::Kinematic, start),
        collider,
        circle(),
    ]
}

fn movement(delta: Vec2Fx, drop_through: Option<ColliderId>) -> CharacterMove {
    CharacterMove {
        collider: ColliderId(2),
        delta,
        skin: Fx(128),
        min_ground_dot: Fx(46_341),
        max_step_height: Fx(32_768),
        min_step_depth: Fx(16_384),
        snap_down: Fx(8192),
        drop_through,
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

#[test]
fn a_character_lands_on_the_platform_from_above() {
    let result = walk(
        setup(raw(139_392), platform(Fx(65_536), Fx(8192))),
        movement(Vec2Fx::new(Fx::ZERO, Fx(-65_536)), None),
    );
    assert_eq!(result.moved, Vec2Fx::new(Fx::ZERO, Fx(-32_768)));
    assert_eq!(
        result.ground,
        Some(GroundHit {
            collider: ColliderId(1),
            normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
        })
    );
}

#[test]
fn a_character_passes_through_from_far_below() {
    let result = walk(
        setup(raw(40_000), platform(Fx(73_696), Fx(32))),
        movement(Vec2Fx::new(Fx::ZERO, Fx(32_768)), None),
    );
    assert_eq!(result.moved, Vec2Fx::new(Fx::ZERO, Fx(32_768)));
    assert_eq!(result.ground, None);
}

#[test]
fn a_character_within_the_skin_behind_the_plane_is_blocked() {
    let result = walk(
        setup(raw(40_768), platform(Fx(73_696), Fx(32))),
        movement(Vec2Fx::new(Fx::ZERO, Fx(32_768)), None),
    );
    assert_eq!(result.moved, Vec2Fx::ZERO);
    assert_eq!(result.ground, None);
}

#[test]
fn a_drop_through_id_bypasses_the_platform() {
    let result = walk(
        setup(raw(139_392), platform(Fx(65_536), Fx(8192))),
        movement(Vec2Fx::new(Fx::ZERO, Fx(-65_536)), Some(ColliderId(1))),
    );
    assert_eq!(result.moved, Vec2Fx::new(Fx::ZERO, Fx(-65_536)));
    assert_eq!(result.ground, None);
}
