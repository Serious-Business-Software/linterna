//! Lazy broad phase for repeated casts between world edits.
use crate::{Collider3dId, FixedPhysics3d, world::ColliderRecord};
use fixed::Aabb3;
use std::sync::{
    OnceLock,
    atomic::{AtomicUsize, Ordering},
};

// Derived data is never part of a checkpoint, equality or a cloned world's state.
#[derive(Debug, Default)]
pub(crate) struct QueryIndex {
    tree: OnceLock<Node>,
    queries: AtomicUsize,
}
impl Clone for QueryIndex {
    fn clone(&self) -> Self {
        Self::default()
    }
}
impl PartialEq for QueryIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for QueryIndex {}
impl QueryIndex {
    pub(crate) fn clear(&mut self) {
        self.tree.take();
        *self.queries.get_mut() = 0;
    }
}

#[derive(Debug)]
struct Node {
    bounds: Aabb3,
    children: Children,
}
#[derive(Debug)]
enum Children {
    Branch(Box<[Node; 2]>),
    Leaf(Vec<Collider3dId>),
}
impl Node {
    fn build(items: &mut [(Collider3dId, Aabb3)]) -> Self {
        let bounds = items
            .iter()
            .map(|i| i.1)
            .reduce(Aabb3::union)
            .expect("nonempty partition");
        let children = if items.len() <= 8 {
            Children::Leaf(items.iter().map(|i| i.0).collect())
        } else {
            let h = bounds.half_extents();
            let mid = items.len() / 2;
            items.select_nth_unstable_by_key(mid, |&(id, b)| {
                let c = b.center();
                let axis = if h.x >= h.y && h.x >= h.z {
                    c.x
                } else if h.y >= h.z {
                    c.y
                } else {
                    c.z
                };
                (axis, id)
            });
            let (a, b) = items.split_at_mut(mid);
            Children::Branch(Box::new([Self::build(a), Self::build(b)]))
        };
        Self { bounds, children }
    }

    fn visit(&self, intersects: &impl Fn(Aabb3) -> bool, ids: &mut Vec<Collider3dId>) {
        if !intersects(self.bounds) {
            return;
        }
        match &self.children {
            Children::Leaf(batch) => ids.extend_from_slice(batch),
            Children::Branch(pair) => {
                for node in pair.iter() {
                    node.visit(intersects, ids);
                }
            }
        }
    }
}
impl FixedPhysics3d {
    pub(crate) fn candidates(
        &self,
        casts: usize,
        intersects: impl Fn(Aabb3) -> bool,
    ) -> impl Iterator<Item = (&Collider3dId, &ColliderRecord)> {
        let mut ids = Vec::new();
        // Avoid building a tree for occasional casts in rapidly moving worlds.
        // Parallel bundles test each ray against bounds on a miss. Count
        // that work so fleets do not scan all scenery for sixteen bundles.
        // This counter only selects equivalent traversal strategies.
        let cache = &self.query_index;
        let mut scan = self.colliders.len() <= 32
            || (cache.tree.get().is_none()
                && cache.queries.fetch_add(casts, Ordering::Relaxed) < 16);
        if !scan {
            let root = cache.tree.get_or_init(|| {
                let mut entries = self
                    .colliders
                    .iter()
                    .map(|(&id, c)| (id, c.world_aabb))
                    .collect::<Vec<_>>();
                Node::build(&mut entries)
            });
            root.visit(&intersects, &mut ids);
            // Preserve the original ID order for equal hits. For broad casts
            // scanning is cheaper than sorting and looking up most of the map.
            scan = ids.len() > self.colliders.len() / 2;
            if scan {
                ids.clear();
            } else {
                ids.sort_unstable();
            }
        }
        scan.then(|| self.colliders.iter())
            .into_iter()
            .flatten()
            .chain(
                ids.into_iter()
                    .filter_map(|id| self.colliders.get_key_value(&id)),
            )
    }
}
