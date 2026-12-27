use assets3d::l3d2_types::{
    IndexWidth, L3dSkinnedUv1Vertex, L3dSkinnedVertex, L3dStaticUv1Vertex, L3dStaticVertex,
    VertexFormatId,
};
use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use devtools::models3d_opt::{decode_qtangent_cpu, encode_qtangent, optimize_submesh};
use std::collections::{BTreeMap, VecDeque};

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = dot3(v, v).sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}

fn angle_deg(a: [f32; 3], b: [f32; 3]) -> f32 {
    let c = dot3(norm3(a), norm3(b)).clamp(-1.0, 1.0);
    c.acos().to_degrees()
}

fn make_vert(pos: [f32; 3], nrm: [f32; 3], tan: [f32; 4], uv0: [f32; 2]) -> L3dVertexWords {
    L3dVertexWords {
        pos: pos.map(f32::to_bits),
        normal: nrm.map(f32::to_bits),
        uv0: uv0.map(f32::to_bits),
        tangent: tan.map(f32::to_bits),
        color_rgba8: 0xFFFF_FFFF,
        uv1: [0.0f32.to_bits(), 0.0f32.to_bits()],
        joints_u8x4: 0,
        weights_unorm16x4: [0, 0],
    }
}

fn empty_submesh(vertices: Vec<L3dVertexWords>, indices: Vec<u32>) -> SubmeshAsset3d {
    SubmeshAsset3d {
        name: "mesh".to_owned(),
        part_order: None,
        group: 0,
        material: Some(0),
        skin: None,
        bone_palette: Vec::new(),
        vertices,
        indices,
        morph_targets: Vec::new(),
        default_morph_weights: Vec::new(),
    }
}

fn acmr_lru(indices: &[u32], cache_size: usize) -> f32 {
    let mut cache: VecDeque<u32> = VecDeque::with_capacity(cache_size);
    let mut misses = 0usize;
    for &vi in indices {
        if let Some(pos) = cache.iter().position(|&c| c == vi) {
            cache.remove(pos);
        } else {
            misses += 1;
            if cache.len() == cache_size {
                cache.pop_back();
            }
        }
        cache.push_front(vi);
    }
    misses as f32 / (indices.len() / 3) as f32
}

fn acmr_fifo(indices: &[u32], cache_size: usize) -> f32 {
    let mut cache: VecDeque<u32> = VecDeque::with_capacity(cache_size);
    let mut misses = 0usize;
    for &vi in indices {
        if !cache.contains(&vi) {
            misses += 1;
            if cache.len() == cache_size {
                cache.pop_front();
            }
            cache.push_back(vi);
        }
    }
    misses as f32 / (indices.len() / 3) as f32
}

fn canonical_tri(tri: [[u32; 3]; 3]) -> [[u32; 3]; 3] {
    let c1 = [tri[1], tri[2], tri[0]];
    let c2 = [tri[2], tri[0], tri[1]];
    tri.min(c1).min(c2)
}

fn unpack_pos(bytes: &[u8], stride: usize, vi: u32) -> [f32; 3] {
    let base = vi as usize * stride;
    [0, 4, 8].map(|off| {
        f32::from_bits(u32::from_le_bytes([
            bytes[base + off],
            bytes[base + off + 1],
            bytes[base + off + 2],
            bytes[base + off + 3],
        ]))
    })
}

