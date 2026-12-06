//! A scene node and its cached world transform.

use crate::{NodeId, Transform, WorldTransform};
use serde::{Deserialize, Serialize};

/// One node in the hierarchy. Its local transform is authoritative; the world transform is a
/// cache that is recomputed only when this node or one of its ancestors is dirty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    /// The lookup name, unique among siblings in practice but not required by the graph.
    pub name: String,
    /// Whether the node and its subtree participate in gameplay and drawing.
    pub enabled: bool,
    /// Draw order among nodes, lower first.
    pub z: i32,
    /// The local transform.
    pub transform: Transform,
    pub(crate) parent: Option<NodeId>,
    pub(crate) children: Vec<NodeId>,
    pub(crate) world: Option<WorldTransform>,
    pub(crate) world_dirty: bool,
}

impl Node {
    /// A node with the default local transform.
    pub fn new(name: impl Into<String>) -> Node {
        Node {
            name: name.into(),
            enabled: true,
            z: 0,
            transform: Transform::default(),
            parent: None,
            children: Vec::new(),
            world: None,
            world_dirty: true,
        }
    }

    /// A node whose root transform places it at an absolute world position.
    pub fn at(name: impl Into<String>, position: fixed::WorldPos) -> Node {
        Node {
            transform: Transform::at(position),
            ..Node::new(name)
        }
    }

    /// Replaces the local transform.
    pub fn with_transform(mut self, transform: Transform) -> Node {
        self.transform = transform;
        self
    }

    /// Replaces the local rotation.
    pub fn with_rotation(mut self, rotation: fixed::Angle) -> Node {
        self.transform.rotation = rotation;
        self
    }

    /// Replaces the local per-axis scale.
    pub fn with_scale(mut self, scale: fixed::Vec2Fx) -> Node {
        self.transform.scale = scale;
        self
    }

    /// Replaces the z order.
    pub fn with_z(mut self, z: i32) -> Node {
        self.z = z;
        self
    }

    /// Sets the enabled flag.
    pub fn with_enabled(mut self, enabled: bool) -> Node {
        self.enabled = enabled;
        self
    }

    /// The parent id, or `None` for a root.
    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    /// The ordered child ids.
    pub fn children(&self) -> &[NodeId] {
        &self.children
    }

    /// The cached world transform, if it is currently clean.
    pub fn world_cached(&self) -> Option<WorldTransform> {
        if self.world_dirty { None } else { self.world }
    }
}
