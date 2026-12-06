//! The test backend follows only a supplied tape and restores the exact branch.

use fixed::{Fx, Vec2Fx, WorldPos};
use physics::scripted::{Frame, ScriptedFactory, Transition};
use physics::*;

#[test]
fn scripted_factory_rejects_unlisted_batches_and_restores_either_branch() {
    let config = PhysicsConfig::default();
    let id = BackendId::new("script", 1, 1);
    let body = BodyId(1);
    let setup = PhysicsCommand::InsertBody(
        body,
        BodyDef {
            kind: BodyKind::Kinematic,
            pose: Pose::default(),
            velocity: Velocity::default(),
        },
    );
    let at = |x| Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
        ..Pose::default()
    };
    let left = PhysicsCommand::SetKinematicTarget(body, at(-1));
    let right = PhysicsCommand::SetKinematicTarget(body, at(1));
    let final_frame = |pose| Frame {
        bodies: vec![(
            body,
            BodyState {
                pose,
                velocity: Velocity {
                    linear: Vec2Fx::ZERO,
                    angular: Fx::ZERO,
                },
                sleeping: false,
            },
        )],
        ..Frame::default()
    };
    let factory = ScriptedFactory::new(
        id.clone(),
        vec![
            Frame {
                transitions: vec![Transition {
                    commands: vec![setup],
                    next: 1,
                }],
                ..Frame::default()
            },
            Frame {
                transitions: vec![
                    Transition {
                        commands: vec![left.clone()],
                        next: 2,
                    },
                    Transition {
                        commands: vec![right.clone()],
                        next: 3,
                    },
                ],
                ..Frame::default()
            },
            final_frame(at(-1)),
            final_frame(at(1)),
        ],
    )
    .unwrap();
    let mut original = factory.create(&id, &config).unwrap();
    let first = factory.frames()[0].transitions[0].commands.clone();
    original.step(&first).unwrap();
    let checkpoint = original.snapshot();
    assert!(original.step(&[]).is_err());
    assert_eq!(original.snapshot(), checkpoint);
    original.step(&[left]).unwrap();
    let mut restored = factory.create(&id, &config).unwrap();
    restored.restore(&checkpoint).unwrap();
    restored.step(&[right]).unwrap();
    assert_eq!(restored.body(body).unwrap().pose, at(1));
    assert_ne!(original.state_hash(), restored.state_hash());
    let valid = restored.snapshot();
    let invalid = encode_checkpoint(&id, &config, 2, &[1, 0, 0, 0, 0, 0, 0, 0]).unwrap();
    assert!(restored.restore(&invalid).is_err());
    assert_eq!(restored.snapshot(), valid);
}