fn read_u32_le(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

fn read_u16_le(bytes: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([bytes[off], bytes[off + 1]])
}

type BoxFace = ([f32; 3], [[f32; 3]; 4], [f32; 4]);

fn build_non_indexed_box() -> SubmeshAsset3d {
    let faces: [BoxFace; 6] = [
        (
            [0.0, 0.0, 1.0],
            [
                [-1.0, -1.0, 1.0],
                [1.0, -1.0, 1.0],
                [1.0, 1.0, 1.0],
                [-1.0, 1.0, 1.0],
            ],
            [1.0, 0.0, 0.0, 1.0],
        ),
        (
            [0.0, 0.0, -1.0],
            [
                [1.0, -1.0, -1.0],
                [-1.0, -1.0, -1.0],
                [-1.0, 1.0, -1.0],
                [1.0, 1.0, -1.0],
            ],
            [-1.0, 0.0, 0.0, 1.0],
        ),
        (
            [1.0, 0.0, 0.0],
            [
                [1.0, -1.0, 1.0],
                [1.0, -1.0, -1.0],
                [1.0, 1.0, -1.0],
                [1.0, 1.0, 1.0],
            ],
            [0.0, 0.0, -1.0, 1.0],
        ),
        (
            [-1.0, 0.0, 0.0],
            [
                [-1.0, -1.0, -1.0],
                [-1.0, -1.0, 1.0],
                [-1.0, 1.0, 1.0],
                [-1.0, 1.0, -1.0],
            ],
            [0.0, 0.0, 1.0, 1.0],
        ),
        (
            [0.0, 1.0, 0.0],
            [
                [-1.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, -1.0],
                [-1.0, 1.0, -1.0],
            ],
            [1.0, 0.0, 0.0, 1.0],
        ),
        (
            [0.0, -1.0, 0.0],
            [
                [-1.0, -1.0, -1.0],
                [1.0, -1.0, -1.0],
                [1.0, -1.0, 1.0],
                [-1.0, -1.0, 1.0],
            ],
            [1.0, 0.0, 0.0, 1.0],
        ),
    ];
    let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let mut vertices = Vec::with_capacity(36);
    for (n, corners, t) in faces {
        for i in [0, 1, 2, 0, 2, 3] {
            vertices.push(make_vert(corners[i], n, t, uvs[i]));
        }
    }
    let indices = (0..36u32).collect();
    empty_submesh(vertices, indices)
}

fn build_grid_16x16() -> SubmeshAsset3d {
    let side = 17usize;
    let mut vertices = Vec::with_capacity(side * side);
    for z in 0..side {
        for x in 0..side {
            vertices.push(make_vert(
                [x as f32, 0.0, z as f32],
                [0.0, 1.0, 0.0],
                [1.0, 0.0, 0.0, 1.0],
                [x as f32 / 16.0, z as f32 / 16.0],
            ));
        }
    }
    let mut indices = Vec::with_capacity(16 * 16 * 6);
    for z in 0..16usize {
        for x in 0..16usize {
            let i0 = (z * side + x) as u32;
            let i1 = i0 + 1;
            let i2 = i0 + side as u32;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }
    empty_submesh(vertices, indices)
}

#[test]
fn qtangent_round_trips_axes_diagonals_mirrored_and_180_deg() {
    let cases: [([f32; 3], [f32; 3]); 15] = [
        // All 6 cardinal axes (includes 180-degree rotations around X, Y, Z).
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),   // identity (w = 1)
        ([0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),  // 180 deg around X (w = 0)
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]), // 180 deg around Y (w = 0)
        ([0.0, 0.0, 1.0], [-1.0, 0.0, 0.0]),  // 180 deg around Z (w = 0)
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
        ([0.0, -1.0, 0.0], [0.0, 0.0, -1.0]),
        // Diagonal frames.
        ([1.0, 1.0, 1.0], [1.0, -1.0, 0.0]),
        ([-1.0, 2.0, -0.5], [2.0, 1.0, 0.0]),
        ([0.3, -0.7, 0.6], [0.6, 0.3, 0.03]),
        ([-0.5, -0.5, -0.7], [0.7, -0.7, 0.0]),
    ];

    for (raw_n, raw_t) in cases {
        let n = norm3(raw_n);
        let proj = dot3(raw_t, n);
        let t = norm3([
            raw_t[0] - proj * n[0],
            raw_t[1] - proj * n[1],
            raw_t[2] - proj * n[2],
        ]);
        for handedness in [1.0f32, -1.0f32] {
            let q = encode_qtangent(n, [t[0], t[1], t[2], handedness]);
            assert_ne!(q[3], 0, "q.w must be non-zero for {n:?} / {t:?}");
            assert_eq!(q[3] > 0, handedness > 0.0, "q.w sign mismatch for {n:?}");
            let (dn, dt) = decode_qtangent_cpu(q);
            let n_err = angle_deg(n, dn);
            let t_err = angle_deg(t, [dt[0], dt[1], dt[2]]);
            assert!(n_err < 0.05, "normal error {n_err} deg for {n:?}");
            assert!(t_err < 0.05, "tangent error {t_err} deg for {t:?}");
            assert_eq!(dt[3], handedness, "handedness mismatch for {n:?}");
        }
    }
}

