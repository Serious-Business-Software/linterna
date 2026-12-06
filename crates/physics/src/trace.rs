//! Shared headless trace collection for physics profile parity.

use crate::scripted::{Frame, ScriptedFactory, Transition};
use crate::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceTick {
    pub tick: u64,
    pub hash: StateHash,
    pub sensors: Vec<SensorEvent>,
    pub checkpoint: Vec<u8>,
}

pub fn run_trace(
    world: &mut dyn PhysicsBackend,
    batches: &[Vec<PhysicsCommand>],
) -> Result<Vec<TraceTick>, PhysicsError> {
    batches
        .iter()
        .map(|batch| {
            let result = world.step(batch)?;
            Ok(TraceTick {
                tick: result.tick,
                hash: world.state_hash(),
                sensors: result.sensors,
                checkpoint: world.snapshot(),
            })
        })
        .collect()
}

pub fn native_script_trace() -> Result<Vec<TraceTick>, PhysicsError> {
    script_trace(None)
}

pub fn restore_script_trace(checkpoint: &[u8]) -> Result<Vec<TraceTick>, PhysicsError> {
    script_trace(Some(checkpoint))
}

/// The wasm build uses the same trace inputs and codec as native.
#[cfg(target_arch = "wasm32")]
pub fn wasm_trace_entry(checkpoint: Option<&[u8]>) -> Result<Vec<TraceTick>, PhysicsError> {
    // TODO(snapshot/game-wiring): Bind this to the headless wasm host and exchange checkpoints.
    script_trace(checkpoint)
}

fn script_trace(checkpoint: Option<&[u8]>) -> Result<Vec<TraceTick>, PhysicsError> {
    let id = BackendId::new("scripted-trace", 1, 1);
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let at = |x| Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
        ..Pose::default()
    };
    let body = |id, kind, x| {
        PhysicsCommand::InsertBody(
            BodyId(id),
            BodyDef {
                kind,
                pose: at(x),
                velocity: Velocity::default(),
            },
        )
    };
    let collider = |id, kind| {
        PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                body: BodyId(id),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Circle { radius: Fx::ONE }),
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind,
            },
        )
    };
    let batches = [
        vec![
            body(1, BodyKind::Static, 0),
            body(2, BodyKind::Kinematic, 3),
            collider(1, ColliderKind::Sensor),
            collider(2, ColliderKind::Solid),
        ],
        vec![PhysicsCommand::SetKinematicTarget(BodyId(2), at(1))],
        vec![PhysicsCommand::RemoveCollider(ColliderId(1))],
        vec![],
    ];
    let mut frames = vec![Frame::default(); batches.len() + 1];
    for (i, batch) in batches.iter().enumerate() {
        frames[i].transitions.push(Transition {
            commands: batch.clone(),
            next: i as u32 + 1,
        });
    }
    for (tick, edge) in [(2, SensorEdge::Enter), (3, SensorEdge::Exit)] {
        frames[tick].sensors.push(SensorEvent {
            pair: [ColliderId(1), ColliderId(2)],
            edge,
        });
    }
    let factory = ScriptedFactory::new(id.clone(), frames)?;
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory)?;
    let mut world = registry.create(&id, &config)?;
    let mut first = 0;
    if let Some(bytes) = checkpoint {
        let checkpoint = decode_checkpoint(&id, &config, bytes)?;
        first = usize::try_from(checkpoint.tick).map_err(|_| PhysicsError::InvalidCheckpoint)?;
        world.restore(bytes)?;
    }
    run_trace(
        world.as_mut(),
        batches
            .get(first..)
            .ok_or(PhysicsError::InvalidCheckpoint)?,
    )
}
