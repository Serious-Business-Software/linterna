//! World positions attached to events for presentation.

use fixed::{CHUNK_SHIFT, WorldPos};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A sparse set of positions keyed by the zero-based event index within a tick.
pub type EventPositions = BTreeMap<usize, EventPosition>;

/// A fixed-point world position stored in the usual chunk and local form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EventPosition(#[serde(with = "crate::serde_pos")] pub WorldPos);

impl EventPosition {
    /// Full-range offset from the listener in raw Q16.16 units.
    pub fn offset_from(self, listener: WorldPos) -> [i64; 2] {
        std::array::from_fn(|i| {
            let chunks = i64::from(self.0.chunk[i]) - i64::from(listener.chunk[i]);
            let local = i64::from(self.0.local[i].raw()) - i64::from(listener.local[i].raw());
            (chunks << CHUNK_SHIFT) + local
        })
    }
}
