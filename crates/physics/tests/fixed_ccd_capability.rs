//! The fixed factory claims moving-body CCD and the quality scenes it implies.

use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
}

fn body(id: u64, kind: BodyKind, at: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: at,
            velocity: Velocity::default(),
        },
    )
}

fn dynamic(ccd: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd,
        can_sleep: true,
    }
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

fn circle() -> ConvexShape {
    ConvexShape::Circle {
        radius: Fx::ONE.div(Fx::from_int(2)),
    }
}

fn backend(config: &PhysicsConfig) -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, config).unwrap()
}

fn relative_x(world: &dyn PhysicsBackend, id: u64) -> i64 {
    PhysicsConfig::default()
        .relative_raw(world.body(BodyId(id)).unwrap().pose.position)
        .unwrap()[0]
}

#[test]
fn the_fixed_factory_claims_ccd_motion() {
    assert!(FixedFactory::default().supports(Capability::CcdMotion));
}

#[test]
fn a_ccd_body_is_pushed_ahead_of_a_teleporting_kinematic_body() {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let mut world = backend(&config);
    world
        .step(&[
            body(1, dynamic(true), pose(-1, 0)),
            body(2, BodyKind::Kinematic, pose(1, 0)),
            collider(1, circle()),
            collider(2, circle()),
        ])
        .unwrap();
    world
        .step(&[
            PhysicsCommand::SetVelocity(
                BodyId(1),
                Velocity {
                    linear: v(120, 0),
                    angular: Fx::ZERO,
                },
            ),
            PhysicsCommand::SetKinematicTarget(BodyId(2), pose(-1, 0)),
        ])
        .unwrap();
    assert!(relative_x(world.as_ref(), 2) - relative_x(world.as_ref(), 1) >= 65_536 - 256);
}

#[test]
fn the_ccd_budget_reports_every_clamped_body_in_order() {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let mut budget = config.clone();
    budget.solver.ccd_budget = 1;
    let mut world = backend(&budget);
    world
        .step(&[
            body(1, dynamic(true), pose(-1, 0)),
            body(2, BodyKind::Kinematic, pose(1, 0)),
            body(3, BodyKind::Kinematic, pose(1, 0)),
            collider(1, circle()),
            collider(2, circle()),
            collider(3, circle()),
        ])
        .unwrap();
    let result = world
        .step(&[
            PhysicsCommand::SetVelocity(
                BodyId(1),
                Velocity {
                    linear: v(120, 0),
                    angular: Fx::ZERO,
                },
            ),
            PhysicsCommand::SetKinematicTarget(BodyId(2), pose(-1, 0)),
            PhysicsCommand::SetKinematicTarget(BodyId(3), pose(-1, 0)),
        ])
        .unwrap();
    assert!(!result.ccd_clamped.is_empty());
    assert!(result.ccd_clamped.windows(2).all(|ids| ids[0] < ids[1]));
    assert!(relative_x(world.as_ref(), 2) - relative_x(world.as_ref(), 1) >= 65_536 - 256);
    assert!(relative_x(world.as_ref(), 3) - relative_x(world.as_ref(), 1) >= 65_536 - 256);
}

#[test]
fn a_rotating_ccd_box_stops_before_it_turns_through_a_ceiling_tile() {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let mut world = backend(&config);
    let ceiling = TileCoord { x: 0, y: 1 };
    world
        .step(&[
            body(1, BodyKind::Static, pose(0, 0)),
            PhysicsCommand::InsertCollider(
                ColliderId(1),
                ColliderDef {
                    body: BodyId(1),
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::TileMap {
                        bounds: TileRect {
                            min: ceiling,
                            size: [1, 1],
                        },
                        solid: vec![ceiling],
                    },
                    filter: CollisionFilter::ALL,
                    material: Material::default(),
                    kind: ColliderKind::Solid,
                },
            ),
            body(2, dynamic(true), pose(0, 0)),
            collider(
                2,
                ConvexShape::Box {
                    half_extents: Vec2Fx::new(Fx(98_304), Fx(4_096)),
                },
            ),
        ])
        .unwrap();
    world
        .step(&[PhysicsCommand::SetVelocity(
            BodyId(2),
            Velocity {
                linear: Vec2Fx::ZERO,
                angular: Fx::from_int(15),
            },
        )])
        .unwrap();
    assert_ne!(
        world.body(BodyId(2)).unwrap().pose,
        Pose {
            rotation: Angle(1 << 30),
            ..Pose::default()
        }
    );
}
