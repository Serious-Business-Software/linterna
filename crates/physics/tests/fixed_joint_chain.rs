//! A hanging revolute chain settles, sleeps, and restores a mid-swing checkpoint exactly.

use physics::*;
use std::sync::Arc;

const LINKS: u64 = 10;
const DRIFT: i64 = 512;

fn world() -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig::default(),
    )
    .unwrap()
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

fn dynamic() -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: true,
    }
}

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
}

fn circle(id: u64) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(id),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Circle { radius: Fx(32_768) }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn setup() -> Vec<PhysicsCommand> {
    let mut commands = vec![body(1, BodyKind::Static, pose(0, 0))];
    for link in 1..=LINKS {
        commands.push(body(link + 1, dynamic(), pose(0, -(link as i32))));
        commands.push(circle(link + 1));
        commands.push(PhysicsCommand::InsertJoint(
            JointId(link),
            JointDef {
                bodies: [BodyId(link), BodyId(link + 1)],
                anchors: [Vec2Fx::ZERO, Vec2Fx::new(Fx::ZERO, Fx::ONE)],
                collide_connected: false,
                kind: JointKind::Revolute,
            },
        ));
    }
    commands
}

fn relative(world: &PhysicsWorld, id: u64) -> [i64; 2] {
    let state = world.body(BodyId(id)).unwrap();
    PhysicsConfig::default()
        .relative_raw(state.pose.position)
        .unwrap()
}

#[test]
fn the_fixed_factory_claims_joint_load() {
    assert!(FixedFactory::default().supports(Capability::JointLoad));
}

#[test]
fn a_ten_link_chain_settles_and_sleeps() {
    let mut world = world();
    world.step(&setup()).unwrap();
    let mut slept_at = None;
    for tick in 0..600 {
        world.step(&[]).unwrap();
        if (2..=LINKS + 1).all(|id| world.body(BodyId(id)).unwrap().sleeping) {
            slept_at = Some(tick);
            break;
        }
    }
    assert!(slept_at.is_some(), "the chain never slept");
    for id in 2..=LINKS + 1 {
        let [x, y] = relative(&world, id);
        assert!(x.abs() <= DRIFT);
        assert!((y + (id as i64 - 1) * 65_536).abs() <= DRIFT * LINKS as i64);
    }
}

#[test]
fn a_checkpoint_mid_swing_restores_the_next_120_ticks_exactly() {
    let mut original = world();
    original.step(&setup()).unwrap();
    for _ in 0..30 {
        original.step(&[]).unwrap();
    }
    let checkpoint = original.checkpoint();
    let mut restored = world();
    restored.restore(&checkpoint).unwrap();
    assert_eq!(restored.state_hash(), original.state_hash());
    for tick in 0..120 {
        original.step(&[]).unwrap();
        restored.step(&[]).unwrap();
        assert_eq!(
            original.state_hash(),
            restored.state_hash(),
            "hash differs at continuation tick {tick}"
        );
    }
}

fn joint_setup(kind: JointKind) -> Vec<PhysicsCommand> {
    vec![
        body(1, BodyKind::Static, pose(0, 0)),
        body(2, dynamic(), pose(1, 0)),
        circle(1),
        circle(2),
        PhysicsCommand::InsertJoint(
            JointId(1),
            JointDef {
                bodies: [BodyId(1), BodyId(2)],
                anchors: [Vec2Fx::new(Fx::ONE, Fx::ZERO), Vec2Fx::ZERO],
                collide_connected: false,
                kind,
            },
        ),
    ]
}

fn kinds() -> [JointKind; 4] {
    [
        JointKind::Distance { length: Fx::ONE },
        JointKind::Revolute,
        JointKind::Prismatic {
            local_axis_a: Vec2Fx::new(Fx::ONE, Fx::ZERO),
            reference_angle: Angle(0),
            travel: Some([Fx::ZERO, Fx::ONE]),
        },
        JointKind::Weld {
            reference_angle: Angle(0),
        },
    ]
}

#[test]
fn every_joint_kind_holds_under_an_impulse() {
    let config = PhysicsConfig::default();
    for kind in kinds() {
        let mut world = world();
        let mut setup = joint_setup(kind);
        if matches!(kind, JointKind::Distance { .. })
            && let Some(PhysicsCommand::InsertJoint(_, joint)) = setup.last_mut()
        {
            joint.anchors[0] = Vec2Fx::ZERO;
        }
        world.step(&setup).unwrap();
        world
            .step(&[PhysicsCommand::ApplyImpulse {
                body: BodyId(2),
                linear: Vec2Fx::new(Fx::from_int(3), Fx::ONE),
                angular: Fx::ONE,
            }])
            .unwrap();
        let mut max_slide = 0;
        let mut max_turn = 0;
        for _ in 0..120 {
            world.step(&[]).unwrap();
            let state = world.body(BodyId(2)).unwrap();
            let [x, y] = config.relative_raw(state.pose.position).unwrap();
            let angle = state.pose.rotation.0;
            max_slide = max_slide.max(x - 65_536);
            max_turn = max_turn.max(angle.min(angle.wrapping_neg()));
            if matches!(kind, JointKind::Distance { .. }) {
                let radius = i64::from(Vec2Fx::new(Fx(x as i32), Fx(y as i32)).length_raw());
                assert!((radius - 65_536).abs() <= 512);
            } else {
                assert!(y.abs() <= 512);
                let max_x = if matches!(kind, JointKind::Prismatic { .. }) {
                    131_072
                } else {
                    65_536
                };
                assert!((65_536 - 512..=max_x + 512).contains(&x));
            }
            if matches!(kind, JointKind::Weld { .. } | JointKind::Prismatic { .. }) {
                assert!(angle.min(angle.wrapping_neg()) <= 1 << 20);
            }
        }
        match kind {
            JointKind::Revolute => assert!(max_turn > 1 << 20),
            JointKind::Prismatic { .. } => assert!(max_slide > 512),
            _ => (),
        }
    }
}

#[test]
fn connected_contacts_follow_the_joint_switch() {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    for collide_connected in [false, true] {
        let mut world = PhysicsWorld::new(
            Arc::new(FixedFactory::default()),
            fixed_backend_id(),
            config.clone(),
        )
        .unwrap();
        world
            .step(&[
                body(1, BodyKind::Static, pose(0, 0)),
                PhysicsCommand::InsertBody(
                    BodyId(2),
                    BodyDef {
                        kind: dynamic(),
                        pose: Pose {
                            position: WorldPos::from_units(Fx(49_152), Fx::ZERO),
                            ..Pose::default()
                        },
                        velocity: Velocity::default(),
                    },
                ),
                circle(1),
                circle(2),
                PhysicsCommand::InsertJoint(
                    JointId(1),
                    JointDef {
                        bodies: [BodyId(1), BodyId(2)],
                        anchors: [Vec2Fx::ZERO; 2],
                        collide_connected,
                        kind: JointKind::Prismatic {
                            local_axis_a: Vec2Fx::new(Fx::ONE, Fx::ZERO),
                            reference_angle: Angle(0),
                            travel: None,
                        },
                    },
                ),
            ])
            .unwrap();
        for _ in 0..60 {
            world.step(&[]).unwrap();
        }
        let [x, _] = config
            .relative_raw(world.body(BodyId(2)).unwrap().pose.position)
            .unwrap();
        if collide_connected {
            assert!(x >= 65_536 - 512);
        } else {
            assert!((x - 49_152).abs() <= 512);
        }
    }
}
