//! Decides how much detail each part of a model is packed with: clusters, simpler versions of the whole part, or neither.

use crate::models3d_cluster_levels::{ClusterMesh, cluster_levels};
use crate::models3d_lod::{AUTO_LOD_MIN_TRIS, DEFAULT_LOD_RATIOS, Policy, shared_vb_lods};
use crate::models3d_moving_levels::moving_levels;
use crate::models3d_opt::{OptimizedSubmesh, decode_qtangent_cpu};
use crate::models3d_qem::submesh_lod_inputs;
use assets3d::{ClusteredPart3d, IndexWidth, LodRange3d, VertexFormatId};
use fixed::Fx;

/// A part that cannot bend and has at least this many triangles is packed in clusters.
pub const CLUSTER_MIN_TRIS: usize = 20_000;
/// Further versions of a whole part, each with the number of triangles that it takes to be worth it.
const FAR_RATIOS: [(f32, usize); 2] = [(0.125, 4_000), (0.0625, 8_000)];
/// The share of a mesh above which it is worth a message that nothing simpler could be made.
const STUCK: f64 = 0.1;

/// The triangles of a part at all its levels of detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartLevels {
    /// Every version of the whole part, after one another.
    pub indices: Vec<u32>,
    pub lods: Vec<LodRange3d>,
    pub clusters: Option<ClusteredPart3d>,
    /// How many whole versions were left out, because they would be no simpler or only be drawn too far away.
    missing: usize,
}

impl PartLevels {
    /// The levels of a part. `ratios` are the versions that were asked for, or `None` to choose. A `see_through` part is
    /// never cut, because the order of its triangles can be seen.
    pub fn new(opt: &OptimizedSubmesh, ratios: Option<&[f32]>, see_through: bool) -> Self {
        let tris = opt.indices_u32.len() / 3;
        let rigid = matches!(
            opt.format,
            VertexFormatId::Static32 | VertexFormatId::StaticUv1_40
        );
        match ratios {
            Some(ratios) => Self::whole(opt, ratios, false),
            None if tris < AUTO_LOD_MIN_TRIS => Self::whole(opt, &[1.0], false),
            None if rigid && opt.morphs.is_empty() && !see_through && tris >= CLUSTER_MIN_TRIS => {
                Self::clustered(opt)
            }
            None if !rigid && !see_through => Self::moving(opt),
            None => Self::automatic(opt),
        }
    }

    /// The versions that a part with this many triangles is worth.
    fn ratios(tris: usize) -> Vec<f32> {
        let far = FAR_RATIOS.iter().filter(|r| tris >= r.1).map(|r| r.0);
        DEFAULT_LOD_RATIOS.into_iter().chain(far).collect()
    }

    /// Versions of a whole part that bones or morph targets move, each drawn from where its error is a pixel.
    fn moving(opt: &OptimizedSubmesh) -> Self {
        let ratios = Self::ratios(opt.indices_u32.len() / 3);
        let (indices, lods) = moving_levels(opt, &submesh_lod_inputs(opt), &normals(opt), &ratios);
        let far = ratios.len() > DEFAULT_LOD_RATIOS.len();
        Self {
            missing: if far { ratios.len() - lods.len() } else { 0 },
            indices,
            lods,
            clusters: None,
        }
    }

    /// The versions of the whole part that its size is worth.
    fn automatic(opt: &OptimizedSubmesh) -> Self {
        let tris = opt.indices_u32.len() / 3;
        Self::whole(opt, &Self::ratios(tris), true)
    }

    fn whole(opt: &OptimizedSubmesh, ratios: &[f32], automatic: bool) -> Self {
        if ratios.iter().all(|&r| r >= 1.0) {
            return Self::full(opt.indices_u32.clone(), None);
        }
        let inputs = submesh_lod_inputs(opt);
        let (indices, lods) = shared_vb_lods(
            &inputs.positions,
            &opt.indices_u32,
            &inputs.locked,
            inputs.bone_ids.as_deref(),
            &inputs.attrs,
            ratios,
            if automatic {
                Policy::Automatic
            } else {
                Policy::Listed
            },
        );
        // The first simpler ones are tried for any part, so only the far ones are expected.
        let far = automatic && ratios.len() > DEFAULT_LOD_RATIOS.len();
        Self {
            missing: if far { ratios.len() - lods.len() } else { 0 },
            indices,
            lods,
            clusters: None,
        }
    }

