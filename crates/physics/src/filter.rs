//! Collision filtering: which collider pairs may touch, sense, or be hit by a query.
//!
//! Masks apply in both directions, so two colliders interact only when each one's layers
//! intersect the other's mask. Sensors never act as solids, and one-way colliders act as solids
//! for ordinary rigid bodies.

use crate::*;

/// A collider's committed identity for pair rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColliderView {
    pub id: ColliderId,
    pub body: BodyId,
    pub filter: CollisionFilter,
    pub kind: ColliderKind,
}

impl ColliderView {
    /// The pair-rule view of a collider definition, whatever its shape.
    pub fn from_def(id: ColliderId, body: BodyId, def: &ColliderDef) -> Self {
        Self {
            id,
            body,
            filter: def.filter,
            kind: def.kind,
        }
    }
}

/// Solid contacts need two non-sensor colliders on different bodies whose masks intersect.
pub fn solid_pair(first: ColliderView, second: ColliderView) -> bool {
    first.id != second.id
        && first.body != second.body
        && !is_sensor(first.kind)
        && !is_sensor(second.kind)
        && first.filter.allows(second.filter)
}

/// Sensor overlaps need at least one sensor, different bodies, and intersecting masks.
pub fn sensor_pair(first: ColliderView, second: ColliderView) -> bool {
    first.id != second.id
        && first.body != second.body
        && (is_sensor(first.kind) || is_sensor(second.kind))
        && first.filter.allows(second.filter)
}

/// Whether a cast or ray may report this collider, with explicit sensor and one-way inclusion.
pub fn query_pair(query: QueryFilter, collider: ColliderView) -> bool {
    if query.exclude_body == Some(collider.body) {
        return false;
    }
    match collider.kind {
        ColliderKind::Sensor if !query.include_sensors => return false,
        ColliderKind::OneWay { .. } if !query.include_one_way => return false,
        _ => (),
    }
    query.collision.allows(collider.filter)
}

fn is_sensor(kind: ColliderKind) -> bool {
    matches!(kind, ColliderKind::Sensor)
}