#[test]
fn qtangent_handles_degenerate_tangent_without_nan() {
    let q = encode_qtangent([0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 0.0]);
    assert!(q[3] >= 1);
    let (dn, dt) = decode_qtangent_cpu(q);
    assert!(dn.iter().chain(dt.iter()).all(|x| x.is_finite()));
    assert!(angle_deg([0.0, 1.0, 0.0], dn) < 0.05);
    assert!(dot3(dn, [dt[0], dt[1], dt[2]]).abs() < 1e-3);
    assert_eq!(dt[3], 1.0);
}

#[test]
fn welding_collapses_box_duplicates_but_preserves_distinct_morph_deltas() {
    let box_sm = build_non_indexed_box();
    let opt = optimize_submesh(&box_sm, false);
    assert_eq!(opt.format, VertexFormatId::Static32);
    assert_eq!(opt.index_width, IndexWidth::U16);
    assert_eq!(opt.vertex_count, 24);
    assert_eq!(opt.indices_u32.len(), 36);
    assert_eq!(
        opt.vertex_bytes.len(),
        24 * std::mem::size_of::<L3dStaticVertex>()
    );

    // Two triangles sharing identical rest vertices except vertices 0 and 3 differ in morph delta.
    let a = make_vert(
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 0.0],
    );
    let b = make_vert(
        [1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0, 1.0],
        [1.0, 0.0],
    );
    let c = make_vert(
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0],
    );
    let mut sm = empty_submesh(vec![a, b, c, a, b, c], vec![0, 1, 2, 3, 4, 5]);
    sm.morph_targets.push(MorphTargetAsset3d {
        name: "split".to_owned(),
        pos_deltas: vec![
            [0.0, 0.25, 0.0].map(f32::to_bits),
            [0.0, 0.0, 0.0].map(f32::to_bits),
            [0.0, 0.0, 0.0].map(f32::to_bits),
            [0.0, -0.25, 0.0].map(f32::to_bits),
            [0.0, 0.0, 0.0].map(f32::to_bits),
            [0.0, 0.0, 0.0].map(f32::to_bits),
        ],
        normal_deltas: Vec::new(),
        tangent_deltas: Vec::new(),
    });
    let opt = optimize_submesh(&sm, false);
    // b and c share identical rest + zero morph delta so they weld (6 -> 4). a and a' must NOT weld.
    assert_eq!(opt.vertex_count, 4);
    assert_ne!(opt.indices_u32[0], opt.indices_u32[3]);
    assert_eq!(opt.indices_u32[1], opt.indices_u32[4]);
    assert_eq!(opt.indices_u32[2], opt.indices_u32[5]);
    assert_eq!(opt.morphs.len(), 1);
    assert_eq!(opt.morphs[0].entries.len(), 2);

    // One vertex zero delta vs non-zero delta must also refuse to weld.
    sm.morph_targets[0].pos_deltas[3] = [0.0, 0.0, 0.0].map(f32::to_bits);
    let opt_zero_vs_nonzero = optimize_submesh(&sm, false);
    assert_eq!(opt_zero_vs_nonzero.vertex_count, 4);
    assert_ne!(
        opt_zero_vs_nonzero.indices_u32[0],
        opt_zero_vs_nonzero.indices_u32[3]
    );
    assert_eq!(opt_zero_vs_nonzero.morphs[0].entries.len(), 1);
}