    fn full(indices: Vec<u32>, clusters: Option<ClusteredPart3d>) -> Self {
        let lods = vec![LodRange3d {
            index_offset: 0,
            index_count: indices.len() as u32,
            max_screen_error_px: 0,
            min_distance_fx: Fx::ZERO,
        }];
        Self {
            indices,
            lods,
            clusters,
            missing: 0,
        }
    }

    fn clustered(opt: &OptimizedSubmesh) -> Self {
        let inputs = submesh_lod_inputs(opt);
        let (indices, part) = cluster_levels(&ClusterMesh {
            positions: &inputs.positions,
            normals: &normals(opt),
            attrs: &inputs.attrs,
            locked: &inputs.locked,
            indices: &opt.indices_u32,
        });
        Self::full(indices, Some(part))
    }

    /// The bytes of all versions with indices this wide.
    fn index_bytes(&self, width: IndexWidth) -> usize {
        (self.indices.len() * width.byte_stride()).next_multiple_of(4)
    }

    fn cluster_bytes(&self) -> usize {
        self.clusters.as_ref().map_or(0, ClusteredPart3d::byte_len)
    }

    /// A message when even the simplest mix of clusters is a large share of the part.
    pub fn stuck(&self) -> Option<String> {
        let clusters = self.clusters.as_ref()?.clusters.iter();
        let kept: u32 = clusters
            .filter(|c| c.used_by.is_none())
            .map(|c| c.count / 3)
            .sum();
        let all = self.indices.len() / 3;
        (f64::from(kept) > all as f64 * STUCK).then(|| {
            format!(
                "keeps {kept} of its {all} triangles at any distance, because many of its vertices lie on open edges or on seams between textures, colours or hard edges"
            )
        })
    }
}

fn normals(opt: &OptimizedSubmesh) -> Vec<[f32; 3]> {
    let vertices = opt.vertex_bytes.chunks_exact(opt.format.byte_stride());
    let normal = |v: &[u8]| {
        let q = [12, 14, 16, 18].map(|o| i16::from_le_bytes([v[o], v[o + 1]]));
        decode_qtangent_cpu(q).0
    };
    vertices.map(normal).collect()
}

/// Makes the levels of a model's parts fit in `limit` bytes for the indices and as many for the clusters, by leaving out
/// the simplest versions. Returns a message for each part that lost some or could not be made much simpler, with its
/// number.
pub fn fit_levels(
    parts: &mut [(&OptimizedSubmesh, PartLevels)],
    limit: usize,
) -> Vec<(usize, String)> {
    let mut notes = Vec::new();
    let largest = |parts: &[(&OptimizedSubmesh, PartLevels)], size: &dyn Fn(usize) -> usize| {
        let sizes = (0..parts.len()).map(|i| (size(i), std::cmp::Reverse(i)));
        sizes.max().filter(|s| s.0 > 0).map(|s| s.1.0)
    };
    // The chunk starts with four bytes of its own.
    while parts.iter().map(|p| p.1.cluster_bytes()).sum::<usize>() > limit.saturating_sub(4) {
        let Some(i) = largest(parts, &|i| parts[i].1.cluster_bytes()) else {
            break;
        };
        parts[i].1 = PartLevels::automatic(parts[i].0);
        notes.push((
            i,
            "is drawn with one level of detail at a time, because its clusters do not fit in the pack"
                .to_owned(),
        ));
    }
    let bytes =
        |(opt, levels): &(&OptimizedSubmesh, PartLevels)| levels.index_bytes(opt.index_width);
    while parts.iter().map(bytes).sum::<usize>() > limit {
        let spare = |i: usize| match parts[i].1.lods.len() {
            0 | 1 => 0,
            _ => bytes(&parts[i]),
        };
        let Some(i) = largest(parts, &spare) else {
            break;
        };
        let levels = &mut parts[i].1;
        if let Some(gone) = levels.lods.pop() {
            levels.indices.truncate(gone.index_offset as usize);
            notes.push((
                i,
                format!(
                    "has no version with {} triangles, because it does not fit in the pack",
                    gone.index_count / 3
                ),
            ));
        }
    }
    let missing = parts.iter().enumerate().filter(|(_, p)| p.1.missing > 0);
    notes.extend(missing.map(|(i, p)| {
        let missing = p.1.missing;
        let note = format!(
            "has {missing} fewer simpler versions than its size allows, because they would be no simpler or would only be drawn more than 32,767 units away"
        );
        (i, note)
    }));
    let stuck = parts.iter().enumerate();
    notes.extend(stuck.filter_map(|(i, p)| Some((i, p.1.stuck()?))));
    notes.sort_by_key(|n| n.0);
    notes
}
