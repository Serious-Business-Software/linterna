//! State hashing for a whole scene.

use crate::{Component, NodeId, Scene};
use fixed::StateHash;
use game::StateHasher;

fn write_id(h: &mut StateHasher, id: NodeId) {
    h.write_u32(id.index());
    h.write_u32(id.generation());
}

fn write_name(h: &mut StateHasher, name: &str) {
    h.write_u32(name.len() as u32);
    for byte in name.bytes() {
        h.write_u32(u32::from(byte));
    }
}

impl<C: Component> Scene<C> {
    /// Folds the logical scene state into a hasher. Cached world transforms and the diagnostic
    /// recompute counter are excluded, so computing a transform does not change the hash.
    pub fn write_hash(&self, h: &mut StateHasher) {
        h.write_u32(self.slots.len() as u32);
        h.write_u32(self.roots().len() as u32);
        for root in self.roots() {
            write_id(h, *root);
        }
        for slot in &self.slots {
            h.write_u32(slot.generation);
            match &slot.value {
                None => h.write_u32(0),
                Some(node) => {
                    h.write_u32(1);
                    write_name(h, &node.name);
                    h.write_u32(u32::from(node.enabled));
                    h.write_i32(node.z);
                    match node.transform.position {
                        crate::Position::World(position) => {
                            h.write_u32(0);
                            h.write_pos(position);
                        }
                        crate::Position::Offset(offset) => {
                            h.write_u32(1);
                            h.write_fx(offset.x);
                            h.write_fx(offset.y);
                        }
                    }
                    h.write_u32(node.transform.rotation.bits());
                    h.write_fx(node.transform.scale.x);
                    h.write_fx(node.transform.scale.y);
                    match node.parent {
                        Some(parent) => {
                            h.write_u32(1);
                            write_id(h, parent);
                        }
                        None => h.write_u32(0),
                    }
                    h.write_u32(node.children.len() as u32);
                    for child in &node.children {
                        write_id(h, *child);
                    }
                }
            }
        }
        h.write_u32(self.components.len() as u32);
        for (id, component) in self.components.iter() {
            write_id(h, id);
            component.hash_state(h);
        }
    }

    /// The scene's state hash.
    pub fn state_hash(&self) -> StateHash {
        let mut hasher = StateHasher::new();
        self.write_hash(&mut hasher);
        hasher.finish()
    }
}
