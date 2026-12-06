//! The scene graph, its node storage and its world-transform cache.

use crate::{Node, NodeId, Position, SceneError, WorldTransform};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Slot {
    generation: u32,
    value: Option<Node>,
}

/// A deterministic scene graph. Nodes are stored in stable generational slots and children are
/// ordered, so depth-first traversal has one fixed order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scene<C = ()> {
    slots: Vec<Slot>,
    roots: Vec<NodeId>,
    pub(crate) components: Vec<(NodeId, C)>,
    #[serde(skip)]
    recomputes: u64,
}

impl<C> Default for Scene<C> {
    fn default() -> Self {
        Scene::new()
    }
}

impl<C> Scene<C> {
    /// An empty scene.
    pub fn new() -> Scene<C> {
        Scene {
            slots: Vec::new(),
            roots: Vec::new(),
            components: Vec::new(),
            recomputes: 0,
        }
    }

    /// How many world transforms have been recomputed on this scene.
    pub fn world_recomputes(&self) -> u64 {
        self.recomputes
    }

    fn live_index(&self, id: NodeId) -> Result<usize, SceneError> {
        let index = id.index() as usize;
        match self.slots.get(index) {
            Some(slot) if slot.generation == id.generation() && slot.value.is_some() => Ok(index),
            _ => Err(SceneError::UnknownNode(id)),
        }
    }

    fn allocate(&mut self, node: Node) -> NodeId {
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if slot.value.is_none() {
                slot.value = Some(node);
                return NodeId::new(index as u32, slot.generation);
            }
        }
        let index = self.slots.len() as u32;
        self.slots.push(Slot {
            generation: 1,
            value: Some(node),
        });
        NodeId::new(index, 1)
    }

    /// Adds a fresh root node.
    pub fn add_root(&mut self, mut node: Node) -> NodeId {
        node.parent = None;
        node.children.clear();
        node.world = None;
        node.world_dirty = true;
        let id = self.allocate(node);
        self.roots.push(id);
        id
    }

    /// Adds a fresh child under `parent`, converting a world position into a parent-relative one.
    pub fn add_child(&mut self, parent: NodeId, mut node: Node) -> Result<NodeId, SceneError> {
        let parent_world = self.world_transform(parent)?;
        if let Position::World(position) = node.transform.position {
            node.transform.position = Position::Offset(parent_world.inverse_point(position));
        }
        node.parent = Some(parent);
        node.children.clear();
        node.world = None;
        node.world_dirty = true;
        let id = self.allocate(node);
        let parent_index = self.live_index(parent)?;
        self.slots[parent_index]
            .value
            .as_mut()
            .expect("parent is live")
            .children
            .push(id);
        Ok(id)
    }

    /// Borrows a live node.
    pub fn node(&self, id: NodeId) -> Result<&Node, SceneError> {
        let index = self.live_index(id)?;
        Ok(self.slots[index].value.as_ref().expect("live slot"))
    }

    /// Borrows a live node for editing. The node and its descendants are marked dirty because the
    /// caller may change the local transform.
    pub fn node_mut(&mut self, id: NodeId) -> Result<&mut Node, SceneError> {
        let index = self.live_index(id)?;
        self.mark_dirty(index);
        Ok(self.slots[index].value.as_mut().expect("live slot"))
    }

    fn mark_dirty(&mut self, index: usize) {
        let mut stack = vec![index];
        while let Some(index) = stack.pop() {
            let Some(node) = self.slots[index].value.as_mut() else {
                continue;
            };
            node.world_dirty = true;
            stack.extend(node.children.iter().map(|id| id.index() as usize));
        }
    }

    fn parent_world(&self, index: usize) -> Result<Option<WorldTransform>, SceneError> {
        let parent = self.slots[index].value.as_ref().expect("live slot").parent;
        match parent {
            Some(parent) => {
                let parent_index = self.live_index(parent)?;
                Ok(Some(
                    self.slots[parent_index]
                        .value
                        .as_ref()
                        .expect("live slot")
                        .world
                        .expect("the parent was recomputed first"),
                ))
            }
            None => Ok(None),
        }
    }

    /// Returns the world transform for a live node, recomputing only dirty nodes on its ancestor
    /// chain and leaving clean sibling subtrees untouched.
    pub fn world_transform(&mut self, id: NodeId) -> Result<WorldTransform, SceneError> {
        let index = self.live_index(id)?;
        let mut chain = Vec::new();
        let mut current = Some(index);
        while let Some(index) = current {
            let node = self.slots[index].value.as_ref().expect("live slot");
            if !node.world_dirty && node.world.is_some() {
                break;
            }
            chain.push(index);
            current = match node.parent {
                Some(parent) => Some(self.live_index(parent)?),
                None => None,
            };
        }
        for index in chain.into_iter().rev() {
            let local = self.slots[index]
                .value
                .as_ref()
                .expect("live slot")
                .transform;
            let world = match self.parent_world(index)? {
                Some(parent) => parent.compose(local),
                None => WorldTransform::root(local),
            };
            let node = self.slots[index].value.as_mut().expect("live slot");
            node.world = Some(world);
            node.world_dirty = false;
            self.recomputes += 1;
        }
        Ok(self.slots[index]
            .value
            .as_ref()
            .expect("live slot")
            .world
            .expect("computed above"))
    }
}
