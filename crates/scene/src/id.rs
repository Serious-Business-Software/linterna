//! Stable generational node identifiers.

use core::fmt;
use serde::{Deserialize, Serialize};

/// A stable reference to a scene node. Reusing a removed slot gives it a new generation, so an old
/// identifier never reaches the new node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NodeId {
    index: u32,
    generation: u32,
}

impl NodeId {
    /// Builds an identifier from its slot index and generation.
    pub const fn new(index: u32, generation: u32) -> NodeId {
        NodeId { index, generation }
    }

    /// A generation-zero placeholder for a prefab-local node, addressed by its index.
    pub const fn from_index(index: u32) -> NodeId {
        NodeId {
            index,
            generation: 0,
        }
    }

    /// The slot index.
    pub const fn index(self) -> u32 {
        self.index
    }

    /// The slot generation that must still match for this identifier to be live.
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.index, self.generation)
    }
}
