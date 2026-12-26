//! Submesh optimization for `L3D2`: Q-tangent packing, morph-safe welding,
//! Forsyth cache reordering, `u16`/`u32` index selection, and sparse morphs.

pub use crate::models3d_qtangent::{decode_qtangent_cpu, encode_qtangent};

use crate::models3d_forsyth::forsyth_reorder;
use assets3d::l3d2_morph::{SparseMorphDelta, SparseMorphTarget};
use assets3d::l3d2_types::{IndexWidth, VertexFormatId};
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use std::collections::BTreeMap;

const MORPH_EPS: f32 = 1e-5;

/// Optimized, packed submesh output ready for `L3D2` chunk assembly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptimizedSubmesh {
    pub format: VertexFormatId,
    pub index_width: IndexWidth,
    pub vertex_bytes: Vec<u8>,
    pub vertex_count: u32,
    pub indices_u32: Vec<u32>,
    pub morphs: Vec<SparseMorphTarget>,
}

type MorphKey = (u32, [i16; 3], Option<[i16; 3]>, Option<[i16; 3]>);
type WeldKey = (Vec<u8>, Vec<MorphKey>);

fn finite_or_zero(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

fn delta_scale(deltas: &[[u32; 3]], used: &[bool]) -> [f32; 3] {
    let mut max_abs = [0.0f32; 3];
    for (vi, words) in deltas.iter().enumerate() {
        if !used.get(vi).copied().unwrap_or(false) {
            continue;
        }
        for axis in 0..3 {
            max_abs[axis] = max_abs[axis].max(finite_or_zero(f32::from_bits(words[axis])).abs());
        }
    }
    max_abs.map(|m| if m > MORPH_EPS { m / 32767.0 } else { 0.0 })
}

fn read_delta(deltas: &[[u32; 3]], vi: usize) -> [f32; 3] {
    deltas.get(vi).map_or([0.0; 3], |w| w.map(f32::from_bits))
}

fn quantize_vec3(v: [f32; 3], scale: [f32; 3]) -> [i16; 3] {
    [0, 1, 2].map(|a| {
        if scale[a] == 0.0 {
            0
        } else {
            (finite_or_zero(v[a]) / scale[a])
                .round()
                .clamp(-32767.0, 32767.0) as i16
        }
    })
}

fn is_active_delta(v: [f32; 3]) -> bool {
    v.iter().any(|&c| finite_or_zero(c).abs() > MORPH_EPS)
}

fn push_u32s(out: &mut Vec<u8>, words: &[u32]) {
    for &w in words {
        out.extend_from_slice(&w.to_le_bytes());
    }
}

fn pack_vertex(v: &L3dVertexWords, format: VertexFormatId, has_skin: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(format.byte_stride());
    push_u32s(&mut out, &v.pos);
    let q = encode_qtangent(v.normal.map(f32::from_bits), v.tangent.map(f32::from_bits));
    for c in q {
        out.extend_from_slice(&c.to_le_bytes());
    }
    push_u32s(&mut out, &[v.color_rgba8, v.uv0[0], v.uv0[1]]);
    if matches!(
        format,
        VertexFormatId::StaticUv1_40 | VertexFormatId::SkinnedUv1_52
    ) {
        push_u32s(&mut out, &v.uv1);
    }
    if matches!(
        format,
        VertexFormatId::Skinned44 | VertexFormatId::SkinnedUv1_52
    ) {
        let skin_words = if has_skin {
            [
                v.joints_u8x4,
                v.weights_unorm16x4[0],
                v.weights_unorm16x4[1],
            ]
        } else {
            [0, 0, 0]
        };
        push_u32s(&mut out, &skin_words);
    }
    out
}

/// Packs Q-tangents, welds identical rest+morph vertices, runs Forsyth + first-use remap,
/// selects `u16`/`u32` indices, and emits sorted sparse morph targets.
pub fn optimize_submesh(sm: &SubmeshAsset3d, uses_uv1: bool) -> OptimizedSubmesh {
    let has_skin = sm.skin.is_some();
    let use_skinned_layout = has_skin || !sm.morph_targets.is_empty();
    let format = match (use_skinned_layout, uses_uv1) {
        (false, false) => VertexFormatId::Static32,
        (false, true) => VertexFormatId::StaticUv1_40,
        (true, false) => VertexFormatId::Skinned44,
        (true, true) => VertexFormatId::SkinnedUv1_52,
    };
    let stride = format.byte_stride();
    let mut used = vec![false; sm.vertices.len()];
    for &idx in sm.indices.chunks_exact(3).flatten() {
        used[idx as usize] = true;
    }
    let scales: Vec<[[f32; 3]; 3]> = sm
        .morph_targets
        .iter()
        .map(|m| {
            [
                delta_scale(&m.pos_deltas, &used),
                delta_scale(&m.normal_deltas, &used),
                delta_scale(&m.tangent_deltas, &used),
            ]
        })
        .collect();

    let mut weld_map: BTreeMap<WeldKey, u32> = BTreeMap::new();
    let (mut welded_bytes, mut welded_morphs) = (Vec::new(), Vec::new());
    let mut welded_indices = Vec::with_capacity(sm.indices.len());
    let mut seen_orig = vec![u32::MAX; sm.vertices.len()];
    for &orig in sm.indices.chunks_exact(3).flatten() {
        let oi = orig as usize;
        if seen_orig[oi] != u32::MAX {
            welded_indices.push(seen_orig[oi]);
            continue;
        }
        let vbytes = pack_vertex(&sm.vertices[oi], format, has_skin);
        let mkey: Vec<MorphKey> = sm
            .morph_targets
            .iter()
            .zip(&scales)
            .enumerate()
            .filter_map(|(ti, (mt, s))| {
                let dp = read_delta(&mt.pos_deltas, oi);
                let dn = read_delta(&mt.normal_deltas, oi);
                let dt = read_delta(&mt.tangent_deltas, oi);
                (is_active_delta(dp) || is_active_delta(dn) || is_active_delta(dt)).then(|| {
                    (
                        ti as u32,
                        quantize_vec3(dp, s[0]),
                        (s[1] != [0.0; 3]).then(|| quantize_vec3(dn, s[1])),
                        (s[2] != [0.0; 3]).then(|| quantize_vec3(dt, s[2])),
                    )
                })
            })
            .collect();
        let wi = *weld_map.entry((vbytes, mkey)).or_insert_with_key(|k| {
            let id = welded_morphs.len() as u32;
            welded_bytes.extend_from_slice(&k.0);
            welded_morphs.push(k.1.clone());
            id
        });
        seen_orig[oi] = wi;
        welded_indices.push(wi);
    }

    let reordered = forsyth_reorder(&welded_indices, welded_morphs.len());
    let mut remap = vec![u32::MAX; welded_morphs.len()];
    let mut vertex_bytes = Vec::with_capacity(welded_bytes.len());
    let mut indices_u32 = Vec::with_capacity(reordered.len());
    let mut vertex_count = 0u32;
    for old in reordered {
        let oi = old as usize;
        if remap[oi] == u32::MAX {
            remap[oi] = vertex_count;
            vertex_count += 1;
            vertex_bytes.extend_from_slice(&welded_bytes[oi * stride..(oi + 1) * stride]);
        }
        indices_u32.push(remap[oi]);
    }

    let mut morph_entries = vec![Vec::new(); sm.morph_targets.len()];
    for (old, keys) in welded_morphs.into_iter().enumerate() {
        let ni = remap[old];
        if ni == u32::MAX {
            continue;
        }
        for (ti, dpos, dnrm, dtan) in keys {
            morph_entries[ti as usize].push(SparseMorphDelta {
                vertex_index: ni,
                dpos,
                dnrm,
                dtan,
            });
        }
    }
    let morphs = sm
        .morph_targets
        .iter()
        .zip(scales)
        .zip(morph_entries)
        .map(|((mt, s), mut entries)| {
            entries.sort_by_key(|d| d.vertex_index);
            let scale_words = |v: [f32; 3]| {
                if entries.is_empty() {
                    [0; 3]
                } else {
                    v.map(f32::to_bits)
                }
            };
            SparseMorphTarget {
                name: mt.name.clone(),
                pos_scale: scale_words(s[0]),
                nrm_scale: scale_words(s[1]),
                tan_scale: scale_words(s[2]),
                entries,
            }
        })
        .collect();

    let index_width = if vertex_count <= u32::from(u16::MAX) {
        IndexWidth::U16
    } else {
        IndexWidth::U32
    };
    OptimizedSubmesh {
        format,
        index_width,
        vertex_bytes,
        vertex_count,
        indices_u32,
        morphs,
    }
}
