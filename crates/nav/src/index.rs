//! Reusable queries over an immutable mesh.
use crate::{
    NavLimits, NavMesh, NavPath, PathError, PolygonPath,
    geom::Point,
    path::{PortalIndex, Search},
};
use fixed::Aabb;

/// A spatial index and reusable A* storage for many agents on one mesh.
/// Drop this before editing the mesh and create a fresh index afterwards.
pub struct NavQueries<'a> {
    mesh: &'a NavMesh,
    root: Option<Node>,
    search: Search,
    portals: Option<PortalIndex>,
}

impl NavMesh {
    /// Build once per batch of queries. For a single path use [Self::find_path].
    pub fn queries(&self) -> NavQueries<'_> {
        let mut entries = Vec::with_capacity(self.polygons.len());
        for (id, polygon) in self.polygons.iter().enumerate() {
            let bounds = polygon
                .vertices
                .iter()
                .map(|&i| {
                    let p = self.vertices[i as usize];
                    Aabb { min: p, max: p }
                })
                .reduce(union)
                .expect("a convex polygon has vertices");
            entries.push((id as u32, bounds));
        }
        NavQueries {
            mesh: self,
            root: (!entries.is_empty()).then(|| Node::build(&mut entries)),
            search: Search::default(),
            portals: None,
        }
    }
}
impl NavQueries<'_> {
    /// Same boundary and tie rules as [NavMesh::locate].
    pub fn locate(&self, p: Point) -> Option<u32> {
        self.root.as_ref()?.locate(self.mesh, p)
    }
    /// Reuse the index and frontier for [NavMesh::polygon_path].
    pub fn polygon_path(
        &mut self,
        start: Point,
        goal: Point,
        limits: NavLimits,
    ) -> Result<PolygonPath, PathError> {
        let a = self.locate(start).ok_or(PathError::StartOutside)?;
        let b = self.locate(goal).ok_or(PathError::GoalOutside)?;
        self.mesh
            .search::<true>(a, b, goal, limits, &mut self.search)
    }
    /// Indexed version of [NavMesh::find_path].
    pub fn find_path(
        &mut self,
        start: Point,
        goal: Point,
        limits: NavLimits,
    ) -> Result<NavPath, PathError> {
        let path = self.polygon_path(start, goal, limits)?;
        // Keep the sequential scan for long paths and skip indexing for
        // same-polygon queries. Short paths amortize the index across agents.
        let index = (path.polygons.len() >= 2 && path.polygons.len() < self.mesh.portals.len() / 8)
            .then(|| {
                &*self
                    .portals
                    .get_or_insert_with(|| PortalIndex::new(self.mesh))
            });
        self.mesh.string_pull(start, goal, path, index)
    }
}
fn union(a: Aabb, b: Aabb) -> Aabb {
    Aabb {
        min: Point::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
        max: Point::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
    }
}
struct Node {
    bounds: Aabb,
    children: Children,
}
enum Children {
    Pair(Box<[Node; 2]>),
    Leaf(Vec<u32>),
}
impl Node {
    fn build(entries: &mut [(u32, Aabb)]) -> Self {
        let bounds = entries
            .iter()
            .map(|e| e.1)
            .reduce(union)
            .expect("nonempty partition");
        let children = if entries.len() <= 8 {
            Children::Leaf(entries.iter().map(|e| e.0).collect())
        } else {
            let width = i64::from(bounds.max.x.raw()) - i64::from(bounds.min.x.raw());
            let height = i64::from(bounds.max.y.raw()) - i64::from(bounds.min.y.raw());
            let mid = entries.len() / 2;
            entries.select_nth_unstable_by_key(mid, |&(id, b)| {
                let (lo, hi) = if width >= height {
                    (b.min.x, b.max.x)
                } else {
                    (b.min.y, b.max.y)
                };
                (i64::from(lo.raw()) + i64::from(hi.raw()), id)
            });
            let (a, b) = entries.split_at_mut(mid);
            Children::Pair(Box::new([Self::build(a), Self::build(b)]))
        };
        Self { bounds, children }
    }
    fn locate(&self, mesh: &NavMesh, p: Point) -> Option<u32> {
        if !self.bounds.contains(p) {
            return None;
        }
        match &self.children {
            Children::Pair(pair) => pair.iter().filter_map(|node| node.locate(mesh, p)).min(),
            Children::Leaf(ids) => ids
                .iter()
                .copied()
                .filter(|&i| mesh.contains(i as usize, p))
                .min(),
        }
    }
}
