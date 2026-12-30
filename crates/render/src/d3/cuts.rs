//! How much detail each part of a model is drawn with: one of its whole versions, or the clusters that a camera picked.

use super::models::{CachedSubmesh3d, LodView, MeshJob, lod_draw_range};
use super::sight::CastView;
use super::streaming::Streaming;
use super::{DrawUniform3d, Renderer3d};
use assets3d::{ClusteredPart3d, L3d2Meta, L3dView};
use render_core::clusters3d::{Cluster, ClusterTree, DetailView};
use render_core::view3d::PlacedBox;
use std::ops::Range;

/// Some of what the renderer holds in [`Cuts`].
type Span = [u32; 2];

#[derive(Clone, Copy, Debug)]
pub(super) enum Detail {
    /// One of the part's versions.
    Level(usize),
    /// Clusters of many versions, and the ranges of indices that hold those to draw.
    Cut { picked: Span, ranges: Span },
}

impl Detail {
    /// Whether a camera picked clusters, but sees none of them.
    pub fn is_empty(self) -> bool {
        matches!(self, Detail::Cut { ranges: [from, to], .. } if from == to)
    }
}

/// What one camera draws of the clusters of all meshes.
#[derive(Default)]
pub(super) struct Cuts {
    picked: Vec<u32>,
    ranges: Vec<Range<u32>>,
    one: Vec<u32>,
}

fn within<T>(all: &[T], [from, to]: Span) -> &[T] {
    &all[from as usize..to as usize]
}

impl Cuts {
    pub fn clear(&mut self) {
        self.picked.clear();
        self.ranges.clear();
    }

    fn add(
        &mut self,
        (tree, camera, model): (&ClusterTree, &DetailView, &[[f32; 4]; 4]),
        loaded: impl Fn(u32) -> bool,
        shows: impl Fn(&PlacedBox) -> bool,
    ) -> Detail {
        tree.pick_loaded(camera, model, loaded, &mut self.one);
        let from = self.picked.len() as u32;
        self.picked.append(&mut self.one);
        let picked = [from, self.picked.len() as u32];
        self.show(tree, picked, model, shows)
    }

    fn show(
        &mut self,
        tree: &ClusterTree,
        picked: Span,
        model: &[[f32; 4]; 4],
        shows: impl Fn(&PlacedBox) -> bool,
    ) -> Detail {
        let from = self.ranges.len() as u32;
        let all = within(&self.picked, picked);
        tree.ranges(all, |b| shows(&b.placed(model)), &mut self.ranges);
        let ranges = [from, self.ranges.len() as u32];
        Detail::Cut { picked, ranges }
    }

    /// Splits a cut into one for each `kind` of cluster, with those in it that `shows`.
    pub fn split(
        &mut self,
        tree: &ClusterTree,
        cut: Detail,
        (model, kind): (&[[f32; 4]; 4], impl Fn(u32) -> u32),
        shows: impl Fn(&PlacedBox) -> bool,
    ) -> Vec<(u32, Detail)> {
        let Detail::Cut { picked, .. } = cut else {
            return Vec::new();
        };
        let all = within(&self.picked, picked);
        let seen = tree.each(all, |b| shows(&b.placed(model)));
        let mut seen: Vec<_> = seen.map(|(c, indices)| (kind(c), indices)).collect();
        seen.sort_by_key(|(kind, _)| *kind);
        let of_a_kind = seen.chunk_by(|a, b| a.0 == b.0).map(|same| {
            let from = self.ranges.len() as u32;
            self.ranges.extend(same.iter().map(|(_, r)| r.clone()));
            let ranges = [from, self.ranges.len() as u32];
            (same[0].0, Detail::Cut { picked, ranges })
        });
        of_a_kind.collect()
    }

    /// The indices to draw of a part.
    pub fn ranges(
        &self,
        part: &CachedSubmesh3d,
        detail: Detail,
    ) -> impl Iterator<Item = Range<u32>> {
        let (whole, cut) = match detail {
            Detail::Level(level) => (lod_draw_range(part, level), &[][..]),
            Detail::Cut { ranges, .. } => (None, within(&self.ranges, ranges)),
        };
        whole.into_iter().chain(cut.iter().cloned())
    }
}

impl LodView {
    /// The detail of a rigid `part` for a draw with the camera-relative `model` matrix. Of a part in clusters, `shows` tells which places to draw. A `see_through` one is drawn in full, since the order of its
    /// triangles can be seen.
    pub fn detail(
        &self,
        (part, see_through): (&CachedSubmesh3d, bool),
        model: &[[f32; 4]; 4],
        (cuts, streaming): (&mut Cuts, &Streaming),
        shows: impl Fn(&PlacedBox) -> bool,
    ) -> Detail {
        match &part.clusters {
            Some(tree) if !see_through => {
                let streamed = part.streamed.as_ref();
                let there = streamed.map(|s| (streaming.there(s), &s.group_pages));
                let loaded = |group: u32| {
                    let page = there
                        .as_ref()
                        .map(|(t, pages)| t[pages[group as usize] as usize]);
                    page.unwrap_or(true)
                };
                cuts.add((tree, &self.errors, model), loaded, shows)
            }
            _ => Detail::Level(self.pick(part, model, &[])),
        }
    }
}

impl Renderer3d {
    /// Leaves clusters out of the shadow map that can darken nothing in view.
    pub(super) fn cut_shadows(
        &mut self,
        jobs: &mut Vec<MeshJob>,
        draws: &[DrawUniform3d],
        view: &CastView,
    ) {
        let mut cuts = std::mem::take(&mut self.cuts);
        jobs.retain_mut(|job| {
            let Detail::Cut { picked, .. } = job.detail else {
                return true;
            };
            let part = self.uploaded(job.mesh).map(|m| &m.submeshes[job.submesh]);
            if let Some(tree) = part.and_then(|p| p.clusters.as_ref()) {
                let model = &draws[job.draw_idx as usize].model;
                job.detail = cuts.show(tree, picked, model, |place| view.needs(place));
            }
            !job.detail.is_empty()
        });
        self.cuts = cuts;
    }
}

/// The clusters in a pack. When they are damaged there are none, which draws the full meshes, and the reason.
pub(super) fn clusters_of(
    view: &L3dView<'_>,
    meta: &L3d2Meta,
) -> (Vec<(u32, ClusteredPart3d)>, Option<String>) {
    match view.clusters(meta) {
        Ok(clusters) => (clusters, None),
        Err(e) => (Vec::new(), Some(e.to_string())),
    }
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
