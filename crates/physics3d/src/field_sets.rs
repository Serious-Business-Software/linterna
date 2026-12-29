use crate::types::ColliderShape3d;
use crate::world::ColliderRecord;

pub(crate) fn is_ground(c: &ColliderRecord) -> bool {
    matches!(c.def.shape, ColliderShape3d::Field(_))
}
