//! A mesh in clusters of triangles at many levels of detail, of which each picture draws a fitting mix.
//!
//! The full mesh is cut into clusters. Neighbouring clusters form a group, which was made simpler as a whole while its
//! border stayed as it was, and cut into clusters again, and so on. Whether a group is drawn as the clusters it was made
//! from or as those it was made into can differ from place to place without a crack, because the borders are the same.

/// A few neighbouring clusters that were made simpler together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClusterGroup3d {
    /// How far the simpler clusters are from the full mesh at most, in the model's units, as the bits of an `f32`.
    pub error: u32,
}

/// Up to 128 triangles that are drawn together or not at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cluster3d {
    /// The group that was made simpler into this cluster, or `None` for a piece of the full mesh.
    pub made_by: Option<u32>,
    /// The group that this cluster was made simpler with, or `None` when nothing simpler replaces it.
    pub used_by: Option<u32>,
    /// Where its triangles are in the indices: first those of the full mesh, then the simpler ones.
    pub first: u32,
    pub count: u32,
}

/// The clusters of one part of a model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClusteredPart3d {
    /// From the smallest error to the largest. A cluster is made by an earlier group than the one that uses it.
    pub groups: Vec<ClusterGroup3d>,
    /// In the order of their triangles.
    pub clusters: Vec<Cluster3d>,
    /// The simpler clusters' triangles, which follow those of the full mesh.
    pub simpler: Vec<u32>,
}
