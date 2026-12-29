//! A deterministic component store keyed by node id.

use crate::NodeId;
use game::StateHasher;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Data a game attaches to a node. The game defines its own component type, usually an enum or a
/// struct, and implements this trait for it. The default hash uses the component's JSON form, which
/// keeps it out of the simulation's float and hash-map rules without downcasting.
pub trait Component: Clone + Serialize + DeserializeOwned {
    /// Rewrites prefab-local node references to the ids allocated for an instance. The default
    /// leaves a component with no node references unchanged.
    fn remap_node_ids(&mut self, _map: &NodeMap) {}

    /// Folds this component into a state hash. The default is deterministic for derived serde
    /// structs and enums; override it when a type has its own canonical integer form.
    fn hash_state(&self, h: &mut StateHasher) {
        if let Ok(bytes) = serde_json::to_vec(self) {
            h.write_u32(bytes.len() as u32);
            for byte in bytes {
                h.write_u32(u32::from(byte));
            }
        }
    }
}

/// A component store with one entry per node and iteration in ascending node-id order, so inserting
/// the same entries in a different order gives the same serialized state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentStore<C> {
    entries: Vec<(NodeId, C)>,
}

impl<C> Default for ComponentStore<C> {
    fn default() -> Self {
        ComponentStore::new()
    }
}

impl<C> ComponentStore<C> {
    /// An empty store.
    pub fn new() -> ComponentStore<C> {
        ComponentStore {
            entries: Vec::new(),
        }
    }

    /// The number of stored components.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the store is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn position(&self, id: NodeId) -> Result<usize, usize> {
        self.entries.binary_search_by_key(&id, |(owner, _)| *owner)
    }

    /// Inserts a component, returning the one it replaced.
    pub fn insert(&mut self, id: NodeId, component: C) -> Option<C> {
        // Fresh scene slots usually arrive in ascending order. Reused slots
        // and replacements still need the normal ordered lookup.
        if self.entries.last().is_none_or(|(owner, _)| *owner < id) {
            self.entries.push((id, component));
            return None;
        }
        // In a dense store the slot index also gives the row directly.
        // Check the complete ID because gaps and generations can differ.
        if let Some((owner, value)) = self.entries.get_mut(id.index() as usize)
            && *owner == id
        {
            return Some(std::mem::replace(value, component));
        }
        match self.position(id) {
            Ok(index) => Some(std::mem::replace(&mut self.entries[index].1, component)),
            Err(index) => {
                self.entries.insert(index, (id, component));
                None
            }
        }
    }

    /// Borrows the component for a node.
    pub fn get(&self, id: NodeId) -> Option<&C> {
        self.position(id).ok().map(|index| &self.entries[index].1)
    }

    /// Mutably borrows the component for a node.
    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut C> {
        self.position(id)
            .ok()
            .map(|index| &mut self.entries[index].1)
    }

    /// Removes and returns the component for a node.
    pub fn remove(&mut self, id: NodeId) -> Option<C> {
        self.position(id)
            .ok()
            .map(|index| self.entries.remove(index).1)
    }

    // Keep small removals logarithmic in sparse stores. For large subtrees,
    // walk both sorted sequences once instead of shifting every suffix.
    pub(crate) fn remove_many(&mut self, ids: &mut [NodeId]) {
        if self.entries.is_empty() {
            return;
        }
        if ids.len() <= 4 {
            for &id in ids.iter() {
                self.remove(id);
            }
            return;
        }
        ids.sort_unstable();
        let mut pending = ids.iter().peekable();
        self.entries.retain(|(owner, _)| {
            while pending.peek().is_some_and(|id| *id < owner) {
                pending.next();
            }
            pending.peek() != Some(&owner)
        });
    }

    /// Iterates in ascending node-id order.
    pub fn iter(&self) -> impl Iterator<Item = (NodeId, &C)> {
        self.entries.iter().map(|(id, component)| (*id, component))
    }

    /// Iterates mutably in ascending node-id order.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (NodeId, &mut C)> {
        self.entries
            .iter_mut()
            .map(|(id, component)| (*id, component))
    }
}

/// A sorted map from prefab-local node indexes to the ids allocated in a scene.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeMap {
    pairs: BTreeMap<u32, NodeId>,
}

impl NodeMap {
    /// An empty map.
    pub fn new() -> NodeMap {
        NodeMap::default()
    }

    /// Records that prefab-local node `old` became `new`.
    pub fn insert(&mut self, old: NodeId, new: NodeId) {
        self.pairs.insert(old.index(), new);
    }

    /// Resolves a prefab-local reference by its node index.
    pub fn get(&self, old: NodeId) -> Option<NodeId> {
        self.pairs.get(&old.index()).copied()
    }

    /// Iterates in ascending prefab-local index order.
    pub fn iter(&self) -> impl Iterator<Item = (u32, NodeId)> + '_ {
        self.pairs.iter().map(|(index, id)| (*index, *id))
    }
}

impl Component for () {}
impl Component for bool {}
impl Component for i32 {}
impl Component for u32 {}
impl Component for String {}
