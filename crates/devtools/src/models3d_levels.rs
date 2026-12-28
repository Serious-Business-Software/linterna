//! Decides how much detail each part of a model is packed with: simpler versions of the whole part, or none.

use crate::models3d_lod::{AUTO_LOD_MIN_TRIS, DEFAULT_LOD_RATIOS, shared_vb_lods};
use crate::models3d_opt::OptimizedSubmesh;
use crate::models3d_qem::submesh_lod_inputs;
use assets3d::LodRange3d;
use fixed::Fx;

/// Further versions of a whole part, each with the number of triangles that it takes to be worth it.
const FAR_RATIOS: [(f32, usize); 2] = [(0.125, 4_000), (0.0625, 8_000)];

/// The triangles of a part at all its levels of detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartLevels {
    /// Every version of the whole part, after one another.
    pub indices: Vec<u32>,
    pub lods: Vec<LodRange3d>,
}

impl PartLevels {
    /// The levels of a part. `ratios` are the versions that were asked for, or `None` to choose.
    pub fn new(opt: &OptimizedSubmesh, ratios: Option<&[f32]>) -> Self {
        match ratios {
            Some(ratios) => Self::whole(opt, ratios, false),
            None if opt.indices_u32.len() / 3 < AUTO_LOD_MIN_TRIS => {
                Self::whole(opt, &[1.0], false)
            }
            None => Self::automatic(opt),
        }
    }

    /// The versions of the whole part that its size is worth.
    fn automatic(opt: &OptimizedSubmesh) -> Self {
        let tris = opt.indices_u32.len() / 3;
        let far = FAR_RATIOS.iter().filter(|r| tris >= r.1).map(|r| r.0);
        let ratios: Vec<f32> = DEFAULT_LOD_RATIOS.into_iter().chain(far).collect();
        Self::whole(opt, &ratios, true)
    }

    fn whole(opt: &OptimizedSubmesh, ratios: &[f32], automatic: bool) -> Self {
        if ratios.iter().all(|&r| r >= 1.0) {
            return Self::full(opt.indices_u32.clone());
        }
        let inputs = submesh_lod_inputs(opt);
        let (indices, lods) = shared_vb_lods(
            &inputs.positions,
            &opt.indices_u32,
            &inputs.locked,
            inputs.bone_ids.as_deref(),
            &inputs.attrs,
            ratios,
            automatic,
        );
        Self { indices, lods }
    }

    fn full(indices: Vec<u32>) -> Self {
        let lods = vec![LodRange3d {
            index_offset: 0,
            index_count: indices.len() as u32,
            max_screen_error_px: 0,
            min_distance_fx: Fx::ZERO,
        }];
        Self { indices, lods }
    }
}
