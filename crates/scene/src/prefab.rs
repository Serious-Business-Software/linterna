//! Serializable subtree descriptions that instantiate fresh scene nodes.

use crate::{Component, Node, NodeId, NodeMap, Scene, SceneError, Transform};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

fn enabled_default() -> bool {
    true
}

/// A serializable subtree. Node ids are local to the prefab and map to fresh scene ids on every
/// instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(serialize = "C: Serialize", deserialize = "C: DeserializeOwned"))]
pub struct Prefab<C> {
    /// A descriptive name.
    pub name: String,
    /// The subtree root.
    pub root: PrefabNode<C>,
}

/// One node in a prefab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(serialize = "C: Serialize", deserialize = "C: DeserializeOwned"))]
pub struct PrefabNode<C> {
    /// The prefab-local id, unique within this prefab.
    pub id: u32,
    /// The node name.
    pub name: String,
    /// Whether the node is enabled.
    #[serde(default = "enabled_default")]
    pub enabled: bool,
    /// Draw order.
    #[serde(default)]
    pub z: i32,
    /// The local transform.
    pub transform: Transform,
    /// The node's component, if any.
    #[serde(default)]
    pub component: Option<C>,
    /// Ordered children, either plain nodes or nested prefab instances.
    #[serde(default)]
    pub children: Vec<PrefabChild<C>>,
}

/// A prefab child: a plain node or another prefab instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(serialize = "C: Serialize", deserialize = "C: DeserializeOwned"))]
pub enum PrefabChild<C> {
    /// A node written directly in this prefab.
    Node(PrefabNode<C>),
    /// A whole nested prefab.
    Prefab(PrefabInstance<C>),
}

/// A nested prefab and its per-instance overrides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(serialize = "C: Serialize", deserialize = "C: DeserializeOwned"))]
pub struct PrefabInstance<C> {
    /// The nested prefab.
    pub prefab: Box<Prefab<C>>,
    /// Field overrides applied to a copy before allocation.
    #[serde(default)]
    pub overrides: Vec<PrefabOverride>,
}

/// One override for one prefab node. `fields` is a JSON object merged into the node's JSON form,
/// so `{"component":{"health":5}}` changes one component field while `{"z":3}` changes z order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrefabOverride {
    /// The node name, numeric local id, or slash-separated path within the prefab.
    pub node: String,
    /// An object whose keys are merged into the selected node.
    pub fields: serde_json::Value,
}

/// Where an instantiated prefab landed and how its local ids were remapped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefabIds {
    /// The new root id.
    pub root: NodeId,
    /// The prefab-local index to new id map for the prefab's own nodes.
    pub nodes: NodeMap,
}

impl<C> Prefab<C> {
    /// Builds a prefab from a root node.
    pub fn new(name: impl Into<String>, root: PrefabNode<C>) -> Prefab<C> {
        Prefab {
            name: name.into(),
            root,
        }
    }

    /// Reads a prefab from JSON.
    pub fn from_json(text: &str) -> Result<Prefab<C>, SceneError>
    where
        C: DeserializeOwned,
    {
        Ok(serde_json::from_str(text)?)
    }

    /// Writes a prefab as JSON.
    pub fn to_json(&self) -> Result<String, SceneError>
    where
        C: Serialize,
    {
        Ok(serde_json::to_string(self)?)
    }
}

impl<C> PrefabNode<C> {
    /// Builds a prefab node with the given local id, name and transform.
    pub fn new(id: u32, name: impl Into<String>, transform: Transform) -> PrefabNode<C> {
        PrefabNode {
            id,
            name: name.into(),
            enabled: true,
            z: 0,
            transform,
            component: None,
            children: Vec::new(),
        }
    }

    /// Sets the enabled flag.
    pub fn with_enabled(mut self, enabled: bool) -> PrefabNode<C> {
        self.enabled = enabled;
        self
    }

    /// Sets the draw order.
    pub fn with_z(mut self, z: i32) -> PrefabNode<C> {
        self.z = z;
        self
    }

    /// Attaches a component.
    pub fn with_component(mut self, component: C) -> PrefabNode<C> {
        self.component = Some(component);
        self
    }

    /// Appends a plain child node.
    pub fn with_child(mut self, child: PrefabNode<C>) -> PrefabNode<C> {
        self.children.push(PrefabChild::Node(child));
        self
    }

    /// Appends a nested prefab instance.
    pub fn with_prefab(mut self, child: PrefabInstance<C>) -> PrefabNode<C> {
        self.children.push(PrefabChild::Prefab(child));
        self
    }
}

impl<C> PrefabInstance<C> {
    /// Wraps a prefab as a nested instance.
    pub fn new(prefab: Prefab<C>) -> PrefabInstance<C> {
        PrefabInstance {
            prefab: Box::new(prefab),
            overrides: Vec::new(),
        }
    }

    /// Appends an override.
    pub fn with_override(mut self, over: PrefabOverride) -> PrefabInstance<C> {
        self.overrides.push(over);
        self
    }
}

impl<C: Component> Prefab<C> {
    /// Instantiates this prefab at the scene root.
    pub fn instantiate(&self, scene: &mut Scene<C>) -> Result<PrefabIds, SceneError> {
        self.instantiate_at(scene, None)
    }

    /// Instantiates this prefab under an existing parent, or at the scene root.
    pub fn instantiate_at(
        &self,
        scene: &mut Scene<C>,
        parent: Option<NodeId>,
    ) -> Result<PrefabIds, SceneError> {
        self.instantiate_root(scene, parent, self.root.clone())
    }

    fn instantiate_root(
        &self,
        scene: &mut Scene<C>,
        parent: Option<NodeId>,
        root: PrefabNode<C>,
    ) -> Result<PrefabIds, SceneError> {
        let mut nodes = NodeMap::new();
        let mut pending = Vec::new();
        let root_id = allocate(&root, scene, parent, &mut nodes, &mut pending)?;
        for (id, mut component) in pending {
            component.remap_node_ids(&nodes);
            scene.set_component(id, component)?;
        }
        Ok(PrefabIds {
            root: root_id,
            nodes,
        })
    }
}

impl<C: Component> PrefabInstance<C> {
    /// Instantiates this nested prefab under a parent.
    pub fn instantiate_at(
        &self,
        scene: &mut Scene<C>,
        parent: Option<NodeId>,
    ) -> Result<PrefabIds, SceneError> {
        self.prefab
            .instantiate_root(scene, parent, self.prefab.root.clone())
    }
}

fn allocate<C: Component>(
    spec: &PrefabNode<C>,
    scene: &mut Scene<C>,
    parent: Option<NodeId>,
    nodes: &mut NodeMap,
    pending: &mut Vec<(NodeId, C)>,
) -> Result<NodeId, SceneError> {
    let local = NodeId::from_index(spec.id);
    if nodes.get(local).is_some() {
        return Err(SceneError::DuplicatePrefabId(spec.id));
    }
    let node = Node::new(spec.name.clone())
        .with_transform(spec.transform)
        .with_enabled(spec.enabled)
        .with_z(spec.z);
    let id = scene.add_node(parent, node)?;
    nodes.insert(local, id);
    if let Some(component) = spec.component.clone() {
        pending.push((id, component));
    }
    for child in &spec.children {
        match child {
            PrefabChild::Node(child) => {
                allocate(child, scene, Some(id), nodes, pending)?;
            }
            PrefabChild::Prefab(instance) => {
                instance.instantiate_at(scene, Some(id))?;
            }
        }
    }
    Ok(id)
}
