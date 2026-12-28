//! A mesh in clusters of triangles at many levels of detail, of which each picture draws a fitting mix.
//!
//! The full mesh is cut into clusters. Neighbouring clusters form a group, which was made simpler as a whole while its
//! border stayed as it was, and cut into clusters again, and so on. Whether a group is drawn as the clusters it was made
//! from or as those it was made into can differ from place to place without a crack, because the borders are the same.

use crate::l3d::Enc;
use crate::l3d_dec::Dec;
use crate::l3d2::L3dView;
use crate::l3d2_meta::{L3d2Meta, L3d2SubmeshMeta, ensure};
use crate::{Asset3dError, Asset3dError::InvalidL3d, VertexFormatId};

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

impl ClusteredPart3d {
    /// How many bytes the part takes in a pack before it is compressed.
    pub fn byte_len(&self) -> usize {
        PART_LEN
            + self.groups.len() * GROUP_LEN
            + self.clusters.len() * CLUSTER_LEN
            + self.simpler.len() * 4
    }
}

/// The name of the chunk that holds clusters. Readers that do not know it draw the full mesh.
pub const CLUSTER_TAG: [u8; 4] = *b"CLUS";
/// The version of the chunk, which has its own because the rest of a pack does not depend on it.
const VERSION: u16 = 1;
/// The bytes that a part, a group and a cluster take before the indices.
const PART_LEN: usize = 16;
const GROUP_LEN: usize = 4;
const CLUSTER_LEN: usize = 12;
const INFINITY: u32 = 0x7F80_0000;

/// Checks a part's clusters: its triangles are all there once, errors rise, and no group is made from itself by any way
/// round.
fn check(part: &ClusteredPart3d, sm: &L3d2SubmeshMeta) -> Result<(), Asset3dError> {
    let rigid = sm.vertex_format.byte_stride() <= VertexFormatId::StaticUv1_40.byte_stride();
    ensure(
        rigid && sm.morph_names.is_empty(),
        "clusters of a moving part",
    )?;
    // Rising bits are rising numbers from 0 up; anything below 0 has more bits than infinity.
    let errors = part.groups.iter().map(|g| g.error);
    ensure(errors.clone().all(|e| e < INFINITY), "cluster error")?;
    ensure(errors.is_sorted(), "cluster error order")?;
    let groups = part.groups.len();
    let mut seen = vec![[false; 2]; groups];
    let (mut next, mut full) = (0u32, 0u32);
    for c in &part.clusters {
        ensure(c.first == next, "cluster range")?;
        ensure(c.count > 0 && c.count.is_multiple_of(3), "cluster size")?;
        next = next
            .checked_add(c.count)
            .ok_or(InvalidL3d("cluster range"))?;
        if c.made_by.is_none() {
            ensure(full == c.first, "cluster order")?;
            full = next;
        }
        let ends = [c.made_by, c.used_by];
        ensure(
            ends.iter().flatten().all(|&g| (g as usize) < groups),
            "cluster group",
        )?;
        ensure(
            !matches!(ends, [Some(a), Some(b)] if a >= b),
            "cluster cycle",
        )?;
        for (k, g) in ends.into_iter().enumerate() {
            if let Some(g) = g {
                seen[g as usize][k] = true;
            }
        }
    }
    ensure(seen.iter().all(|g| *g == [true; 2]), "empty cluster group")?;
    // The simpler triangles stand behind the full mesh, where whole versions would be.
    let [lod] = &sm.lods[..] else {
        return Err(InvalidL3d("cluster levels"));
    };
    ensure(
        (lod.index_offset, lod.index_count) == (0, full),
        "cluster range",
    )?;
    ensure(
        (next - full) as usize == part.simpler.len(),
        "cluster range",
    )?;
    ensure(
        part.simpler.iter().all(|&v| v < sm.vertex_count),
        "cluster vertex",
    )
}

pub(crate) fn enc_clusters(
    meta: &L3d2Meta,
    parts: &[(u32, ClusteredPart3d)],
) -> Result<Vec<u8>, Asset3dError> {
    let count = |n: usize| u32::try_from(n).map_err(|_| InvalidL3d("cluster count"));
    ensure(
        parts.windows(2).all(|w| w[0].0 < w[1].0),
        "cluster part order",
    )?;
    let mut e = Enc(Vec::new());
    e.u16(VERSION);
    e.u16(u16::try_from(parts.len()).map_err(|_| InvalidL3d("cluster count"))?);
    for (number, part) in parts {
        let sm = meta.submeshes.get(*number as usize);
        check(part, sm.ok_or(InvalidL3d("cluster part"))?)?;
        e.u32(*number);
        for n in [part.groups.len(), part.clusters.len(), part.simpler.len()] {
            e.u32(count(n)?);
        }
        part.groups.iter().for_each(|g| e.u32(g.error));
        for c in &part.clusters {
            // 0 is no group.
            for g in [c.made_by, c.used_by] {
                e.u32(g.map_or(0, |g| g + 1));
            }
            e.u32(c.count);
        }
        part.simpler.iter().for_each(|&v| e.u32(v));
    }
    Ok(e.0)
}

impl L3dView<'_> {
    /// The clusters of the parts that have some, each with the number of its part.
    pub fn clusters(&self, meta: &L3d2Meta) -> Result<Vec<(u32, ClusteredPart3d)>, Asset3dError> {
        if self.chunk_entry(CLUSTER_TAG).is_none() {
            return Ok(Vec::new());
        }
        let raw = self.chunk_bytes(CLUSTER_TAG)?;
        let mut d = Dec(&raw);
        ensure(d.u16()? == VERSION, "cluster version")?;
        let parts = usize::from(d.u16()?);
        ensure(parts <= meta.submeshes.len(), "cluster count")?;
        ensure(parts * PART_LEN <= d.0.len(), "cluster count")?;
        let mut out: Vec<(u32, ClusteredPart3d)> = Vec::with_capacity(parts);
        for _ in 0..parts {
            let number = d.u32()?;
            let [groups, clusters, simpler] = [d.u32()?, d.u32()?, d.u32()?].map(|n| n as usize);
            ensure(
                out.last().is_none_or(|p| p.0 < number),
                "cluster part order",
            )?;
            let sm = meta.submeshes.get(number as usize);
            let sm = sm.ok_or(InvalidL3d("cluster part"))?;
            // Nothing is reserved for more than the bytes that are there can hold.
            let need = [(groups, GROUP_LEN), (clusters, CLUSTER_LEN), (simpler, 4)];
            let need = need.map(|(n, each)| n.saturating_mul(each));
            let need = need.into_iter().fold(0usize, usize::saturating_add);
            ensure(need <= d.0.len(), "cluster count")?;
            let mut part = ClusteredPart3d {
                groups: Vec::with_capacity(groups),
                clusters: Vec::with_capacity(clusters),
                simpler: Vec::with_capacity(simpler),
            };
            for _ in 0..groups {
                part.groups.push(ClusterGroup3d { error: d.u32()? });
            }
            let mut first = 0u32;
            for _ in 0..clusters {
                let [made_by, used_by] = [d.u32()?, d.u32()?].map(|g| g.checked_sub(1));
                let count = d.u32()?;
                part.clusters.push(Cluster3d {
                    made_by,
                    used_by,
                    first,
                    count,
                });
                let next = first.checked_add(count);
                first = next.ok_or(InvalidL3d("cluster range"))?;
            }
            for _ in 0..simpler {
                part.simpler.push(d.u32()?);
            }
            check(&part, sm)?;
            out.push((number, part));
        }
        ensure(d.0.is_empty(), "trailing")?;
        Ok(out)
    }
}
