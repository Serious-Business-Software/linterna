//! How much detail each part of a model is drawn with: one of its whole versions, or the clusters that a camera picked.

use super::models::{CachedSubmesh3d, LodView, lod_draw_range};
use assets3d::{ClusteredPart3d, L3d2Meta, L3dView};
use render_core::clusters3d::{Cluster, ClusterTree, DetailView};
use std::ops::Range;

/// Some of what the renderer holds in [`Cuts`].
type Span = [u32; 2];

#[derive(Clone, Copy, Debug)]
pub(super) enum Detail {
    /// One of the part's versions.
    Level(usize),
    /// The ranges of indices that hold the picked clusters of many versions.
    Cut { ranges: Span },
}

/// What one camera draws of the clusters of all meshes.
#[derive(Default)]
pub(super) struct Cuts {
    ranges: Vec<Range<u32>>,
    one: Vec<u32>,
}

fn within<T>(all: &[T], [from, to]: Span) -> &[T] {
    &all[from as usize..to as usize]
}

impl Cuts {
    pub fn clear(&mut self) {
        self.ranges.clear();
    }

    fn add(&mut self, tree: &ClusterTree, camera: &DetailView, model: &[[f32; 4]; 4]) -> Detail {
        tree.pick(camera, model, &mut self.one);
        let from = self.ranges.len() as u32;
        tree.ranges(&self.one, |_| true, &mut self.ranges);
        let ranges = [from, self.ranges.len() as u32];
        Detail::Cut { ranges }
    }

    /// The indices to draw of a part.
    pub fn ranges(
        &self,
        part: &CachedSubmesh3d,
        detail: Detail,
    ) -> impl Iterator<Item = Range<u32>> {
        let (whole, cut) = match detail {
            Detail::Level(level) => (lod_draw_range(part, level), &[][..]),
            Detail::Cut { ranges } => (None, within(&self.ranges, ranges)),
        };
        whole.into_iter().chain(cut.iter().cloned())
    }
}

impl LodView {
    /// The detail of a rigid `part` for a draw with the camera-relative `model` matrix. A `see_through` one is drawn in full, since the order of its
    /// triangles can be seen.
    pub fn detail(
        &self,
        (part, see_through): (&CachedSubmesh3d, bool),
        model: &[[f32; 4]; 4],
        cuts: &mut Cuts,
    ) -> Detail {
        match &part.clusters {
            Some(tree) if !see_through => cuts.add(tree, &self.errors, model),
            _ => Detail::Level(self.pick(part, model, &[])),
        }
    }
}

/// The clusters in a pack. When they are damaged there are none, which draws the full meshes.
pub(super) fn clusters_of(view: &L3dView<'_>, meta: &L3d2Meta) -> Vec<(u32, ClusteredPart3d)> {
    view.clusters(meta).unwrap_or_else(|e| {
        eprintln!("a model has damaged clusters and is drawn in full at every distance: {e}");
        Vec::new()
    })
}

/// What picks among the clusters of a part, from its vertices, which start with their place, and the indices of the full
/// mesh and the simpler clusters.
pub(super) fn cluster_tree(
    part: &ClusteredPart3d,
    vertices: &[u8],
    stride: usize,
    indices: &[u32],
) -> Option<ClusterTree> {
    let place = |v: u32| {
        let at = (v as usize).checked_mul(stride);
        let bytes = at.and_then(|at| vertices.get(at..at.checked_add(12)?));
        // A place that is not a number is never left out.
        bytes.map_or([f32::NAN; 3], |b| {
            [0, 4, 8].map(|o| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]))
        })
    };
    let errors: Vec<f32> = part
        .groups
        .iter()
        .map(|g| f32::from_bits(g.error))
        .collect();
    let clusters = part.clusters.iter().map(|c| Cluster {
        made_by: c.made_by,
        used_by: c.used_by,
        first: c.first,
        count: c.count,
    });
    ClusterTree::new(&errors, clusters.collect(), indices, place)
}