#[test]
fn forsyth_preserves_triangles_improves_acmr_and_remaps_morphs() {
    let mut grid = build_grid_16x16();
    // Deterministically scramble triangle order so pre-opt ACMR is poor.
    let tri_count = grid.indices.len() / 3;
    let mut scrambled = Vec::with_capacity(grid.indices.len());
    let mut idx = 0usize;
    for _ in 0..tri_count {
        idx = (idx + 173) % tri_count;
        scrambled.extend_from_slice(&grid.indices[idx * 3..idx * 3 + 3]);
    }
    grid.indices = scrambled;

    // Attach sparse morph deltas to several vertices across the grid.
    let mut pos_deltas = vec![[0u32; 3]; grid.vertices.len()];
    let mut expected_displaced = BTreeMap::new();
    for vi in [0usize, 17, 144, 200, 288] {
        let d = [0.0, (vi as f32 + 1.0) * 0.01, 0.0];
        pos_deltas[vi] = d.map(f32::to_bits);
        let p = grid.vertices[vi].pos.map(f32::from_bits);
        expected_displaced.insert(p.map(f32::to_bits), d);
    }
    grid.morph_targets.push(MorphTargetAsset3d {
        name: "bump".to_owned(),
        pos_deltas,
        normal_deltas: Vec::new(),
        tangent_deltas: Vec::new(),
    });

    let before_tris: Vec<_> = grid
        .indices
        .chunks_exact(3)
        .map(|t| {
            canonical_tri([
                grid.vertices[t[0] as usize].pos,
                grid.vertices[t[1] as usize].pos,
                grid.vertices[t[2] as usize].pos,
            ])
        })
        .collect();
    let before_set: BTreeMap<_, usize> =
        before_tris.into_iter().fold(BTreeMap::new(), |mut m, t| {
            *m.entry(t).or_insert(0) += 1;
            m
        });
    let before_lru = acmr_lru(&grid.indices, 32);
    let before_fifo = acmr_fifo(&grid.indices, 32);

    let opt = optimize_submesh(&grid, false);
    assert_eq!(opt.format, VertexFormatId::Skinned44);
    let stride = opt.format.byte_stride();
    let after_set: BTreeMap<_, usize> = opt
        .indices_u32
        .chunks_exact(3)
        .map(|t| {
            canonical_tri([
                unpack_pos(&opt.vertex_bytes, stride, t[0]).map(f32::to_bits),
                unpack_pos(&opt.vertex_bytes, stride, t[1]).map(f32::to_bits),
                unpack_pos(&opt.vertex_bytes, stride, t[2]).map(f32::to_bits),
            ])
        })
        .fold(BTreeMap::new(), |mut m, t| {
            *m.entry(t).or_insert(0) += 1;
            m
        });
    assert_eq!(after_set, before_set);

    let after_lru = acmr_lru(&opt.indices_u32, 32);
    let after_fifo = acmr_fifo(&opt.indices_u32, 32);
    assert!(
        after_lru <= before_lru,
        "LRU ACMR regressed: {after_lru} > {before_lru}"
    );
    assert!(
        after_fifo <= before_fifo,
        "FIFO ACMR regressed: {after_fifo} > {before_fifo}"
    );

    // Also verify row-major grid doesn't regress vs itself.
    let row_major = build_grid_16x16();
    let opt_rm = optimize_submesh(&row_major, false);
    assert!(acmr_lru(&opt_rm.indices_u32, 32) <= acmr_lru(&row_major.indices, 32));
    assert!(acmr_fifo(&opt_rm.indices_u32, 32) <= acmr_fifo(&row_major.indices, 32));

    // Verify sparse morph vertex remapping matches original vertex positions.
    let mt = &opt.morphs[0];
    let scales = mt.pos_scale.map(f32::from_bits);
    assert_eq!(mt.entries.len(), expected_displaced.len());
    for entry in &mt.entries {
        let p_bits = unpack_pos(&opt.vertex_bytes, stride, entry.vertex_index).map(f32::to_bits);
        let want = expected_displaced[&p_bits];
        let got = [
            f32::from(entry.dpos[0]) * scales[0],
            f32::from(entry.dpos[1]) * scales[1],
            f32::from(entry.dpos[2]) * scales[2],
        ];
        for axis in 0..3 {
            assert!((got[axis] - want[axis]).abs() <= 1e-4);
        }
    }
}

