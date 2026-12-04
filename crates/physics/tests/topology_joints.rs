//! Joint topology round-trip and corruption tests for the shared codec.

use fixed::{Fx, Vec2Fx, WorldPos};
use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        rotation: Angle(0),
    }
}

fn body_commands() -> Vec<PhysicsCommand> {
    [
        (1, BodyKind::Static, pose(0, 0)),
        (2, BodyKind::Kinematic, pose(3, 4)),
    ]
    .into_iter()
    .map(|(id, kind, at)| {
        PhysicsCommand::InsertBody(
            BodyId(id),
            BodyDef {
                kind,
                pose: at,
                velocity: Velocity::default(),
            },
        )
    })
    .collect()
}

fn kinds() -> Vec<JointKind> {
    vec![
        JointKind::Distance {
            length: Fx::from_int(2),
        },
        JointKind::Revolute,
        JointKind::Prismatic {
            local_axis_a: Vec2Fx::new(Fx::ZERO, Fx::ONE),
            reference_angle: Angle(9),
            travel: Some([Fx::ONE.neg(), Fx::ONE]),
        },
        JointKind::Prismatic {
            local_axis_a: Vec2Fx::new(Fx::ONE, Fx::ZERO),
            reference_angle: Angle(0),
            travel: None,
        },
        JointKind::Weld {
            reference_angle: Angle(1 << 31),
        },
    ]
}

fn joint_command(id: u64, kind: JointKind) -> PhysicsCommand {
    PhysicsCommand::InsertJoint(
        JointId(id),
        JointDef {
            bodies: [BodyId(1), BodyId(2)],
            anchors: [v(1, 0), v(0, 1)],
            collide_connected: id % 2 == 1,
            kind,
        },
    )
}

fn joint_state(kinds: Vec<JointKind>) -> CommandState {
    let mut commands = body_commands();
    commands.extend(
        kinds
            .into_iter()
            .enumerate()
            .map(|(i, kind)| joint_command(i as u64 + 1, kind)),
    );
    CommandState::default()
        .stage(&PhysicsConfig::default(), &commands)
        .unwrap()
        .state
}

#[test]
fn joint_topology_round_trips_with_every_kind() {
    let state = joint_state(kinds());
    let bytes = state.encode().unwrap();
    let decoded = decode_command_state(&bytes).unwrap();
    assert_eq!(decoded, state);
    assert_eq!(decoded.encode().unwrap(), bytes);
    assert_eq!(decoded.tick(), 1);
    assert_eq!(decoded.high_water(), [2, 0, 5]);
    for (i, kind) in kinds().into_iter().enumerate() {
        let id = JointId(i as u64 + 1);
        let joint = decoded.joint(id).unwrap();
        assert_eq!(joint.kind, kind);
        assert_eq!(joint.bodies, [BodyId(1), BodyId(2)]);
        assert_eq!(joint, state.joint(id).unwrap());
    }
    for len in 0..bytes.len() {
        assert!(decode_command_state(&bytes[..len]).is_err());
    }
}

#[test]
fn decode_rejects_broken_joint_records() {
    let state = joint_state(vec![JointKind::Revolute]);
    let bytes = state.encode().unwrap();
    // Header 40, two bodies at 44 and 85, collider count at 126,
    // joint count at 130, joint id at 134, joint bodies at 142.
    const JOINT_BODIES: usize = 142;
    const JOINT_KIND: usize = 175;
    let mut missing = bytes.clone();
    missing[JOINT_BODIES + 8..JOINT_BODIES + 16].copy_from_slice(&9u64.to_le_bytes());
    assert_eq!(
        decode_command_state(&missing).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    let mut same = bytes.clone();
    same[JOINT_BODIES + 8..JOINT_BODIES + 16].copy_from_slice(&1u64.to_le_bytes());
    assert_eq!(
        decode_command_state(&same).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    let mut tag = bytes.clone();
    tag[JOINT_KIND] = 9;
    assert_eq!(
        decode_command_state(&tag).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    let mut flag = bytes.clone();
    flag[JOINT_KIND - 1] = 2;
    assert_eq!(
        decode_command_state(&flag).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
}
