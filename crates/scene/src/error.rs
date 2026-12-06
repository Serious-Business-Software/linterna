//! Errors from scene edits and prefab instancing.

use crate::NodeId;

/// A failed scene operation. Every variant names the node, path or prefab field involved.
#[derive(Debug, thiserror::Error)]
pub enum SceneError {
    /// No live node has that identifier.
    #[error("unknown node {0}")]
    UnknownNode(NodeId),
    /// A node name or path segment was empty.
    #[error("node names and path segments may not be empty")]
    EmptyName,
    /// A path is syntactically invalid.
    #[error("bad scene path {0:?}")]
    BadPath(String),
    /// No node matched a path.
    #[error("scene path {0:?} was not found")]
    PathNotFound(String),
    /// The requested parent is the node itself or one of its descendants.
    #[error("cannot parent {0} under {1}: that would create a cycle")]
    Cycle(NodeId, NodeId),
    /// A sibling index is outside the current child list.
    #[error("child index {index} is out of range for {parent}")]
    BadIndex { parent: NodeId, index: usize },
    /// A root index is outside the root list.
    #[error("root index {0} is out of range")]
    BadRootIndex(usize),
    /// A prefab contains two nodes with the same local id.
    #[error("prefab node id {0} is used more than once")]
    DuplicatePrefabId(u32),
    /// An override names a prefab node that does not exist.
    #[error("prefab {prefab:?} has no node matching {selector:?}")]
    PrefabNodeNotFound { prefab: String, selector: String },
    /// An override could not be applied to a prefab node.
    #[error("override for {node:?}: {message}")]
    BadOverride { node: String, message: String },
    /// A prefab or scene document could not be read or written as JSON.
    #[error("scene JSON: {0}")]
    Json(#[from] serde_json::Error),
}