#[test]
fn index_width_switches_at_u16_max_boundary() {
    let make_unique = |count: usize| {
        let vertices: Vec<_> = (0..count)
            .map(|i| {
                make_vert(
                    [i as f32, 0.0, 0.0],
                    [0.0, 0.0, 1.0],
                    [1.0, 0.0, 0.0, 1.0],
                    [0.0, 0.0],
                )
            })
            .collect();
        let mut indices: Vec<u32> = (0..count as u32).collect();
        while !indices.len().is_multiple_of(3) {
            indices.push(0);
        }
        empty_submesh(vertices, indices)
    };

    let opt_u16 = optimize_submesh(&make_unique(65_535), false);
    assert_eq!(opt_u16.vertex_count, 65_535);
    assert_eq!(opt_u16.index_width, IndexWidth::U16);

    let opt_u32 = optimize_submesh(&make_unique(65_536), false);
    assert_eq!(opt_u32.vertex_count, 65_536);
    assert_eq!(opt_u32.index_width, IndexWidth::U32);
}

#[test]
fn sparse_morphs_omit_zero_sort_and_reconstruct_within_tolerance() {
    let vertices: Vec<_> = (0..9)
        .map(|i| {
            make_vert(
                [i as f32, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 0.0, 0.0, 1.0],
                [i as f32, 0.0],
            )
        })
        .collect();
    // Reverse triangle order so Forsyth visits high-index vertices first, testing re-sorting.
    let indices = vec![6, 7, 8, 3, 4, 5, 0, 1, 2];
    let mut sm = empty_submesh(vertices, indices);
    let mut pd = [[0.0f32, 0.0, 0.0]; 9];
    let mut nd = [[0.0f32, 0.0, 0.0]; 9];
    let mut td = [[0.0f32, 0.0, 0.0]; 9];
    pd[0] = [5e-6, -1e-5, 0.0]; // below threshold => omitted
    pd[2] = [1.5, -0.75, 0.25];
    pd[5] = [-0.3, 0.0, 2.0];
    nd[5] = [0.0, 0.5, -0.25];
    nd[7] = [0.0, -0.1, 0.4]; // normal-only delta => must still appear
    td[2] = [0.2, 0.0, -0.1];
    sm.morph_targets.push(MorphTargetAsset3d {
        name: "expr".to_owned(),
        pos_deltas: pd.iter().map(|d| d.map(f32::to_bits)).collect(),
        normal_deltas: nd.iter().map(|d| d.map(f32::to_bits)).collect(),
        tangent_deltas: td.iter().map(|d| d.map(f32::to_bits)).collect(),
    });
    sm.morph_targets.push(MorphTargetAsset3d {
        name: "empty_noise".to_owned(),
        pos_deltas: vec![[1e-6f32, -1e-6, 0.0].map(f32::to_bits); 9],
        normal_deltas: vec![[0.0f32; 3].map(f32::to_bits); 9],
        tangent_deltas: Vec::new(),
    });

    let opt = optimize_submesh(&sm, false);
    assert_eq!(opt.format, VertexFormatId::Skinned44);
    let stride = opt.format.byte_stride();
    assert_eq!(opt.morphs.len(), 2);

    let expr = &opt.morphs[0];
    assert_eq!(expr.entries.len(), 3);
    assert_ne!(expr.nrm_scale, [0; 3]);
    assert_ne!(expr.tan_scale, [0; 3]);
    let ps = expr.pos_scale.map(f32::from_bits);
    let ns = expr.nrm_scale.map(f32::from_bits);
    let ts = expr.tan_scale.map(f32::from_bits);
    let max_p = [1.5f32, 0.75, 2.0];
    let max_n = [0.0f32, 0.5, 0.4];
    let max_t = [0.2f32, 0.0, 0.1];

    let mut prev = None;
    for e in &expr.entries {
        assert!(prev.is_none_or(|p| e.vertex_index > p));
        prev = Some(e.vertex_index);
        let orig_vi = unpack_pos(&opt.vertex_bytes, stride, e.vertex_index)[0] as usize;
        let dn = e.dnrm.expect("nrm_scale non-zero requires dnrm Some");
        let dt = e.dtan.expect("tan_scale non-zero requires dtan Some");
        for axis in 0..3 {
            let rp = f32::from(e.dpos[axis]) * ps[axis];
            let rn = f32::from(dn[axis]) * ns[axis];
            let rt = f32::from(dt[axis]) * ts[axis];
            assert!((rp - pd[orig_vi][axis]).abs() <= 1e-3 * max_p[axis].max(1e-5));
            assert!((rn - nd[orig_vi][axis]).abs() <= 1e-3 * max_n[axis].max(1e-5));
            assert!((rt - td[orig_vi][axis]).abs() <= 1e-3 * max_t[axis].max(1e-5));
        }
    }

    let empty = &opt.morphs[1];
    assert!(empty.entries.is_empty());
    assert_eq!(empty.pos_scale, [0; 3]);
    assert_eq!(empty.nrm_scale, [0; 3]);
    assert_eq!(empty.tan_scale, [0; 3]);
}

