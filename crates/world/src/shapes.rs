//! The vector shape layer beside tile maps (shapes and maps contract). Its IDs land first, because
//! physics keys streamed colliders by them.

use serde::{Deserialize, Serialize};

/// A shape's ID in its layer. 0 is never valid, and IDs are never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ShapeId(pub u32);
