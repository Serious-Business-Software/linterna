//! PF-4: a character partway through a one-way platform lands on it when its feet are within the
//! skin of the surface and otherwise keeps going, for one-sided chains and convex `OneWay`
//! platforms alike.

use physics::*;
use std::sync::Arc;

const SKIN: Fx = Fx(128);

fn at(y: Fx) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::ZERO, y),
        rotation: Angle(0),
    }
}

fn body(id: u64, kind: BodyKind, pose: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose,
            velocity: Velocity::default(),
        },
    )
}

fn collider(id: u64, shape: ColliderShape, kind: ColliderKind) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(id),
            local_pose: LocalPose::default(),
            shape,
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind,
        },
    )
}

#[derive(Clone, Copy, Debug)]
enum Platform {
    /// A one-sided chain along y = 3 from (4, 3) to (-4, 3), front up.
    Chain,
    /// A convex `OneWay` box with half extents (4, 1/64), its top at y = 3.
    OneWay,
}

/// A static platform (ID 1) and a kinematic circle of radius 1/2 (ID 2) centred at `y`.
fn setup(platform: Platform, y: Fx) -> Vec<PhysicsCommand> {
    let three = Fx::from_int(3);
    let (pose, shape, kind) = match platform {
        Platform::Chain => (
            at(Fx::ZERO),
            ColliderShape::Chain(ChainShape {
                points: Arc::from(vec![
                    Vec2Fx::new(Fx::from_int(4), three),
                    Vec2Fx::new(Fx::from_int(-4), three),
                ]),
                closed: false,
                ghost: [None, None],
                sided: Sidedness::One,
                first_segment: 0,
            }),
            ColliderKind::Solid,
        ),
        Platform::OneWay => (
            at(three.sub(Fx::ratio(1, 64))),
            ColliderShape::Convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx::from_int(4), Fx::ratio(1, 64)),
            }),
            ColliderKind::OneWay {
                local_normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
            },
        ),
    };
    vec![
        body(1, BodyKind::Static, pose),
        body(2, BodyKind::Kinematic, at(y)),
        collider(1, shape, kind),
        collider(
            2,
            ColliderShape::Convex(ConvexShape::Circle {
                radius: Fx::ratio(1, 2),
            }),
            ColliderKind::Solid,
        ),
    ]
}

fn walk(platform: Platform, y: Fx, delta: Vec2Fx) -> CharacterResult {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let state = CommandState::default()
        .stage(&config, &setup(platform, y))
        .expect("valid setup")
        .state;
    let request = CharacterMove {
        collider: ColliderId(2),
        delta,
        skin: SKIN,
        min_ground_dot: Fx(46_341),
        max_step_height: Fx::ratio(1, 2),
        min_step_depth: Fx::ratio(1, 4),
        snap_down: Fx::ratio(1, 8),
        drop_through: None,
    };
    move_character(&config, &state, &request).expect("character moves")
}

fn down() -> Vec2Fx {
    Vec2Fx::new(Fx::ZERO, Fx::ONE.neg())
}

#[test]
fn a_character_partway_through_a_one_way_platform_falls_or_lands() {
    let three = Fx::from_int(3);
    for platform in [Platform::Chain, Platform::OneWay] {
        // Feet more than the skin below the line: the character keeps falling, with no ground.
        for y in [
            three.add(Fx::ratio(1, 4)),
            three.add(Fx::ratio(1, 16)),
            three.sub(Fx::ratio(1, 4)),
        ] {
            let result = walk(platform, y, down());
            assert_eq!(result.moved, down(), "{platform:?} from y {y:?}");
            assert_eq!(result.ground, None, "{platform:?} from y {y:?}");
            // At a jump apex the same character could still be rising: it carries on up too.
            let up = Vec2Fx::new(Fx::ZERO, Fx::ONE);
            assert_eq!(
                walk(platform, y, up).moved,
                up,
                "{platform:?} rising from {y:?}"
            );
        }

        // Feet within the skin below the line: the character lands and stands on the platform.
        let landed = three.add(Fx::ratio(1, 2)).sub(Fx(64));
        let ground = Some(GroundHit {
            collider: ColliderId(1),
            normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
        });
        let result = walk(platform, landed, down());
        assert_eq!(result.moved, Vec2Fx::ZERO, "{platform:?} lands");
        assert_eq!(result.ground, ground, "{platform:?} lands");
        // Standing there it can walk along the platform and jump off it.
        let right = Vec2Fx::new(Fx::ONE, Fx::ZERO);
        let result = walk(platform, landed, right);
        assert_eq!(result.moved, right, "{platform:?} walks");
        assert_eq!(result.ground, ground, "{platform:?} walks");
        let up = Vec2Fx::new(Fx::ZERO, Fx::ONE);
        assert_eq!(walk(platform, landed, up).moved, up, "{platform:?} jumps");
    }
}
