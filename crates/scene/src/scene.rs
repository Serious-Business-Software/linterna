//! The scene graph, its node storage and its world-transform cache.

use crate::{ComponentStore, Node, NodeId, Position, SceneError, WorldTransform};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, sync::OnceLock};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Slot {
    pub(crate) generation: u32,
    pub(crate) value: Option<Node>,
}

/// A deterministic scene graph. Nodes are stored in stable generational slots and children are
/// ordered, so depth-first traversal has one fixed order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scene<C = ()> {
    pub(crate) slots: Vec<Slot>,
    roots: Vec<NodeId>,
    pub(crate) components: ComponentStore<C>,
    #[serde(skip)]
    recomputes: u64,
    // Derived from slots on first use after deserialization.
    #[serde(skip)]
    free: OnceLock<BTreeSet<usize>>,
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
            components: ComponentStore::new(),
            recomputes: 0,
            free: Default::default(),
        }
    }

    /// The number of live nodes, not counting removed slots.
    pub fn len(&self) -> usize {
        self.slots.len() - self.free_indices().len()
    }

    fn free_indices(&self) -> &BTreeSet<usize> {
        self.free.get_or_init(|| {
            self.slots
                .iter()
                .enumerate()
                .filter_map(|(i, s)| s.value.is_none().then_some(i))
                .collect()
        })
    }

    /// Whether the scene has no live nodes.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The root ids in sibling order.
    pub fn roots(&self) -> &[NodeId] {
        &self.roots
    }

    /// How many world transforms have been recomputed on this scene.
    pub fn world_recomputes(&self) -> u64 {
        self.recomputes
    }

    /// Resets the diagnostic recompute counter.
    pub fn reset_world_recomputes(&mut self) {
        self.recomputes = 0;
    }

    fn live_index(&self, id: NodeId) -> Result<usize, SceneError> {
        let index = id.index() as usize;
        match self.slots.get(index) {
            Some(slot) if slot.generation == id.generation() && slot.value.is_some() => Ok(index),
            _ => Err(SceneError::UnknownNode(id)),
        }
    }

    fn allocate(&mut self, node: Node) -> NodeId {
        self.free_indices();
        if let Some(index) = self.free.get_mut().expect("initialized").pop_first() {
            let slot = &mut self.slots[index];
            slot.value = Some(node);
            return NodeId::new(index as u32, slot.generation);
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

    /// Adds a root when `parent` is `None`, or a child otherwise.
    pub fn add_node(&mut self, parent: Option<NodeId>, node: Node) -> Result<NodeId, SceneError> {
        match parent {
            Some(parent) => self.add_child(parent, node),
            None => Ok(self.add_root(node)),
        }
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

    /// The parent of a live node.
    pub fn parent(&self, id: NodeId) -> Result<Option<NodeId>, SceneError> {
        Ok(self.node(id)?.parent)
    }

    /// The ordered children of a live node.
    pub fn children(&self, id: NodeId) -> Result<&[NodeId], SceneError> {
        Ok(&self.node(id)?.children)
    }

    fn mark_dirty(&mut self, index: usize) {
        let mut stack = vec![index];
        while let Some(index) = stack.pop() {
            let Some(node) = self.slots[index].value.as_mut() else {
                continue;
            };
            // A clean descendant requires a clean ancestor chain.
            if node.world_dirty {
                continue;
            }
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

    /// The component store.
    pub fn components(&self) -> &ComponentStore<C> {
        &self.components
    }

    /// The component store for direct edits.
    pub fn components_mut(&mut self) -> &mut ComponentStore<C> {
        &mut self.components
    }

    /// Attaches a component to a live node, returning the one it replaced.
    pub fn set_component(&mut self, id: NodeId, component: C) -> Result<Option<C>, SceneError> {
        self.live_index(id)?;
        Ok(self.components.insert(id, component))
    }

    /// Borrows a node's component.
    pub fn component(&self, id: NodeId) -> Result<Option<&C>, SceneError> {
        self.live_index(id)?;
        Ok(self.components.get(id))
    }

    /// Mutably borrows a node's component.
    pub fn component_mut(&mut self, id: NodeId) -> Result<Option<&mut C>, SceneError> {
        self.live_index(id)?;
        Ok(self.components.get_mut(id))
    }

    /// Removes a node's component.
    pub fn remove_component(&mut self, id: NodeId) -> Result<Option<C>, SceneError> {
        self.live_index(id)?;
        Ok(self.components.remove(id))
    }

    /// Depth-first traversal in root order, then child order.
    pub fn walk(&self) -> Walk<'_, C> {
        Walk {
            scene: self,
            stack: self.roots.iter().rev().copied().collect(),
        }
    }

    /// Depth-first node references in traversal order.
    pub fn iter(&self) -> impl Iterator<Item = &Node> {
        self.walk().map(|(_, node)| node)
    }

    /// Depth-first node ids in traversal order.
    pub fn iter_ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.walk().map(|(id, _)| id)
    }

    /// Finds the first node with this name in depth-first order.
    pub fn find(&self, name: &str) -> Option<NodeId> {
        self.walk()
            .find(|(_, node)| node.name == name)
            .map(|(id, _)| id)
    }

    /// Resolves a slash-separated path from the roots, such as `"player/arm/hand"`.
    pub fn find_path(&self, path: &str) -> Result<NodeId, SceneError> {
        if path.is_empty() || path.starts_with('/') || path.ends_with('/') {
            return Err(SceneError::BadPath(path.to_string()));
        }
        let mut segments = path.split('/');
        let first = segments
            .next()
            .ok_or_else(|| SceneError::BadPath(path.to_string()))?;
        if first.is_empty() {
            return Err(SceneError::BadPath(path.to_string()));
        }
        let mut current = self
            .roots
            .iter()
            .copied()
            .find(|id| self.node(*id).is_ok_and(|node| node.name == first))
            .ok_or_else(|| SceneError::PathNotFound(path.to_string()))?;
        for segment in segments {
            if segment.is_empty() {
                return Err(SceneError::BadPath(path.to_string()));
            }
            current = self
                .children(current)?
                .iter()
                .copied()
                .find(|id| self.node(*id).is_ok_and(|node| node.name == segment))
                .ok_or_else(|| SceneError::PathNotFound(path.to_string()))?;
        }
        Ok(current)
    }

    /// Removes a node and its whole subtree. Removed ids become stale and their slots are reused
    /// only with a new generation.
    pub fn remove(&mut self, id: NodeId) -> Result<(), SceneError> {
        let index = self.live_index(id)?;
        let parent = self.slots[index].value.as_ref().expect("live").parent;
        if let Some(parent) = parent {
            let parent_index = self.live_index(parent)?;
            self.slots[parent_index]
                .value
                .as_mut()
                .expect("live")
                .children
                .retain(|child| *child != id);
        } else {
            self.roots.retain(|root| *root != id);
        }
        let mut subtree = Vec::new();
        let mut stack = vec![id];
        while let Some(id) = stack.pop() {
            subtree.push(id);
            let index = id.index() as usize;
            if let Some(node) = self.slots[index].value.as_ref() {
                stack.extend(node.children.iter().rev().copied());
            }
        }
        self.components.remove_many(&mut subtree);
        for id in subtree {
            let index = id.index() as usize;
            if let Some(slot) = self.slots.get_mut(index)
                && slot.generation == id.generation()
            {
                slot.value = None;
                if let Some(free) = self.free.get_mut() {
                    free.insert(index);
                }
                slot.generation = slot.generation.wrapping_add(1).max(1);
            }
        }
        Ok(())
    }

    /// Reparents a node, appending it to the new parent's children. When `keep_world` is true the
    /// local transform is rewritten so the node stays in the same world pose.
    pub fn reparent(
        &mut self,
        id: NodeId,
        new_parent: Option<NodeId>,
        keep_world: bool,
    ) -> Result<(), SceneError> {
        self.reparent_at(id, new_parent, None, keep_world)
    }

    /// Reparents a node at a chosen final sibling index.
    pub fn reparent_at(
        &mut self,
        id: NodeId,
        new_parent: Option<NodeId>,
        index: Option<usize>,
        keep_world: bool,
    ) -> Result<(), SceneError> {
        let old_index = self.live_index(id)?;
        if let Some(parent) = new_parent {
            let mut cursor = Some(parent);
            while let Some(current) = cursor {
                if current == id {
                    return Err(SceneError::Cycle(id, parent));
                }
                cursor = self.node(current)?.parent;
            }
        }
        let world = if keep_world {
            Some(self.world_transform(id)?)
        } else {
            None
        };
        let target_world = match new_parent {
            Some(parent) => Some(self.world_transform(parent)?),
            None => None,
        };
        let old_parent = self.slots[old_index].value.as_ref().expect("live").parent;
        let new_len = match new_parent {
            Some(parent) if Some(parent) == old_parent => self.children(parent)?.len() - 1,
            Some(parent) => self.children(parent)?.len(),
            None if old_parent.is_none() => self.roots.len() - 1,
            None => self.roots.len(),
        };
        let insert = index.unwrap_or(new_len);
        if insert > new_len {
            return Err(match new_parent {
                Some(parent) => SceneError::BadIndex {
                    parent,
                    index: insert,
                },
                None => SceneError::BadRootIndex(insert),
            });
        }
        if let Some(parent) = old_parent {
            let parent_index = self.live_index(parent)?;
            self.slots[parent_index]
                .value
                .as_mut()
                .expect("live")
                .children
                .retain(|child| *child != id);
        } else {
            self.roots.retain(|root| *root != id);
        }
        if let (Some(world), Some(parent_world)) = (world, target_world) {
            self.slots[old_index]
                .value
                .as_mut()
                .expect("live")
                .transform = parent_world.local_from_world(world);
        } else if let Some(world) = world {
            let node = self.slots[old_index].value.as_mut().expect("live");
            node.transform.position = Position::World(world.position);
            node.transform.rotation = world.rotation;
            node.transform.scale = world.scale;
        }
        self.slots[old_index].value.as_mut().expect("live").parent = new_parent;
        let list = match new_parent {
            Some(parent) => {
                let parent_index = self.live_index(parent)?;
                &mut self.slots[parent_index]
                    .value
                    .as_mut()
                    .expect("live")
                    .children
            }
            None => &mut self.roots,
        };
        list.insert(insert, id);
        self.mark_dirty(old_index);
        Ok(())
    }

    /// Moves a node within its current sibling list. `index` is its position in the final list.
    pub fn reorder(&mut self, id: NodeId, index: usize) -> Result<(), SceneError> {
        let parent = self.node(id)?.parent;
        let list = match parent {
            Some(parent) => {
                let parent_index = self.live_index(parent)?;
                &mut self.slots[parent_index]
                    .value
                    .as_mut()
                    .expect("live")
                    .children
            }
            None => &mut self.roots,
        };
        if index >= list.len() {
            return Err(match parent {
                Some(parent) => SceneError::BadIndex { parent, index },
                None => SceneError::BadRootIndex(index),
            });
        }
        let old = list.iter().position(|child| *child == id).expect("listed");
        list.remove(old);
        let insert = index.min(list.len());
        list.insert(insert, id);
        Ok(())
    }
}

/// A depth-first walk over a scene.
pub struct Walk<'a, C> {
    scene: &'a Scene<C>,
    stack: Vec<NodeId>,
}

impl<'a, C> Iterator for Walk<'a, C> {
    type Item = (NodeId, &'a Node);

    fn next(&mut self) -> Option<Self::Item> {
        let id = self.stack.pop()?;
        let node = self.scene.slots.get(id.index() as usize)?.value.as_ref()?;
        self.stack.extend(node.children.iter().rev().copied());
        Some((id, node))
    }
}
