//! The one mapping from a shape layer to colliders (shapes and maps contract, fixed rule 15):
//! each boundary run becomes one keyed chain on `STREAM_BODY`.

use fixed::WorldPos;
use std::collections::BTreeMap;
use world::shapes::{MAX_RUN_SEGMENTS, ShapeChange, ShapeClass, ShapeFlags, ShapeId, ShapeLayer};

use crate::keyed::{STREAM_BODY, shape_collider};
use crate::{
    Angle, ChainShape, ColliderDef, ColliderId, ColliderKind, ColliderShape, CollisionFilter,
    LocalPose, MAX_CHAIN_POINTS, Material, PhysicsCommand, PhysicsError, PhysicsWorld,
};

const _: () = assert!(MAX_RUN_SEGMENTS + 1 == MAX_CHAIN_POINTS);

/// How a game's shapes collide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeColliderSettings {
    pub filter: CollisionFilter,
    pub material: Material,
}

/// Maps a shape's class and flags to its collider settings; `None` gives it no colliders.
pub trait ShapePolicy {
    fn collider(&self, class: ShapeClass, flags: ShapeFlags) -> Option<ShapeColliderSettings>;
}

/// The colliders of one shape: a solid chain per boundary run on `STREAM_BODY`, keyed by layer,
/// shape, ring and piece, with its local offset at the shape's anchor relative to `origin`.
/// Empty for a shape the policy maps to `None`; an unknown shape is `InvalidValue`.
pub fn shape_colliders(
    layer_index: u8,
    layer: &ShapeLayer,
    id: ShapeId,
    policy: &dyn ShapePolicy,
    origin: WorldPos,
) -> Result<Vec<(ColliderId, ColliderDef)>, PhysicsError> {
    let shape = layer
        .get(id)
        .ok_or(PhysicsError::InvalidValue("unknown shape"))?;
    let Some(settings) = policy.collider(shape.class, shape.flags) else {
        return Ok(Vec::new());
    };
    let local_pose = LocalPose {
        offset: origin.delta_to(shape.anchor),
        rotation: Angle(0),
    };
    let runs = layer.boundary(id).unwrap_or_default();
    runs.into_iter()
        .map(|run| {
            let key = shape_collider(layer_index, id, run.ring, run.piece)?;
            let chain = ChainShape {
                points: run.points,
                closed: run.closed,
                ghost: run.ghost,
                sided: run.sided,
                first_segment: run.first_segment,
            };
            let def = ColliderDef {
                body: STREAM_BODY,
                local_pose,
                shape: ColliderShape::Chain(chain),
                filter: settings.filter,
                material: settings.material,
                kind: ColliderKind::Solid,
            };
            Ok((key, def))
        })
        .collect()
}

/// Commands that bring the topology's keyed colliders of `layer_index` to exactly the colliders
/// of every resident shape (fixed rule 15). This re-derives every resident shape, the superset
/// the rule allows, so neighbors whose seams opened or closed heal from any starting topology,
/// including shapes whose every edge was shared. `changed` lists the game's edits; an `Added` or
/// `Replaced` shape the layer does not hold is `InvalidValue`. The batch removes, ascending,
/// every keyed collider of the layer that is unwanted or differs, then inserts, ascending, every
/// wanted one the topology lacks or holds differently. Offsets are relative to `STREAM_BODY`'s
/// position, so that body must exist.
pub fn sync_commands(
    world: &PhysicsWorld,
    layer_index: u8,
    layer: &ShapeLayer,
    changed: &[ShapeChange],
    policy: &dyn ShapePolicy,
    resident: &dyn Fn(ShapeId) -> bool,
) -> Result<Vec<PhysicsCommand>, PhysicsError> {
    for change in changed {
        if let ShapeChange::Added(id) | ShapeChange::Replaced(id) = *change {
            layer
                .get(id)
                .ok_or(PhysicsError::InvalidValue("unknown shape"))?;
        }
    }
    let topology = world
        .topology()
        .ok_or(PhysicsError::InvalidValue("no topology"))?;
    let origin = topology
        .body(STREAM_BODY)
        .ok_or(PhysicsError::MissingBody(STREAM_BODY))?
        .pose
        .position;
    let mut wanted = BTreeMap::new();
    for (id, _) in layer.iter().filter(|&(id, _)| resident(id)) {
        wanted.extend(shape_colliders(layer_index, layer, id, policy, origin)?);
    }
    let first = shape_collider(layer_index, ShapeId(0), 0, 0)?;
    let last = shape_collider(layer_index, ShapeId(u32::MAX), (1 << 9) - 1, (1 << 15) - 1)?;
    let existing = topology.colliders.range(first..=last);
    let stale = existing.filter(|&(id, def)| wanted.get(id) != Some(def));
    let mut commands: Vec<_> = stale
        .map(|(&id, _)| PhysicsCommand::RemoveCollider(id))
        .collect();
    for (id, def) in wanted {
        if topology.collider(id) != Some(&def) {
            commands.push(PhysicsCommand::InsertCollider(id, def));
        }
    }
    Ok(commands)
}
