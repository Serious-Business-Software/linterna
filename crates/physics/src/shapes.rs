//! The one mapping from a shape layer to colliders (shapes and maps contract, fixed rule 15):
//! each boundary run becomes one keyed chain on `STREAM_BODY`.

use fixed::WorldPos;
use world::shapes::{MAX_RUN_SEGMENTS, ShapeClass, ShapeFlags, ShapeId, ShapeLayer};

use crate::keyed::{STREAM_BODY, shape_collider};
use crate::{
    Angle, ChainShape, ColliderDef, ColliderId, ColliderKind, ColliderShape, CollisionFilter,
    LocalPose, MAX_CHAIN_POINTS, Material, PhysicsError,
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
