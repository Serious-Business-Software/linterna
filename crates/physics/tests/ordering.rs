use fixed::{Fx, Vec2Fx};
use physics::*;

fn body(kind: BodyKind) -> BodyDef {
    BodyDef {
        kind,
        pose: Pose::default(),
        velocity: Velocity::default(),
    }
}

fn mover(body: BodyId) -> ColliderDef {
    ColliderDef {
        body,
        local_pose: LocalPose::default(),
        shape: ColliderShape::Convex(ConvexShape::Circle { radius: Fx::ONE }),
        filter: CollisionFilter::ALL,
        material: Material::default(),
        kind: ColliderKind::Solid,
    }
}

fn movement(collider: ColliderId) -> PhysicsCommand {
    PhysicsCommand::MoveCharacter(CharacterMove {
        collider,
        delta: Vec2Fx::ZERO,
        skin: Fx(1),
        min_ground_dot: Fx::ONE,
        max_step_height: Fx::ZERO,
        min_step_depth: Fx::ZERO,
        snap_down: Fx::ZERO,
        drop_through: None,
    })
}

#[test]
fn stages_regular_commands_before_sorted_characters_and_rejects_conflicts() {
    let config = PhysicsConfig::default();
    let empty = CommandState::default();
    let a = BodyId(1);
    let b = BodyId(2);
    let x = ColliderId(1);
    let y = ColliderId(2);
    let insert = [
        PhysicsCommand::InsertBody(a, body(BodyKind::Kinematic)),
        PhysicsCommand::InsertBody(b, body(BodyKind::Kinematic)),
        PhysicsCommand::InsertCollider(x, mover(a)),
        PhysicsCommand::InsertCollider(y, mover(b)),
    ];
    let commands = [vec![movement(y)], insert.to_vec(), vec![movement(x)]].concat();
    let prepared = empty.stage(&config, &commands).unwrap();
    assert_eq!(prepared.regular, insert);
    assert_eq!(
        prepared
            .characters
            .iter()
            .map(|m| m.collider)
            .collect::<Vec<_>>(),
        [x, y]
    );
    assert_eq!(prepared.state.tick(), 1);
    assert_eq!(empty.tick(), 0);
    let state = prepared.state;
    assert!(
        state
            .stage(
                &config,
                &[
                    movement(x),
                    PhysicsCommand::SetKinematicTarget(a, Pose::default())
                ]
            )
            .is_err()
    );
    assert!(state.stage(&config, &[movement(x), movement(x)]).is_err());
    assert_eq!(state.tick(), 1);
}

#[test]
fn removal_cascades_and_high_water_marks_survive_removal() {
    let config = PhysicsConfig::default();
    let state = CommandState::default();
    let a = BodyId(1);
    let b = BodyId(2);
    let x = ColliderId(1);
    let y = ColliderId(2);
    let j = JointId(1);
    let joint = JointDef {
        bodies: [a, b],
        anchors: [Vec2Fx::ZERO; 2],
        kind: JointKind::Revolute,
        collide_connected: false,
    };
    let state = state
        .stage(
            &config,
            &[
                PhysicsCommand::InsertBody(a, body(BodyKind::Kinematic)),
                PhysicsCommand::InsertBody(b, body(BodyKind::Static)),
                PhysicsCommand::InsertCollider(x, mover(a)),
                PhysicsCommand::InsertCollider(y, mover(a)),
                PhysicsCommand::InsertJoint(j, joint),
                PhysicsCommand::RemoveBody(a),
            ],
        )
        .unwrap()
        .state;
    assert_eq!(state.high_water(), [2, 2, 1]);
    assert!(state.body(a).is_none());
    assert!(state.body(b).is_some());
    assert!(state.collider(x).is_none());
    assert!(state.collider(y).is_none());
    assert!(state.joint(j).is_none());
    assert!(
        state
            .stage(
                &config,
                &[PhysicsCommand::InsertBody(a, body(BodyKind::Static))]
            )
            .is_err()
    );
}