#[test]
fn selects_all_four_vertex_formats_and_handles_empty_submesh() {
    let mut v = make_vert(
        [1.0, 2.0, 3.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0, 1.0],
        [0.25, 0.75],
    );
    v.uv1 = [0.5f32.to_bits(), 0.125f32.to_bits()];
    v.joints_u8x4 = u32::from_le_bytes([3, 1, 0, 2]);
    v.weights_unorm16x4 = [40000 | (25535 << 16), 0];
    let v2 = make_vert(
        [2.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 0.0],
    );
    let v3 = make_vert(
        [0.0, 2.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0],
    );

    let static_uv1 = optimize_submesh(&empty_submesh(vec![v, v2, v3], vec![0, 1, 2]), true);
    assert_eq!(static_uv1.format, VertexFormatId::StaticUv1_40);
    assert_eq!(
        static_uv1.vertex_bytes.len(),
        3 * std::mem::size_of::<L3dStaticUv1Vertex>()
    );
    assert_eq!(read_u32_le(&static_uv1.vertex_bytes, 32), v.uv1[0]);
    assert_eq!(read_u32_le(&static_uv1.vertex_bytes, 36), v.uv1[1]);

    let mut skinned = empty_submesh(vec![v, v2, v3], vec![0, 1, 2]);
    skinned.skin = Some(0);
    let sk44 = optimize_submesh(&skinned, false);
    assert_eq!(sk44.format, VertexFormatId::Skinned44);
    assert_eq!(
        sk44.vertex_bytes.len(),
        3 * std::mem::size_of::<L3dSkinnedVertex>()
    );
    assert_eq!(&sk44.vertex_bytes[32..36], &[3, 1, 0, 2]);
    assert_eq!(
        [
            read_u16_le(&sk44.vertex_bytes, 36),
            read_u16_le(&sk44.vertex_bytes, 38),
            read_u16_le(&sk44.vertex_bytes, 40),
            read_u16_le(&sk44.vertex_bytes, 42),
        ],
        [40000, 25535, 0, 0]
    );

    let sk52 = optimize_submesh(&skinned, true);
    assert_eq!(sk52.format, VertexFormatId::SkinnedUv1_52);
    assert_eq!(
        sk52.vertex_bytes.len(),
        3 * std::mem::size_of::<L3dSkinnedUv1Vertex>()
    );

    let mut rigid_morph = empty_submesh(vec![v, v2, v3], vec![0, 1, 2]);
    rigid_morph.morph_targets.push(MorphTargetAsset3d {
        name: "lift".to_owned(),
        pos_deltas: vec![
            [0.0, 0.5, 0.0].map(f32::to_bits),
            [0.0, 0.0, 0.0].map(f32::to_bits),
            [0.0, 0.0, 0.0].map(f32::to_bits),
        ],
        normal_deltas: Vec::new(),
        tangent_deltas: Vec::new(),
    });
    let rm44 = optimize_submesh(&rigid_morph, false);
    assert_eq!(rm44.format, VertexFormatId::Skinned44);
    assert!(rm44.vertex_bytes[32..44].iter().all(|&b| b == 0));
    let rm52 = optimize_submesh(&rigid_morph, true);
    assert_eq!(rm52.format, VertexFormatId::SkinnedUv1_52);
    assert!(rm52.vertex_bytes[40..52].iter().all(|&b| b == 0));

    let empty = optimize_submesh(&empty_submesh(Vec::new(), Vec::new()), false);
    assert_eq!(empty.vertex_count, 0);
    assert!(empty.vertex_bytes.is_empty());
    assert!(empty.indices_u32.is_empty());
    assert_eq!(empty.index_width, IndexWidth::U16);
}
