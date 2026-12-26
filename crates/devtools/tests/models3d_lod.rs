use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::l3d2::L3dView;
use assets3d::l3d2_meta::LodRange3d;
use assets3d::l3d2_morph::{SparseMorphDelta, SparseMorphTarget};
use assets3d::l3d2_types::{IndexWidth, VertexFormatId};
use assets3d::material::DecodedTexture3d;
use assets3d::model::ModelAsset3d;
use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use devtools::models3d_lod::{generate_shared_vb_lods, submesh_lod_inputs};
use devtools::models3d_opt::OptimizedSubmesh;
use devtools::models3d_pack::{ModelSpec, pack_models};
use devtools::models3d_qem::{dot3, eval_quadric, tri_plane_quadric};
use fixed::{Aabb3, Fx, Vec3Fx};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("linterna_{tag}_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn curved_grid(nx: usize, nz: usize) -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut positions = Vec::with_capacity((nx + 1) * (nz + 1));
    for z in 0..=nz {
        let v = z as f32 / nz as f32;
        for x in 0..=nx {
            let u = x as f32 / nx as f32;
            let px = (u - 0.5) * 4.0;
            let pz = (v - 0.5) * 4.0;
            let py = 0.25 * (px * 0.8).sin() * (pz * 0.8).cos();
            positions.push([px, py, pz]);
        }
    }
    let stride = nx + 1;
    let mut indices = Vec::with_capacity(nx * nz * 6);
    for z in 0..nz {
        for x in 0..nx {
            let a = (z * stride + x) as u32;
            let b = a + 1;
            let c = ((z + 1) * stride + x) as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    (positions, indices)
}

fn icosphere_1280() -> (Vec<[f32; 3]>, Vec<u32>) {
    let phi = (1.0f32 + 5.0f32.sqrt()) * 0.5;
    let norm = |p: [f32; 3]| {
        let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        [p[0] / len, p[1] / len, p[2] / len]
    };
    let mut pos = vec![
        [-1.0, phi, 0.0],
        [1.0, phi, 0.0],
        [-1.0, -phi, 0.0],
        [1.0, -phi, 0.0],
        [0.0, -1.0, phi],
        [0.0, 1.0, phi],
        [0.0, -1.0, -phi],
        [0.0, 1.0, -phi],
        [phi, 0.0, -1.0],
        [phi, 0.0, 1.0],
        [-phi, 0.0, -1.0],
        [-phi, 0.0, 1.0],
    ]
    .into_iter()
    .map(norm)
    .collect::<Vec<_>>();
    let mut tris: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..3 {
        let mut mid = BTreeMap::new();
        let mut get_mid = |a: u32, b: u32, pos: &mut Vec<[f32; 3]>| -> u32 {
            *mid.entry([a.min(b), a.max(b)]).or_insert_with(|| {
                let (pa, pb) = (pos[a as usize], pos[b as usize]);
                let idx = pos.len() as u32;
                pos.push(norm([
                    (pa[0] + pb[0]) * 0.5,
                    (pa[1] + pb[1]) * 0.5,
                    (pa[2] + pb[2]) * 0.5,
                ]));
                idx
            })
        };
        let mut next = Vec::with_capacity(tris.len() * 4);
        for [a, b, c] in tris {
            let (ab, bc, ca) = (
                get_mid(a, b, &mut pos),
                get_mid(b, c, &mut pos),
                get_mid(c, a, &mut pos),
            );
            next.extend_from_slice(&[[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        tris = next;
    }
    (pos, tris.into_iter().flatten().collect())
}

fn torus_mesh(rings: usize, segs: usize) -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut positions = Vec::with_capacity(rings * segs);
    let tau = std::f32::consts::TAU;
    let (major, minor) = (2.0f32, 0.7f32);
    for i in 0..rings {
        let u = (i as f32 / rings as f32) * tau;
        let (cu, su) = (u.cos(), u.sin());
        for j in 0..segs {
            let v = (j as f32 / segs as f32) * tau;
            let r = major + minor * v.cos();
            positions.push([r * cu, minor * v.sin(), r * su]);
        }
    }
    let mut indices = Vec::with_capacity(rings * segs * 6);
    for i in 0..rings {
        let ni = (i + 1) % rings;
        for j in 0..segs {
            let nj = (j + 1) % segs;
            let a = (i * segs + j) as u32;
            let b = (ni * segs + j) as u32;
            let c = (i * segs + nj) as u32;
            let d = (ni * segs + nj) as u32;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    (positions, indices)
}

fn lod_slice<'a>(indices: &'a [u32], lod: &LodRange3d) -> &'a [u32] {
    let start = lod.index_offset as usize;
    let end = start + lod.index_count as usize;
    &indices[start..end]
}

fn used_vertices(indices: &[u32]) -> BTreeSet<u32> {
    indices.iter().copied().collect()
}

fn assert_valid_lod_indices(slice: &[u32], vert_count: usize) {
    assert_eq!(slice.len() % 3, 0);
    for tri in slice.chunks_exact(3) {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        assert!((a as usize) < vert_count);
        assert!((b as usize) < vert_count);
        assert!((c as usize) < vert_count);
        assert!(a != b && b != c && c != a, "degenerate tri {tri:?}");
    }
}

fn boundary_vertices(indices: &[u32]) -> BTreeSet<u32> {
    let mut counts: BTreeMap<[u32; 2], usize> = BTreeMap::new();
    for tri in indices.chunks_exact(3) {
        for [a, b] in [[tri[0], tri[1]], [tri[1], tri[2]], [tri[2], tri[0]]] {
            *counts.entry([a.min(b), a.max(b)]).or_insert(0) += 1;
        }
    }
    let mut out = BTreeSet::new();
    for ([a, b], count) in counts {
        if count == 1 {
            out.insert(a);
            out.insert(b);
        }
    }
    out
}

fn glb_bytes(root: serde_json::Value, mut bin: Vec<u8>) -> Vec<u8> {
    let mut json_bytes = serde_json::to_vec(&root).expect("serialize gltf json");
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + json_bytes.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    if !bin.is_empty() {
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        out.extend_from_slice(&bin);
    }
    out
}

fn grid_glb(nx: usize, nz: usize, uv_seam_col: Option<usize>) -> Vec<u8> {
    let (mut positions, mut indices) = curved_grid(nx, nz);
    let mut uvs: Vec<[f32; 2]> = positions
        .iter()
        .map(|p| [(p[0] + 2.0) * 0.25, (p[2] + 2.0) * 0.25])
        .collect();
    if let Some(seam_x) = uv_seam_col {
        let stride = nx + 1;
        let mut right_map = vec![0u32; positions.len()];
        for z in 0..=nz {
            let src = z * stride + seam_x;
            let dst = positions.len() as u32;
            positions.push(positions[src]);
            uvs.push([uvs[src][0] + 0.5, uvs[src][1]]);
            right_map[src] = dst;
        }
        for z in 0..nz {
            for x in seam_x..nx {
                let base = (z * nx + x) * 6;
                for idx in &mut indices[base..base + 6] {
                    if *idx as usize % stride == seam_x {
                        *idx = right_map[*idx as usize];
                    }
                }
            }
        }
    }
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for p in &positions {
        for a in 0..3 {
            min_p[a] = min_p[a].min(p[a]);
            max_p[a] = max_p[a].max(p[a]);
        }
    }
    let mut bin = Vec::new();
    let pos_off = bin.len();
    for p in &positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let pos_len = bin.len() - pos_off;

    let uv_off = bin.len();
    for uv in &uvs {
        for c in uv {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let uv_len = bin.len() - uv_off;

    let idx_off = bin.len();
    for &i in &indices {
        bin.extend_from_slice(&(i as u16).to_le_bytes());
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let idx_len = indices.len() * 2;

    let root = json!({
        "asset": { "version": "2.0" },
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len },
            { "buffer": 0, "byteOffset": uv_off, "byteLength": uv_len },
            { "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len }
        ],
        "accessors": [
            {
                "bufferView": 0, "componentType": 5126, "count": positions.len(), "type": "VEC3",
                "min": min_p, "max": max_p
            },
            { "bufferView": 1, "componentType": 5126, "count": uvs.len(), "type": "VEC2" },
            { "bufferView": 2, "componentType": 5123, "count": indices.len(), "type": "SCALAR" }
        ],
        "meshes": [{
            "primitives": [{
                "attributes": { "POSITION": 0, "TEXCOORD_0": 1 },
                "indices": 2
            }]
        }],
        "nodes": [{ "name": "terrain", "mesh": 0 }],
        "scenes": [{ "nodes": [0] }],
        "scene": 0
    });
    glb_bytes(root, bin)
}

#[test]
fn qem_lods_hit_ratio_targets_preserve_lod0_and_are_deterministic() {
    let (grid_pos, grid_idx) = curved_grid(16, 32);
    assert_eq!(grid_idx.len() / 3, 1024);
    let locked = vec![false; grid_pos.len()];
    let (out_a, lods_a) =
        generate_shared_vb_lods(&grid_pos, &grid_idx, &locked, None, &[1.0, 0.5, 0.25]);
    let (out_b, lods_b) =
        generate_shared_vb_lods(&grid_pos, &grid_idx, &locked, None, &[1.0, 0.5, 0.25]);
    assert_eq!(out_a, out_b);
    assert_eq!(lods_a, lods_b);
    assert_eq!(lods_a.len(), 3);
    assert_eq!(lod_slice(&out_a, &lods_a[0]), grid_idx.as_slice());
    assert_eq!(lods_a[0].max_screen_error_px, 0);
    assert_eq!(lods_a[0].min_distance_fx, Fx::ZERO);
    assert!(lods_a[1].min_distance_fx > lods_a[0].min_distance_fx);
    assert!(lods_a[2].min_distance_fx > lods_a[1].min_distance_fx);
    assert!(lods_a[1].max_screen_error_px >= 1);
    assert!(lods_a[2].max_screen_error_px >= lods_a[1].max_screen_error_px);
    assert!(
        lods_a[1].index_count / 3 <= 563,
        "lod1={}",
        lods_a[1].index_count / 3
    );
    assert!(
        lods_a[2].index_count / 3 <= 307,
        "lod2={}",
        lods_a[2].index_count / 3
    );
    for lod in &lods_a {
        assert_valid_lod_indices(lod_slice(&out_a, lod), grid_pos.len());
    }

    let (torus_pos, torus_idx) = torus_mesh(16, 32);
    assert_eq!(torus_idx.len() / 3, 1024);
    let torus_locked = vec![false; torus_pos.len()];
    let (t_out, t_lods) =
        generate_shared_vb_lods(&torus_pos, &torus_idx, &torus_locked, None, &[0.25, 0.5]);
    assert_eq!(t_lods.len(), 3);
    assert_eq!(lod_slice(&t_out, &t_lods[0]), torus_idx.as_slice());
    assert!(
        t_lods[1].index_count / 3 <= 563,
        "torus lod1={}",
        t_lods[1].index_count / 3
    );
    assert!(
        t_lods[2].index_count / 3 <= 307,
        "torus lod2={}",
        t_lods[2].index_count / 3
    );
    for lod in &t_lods {
        assert_valid_lod_indices(lod_slice(&t_out, lod), torus_pos.len());
    }

    let (sph_pos, sph_idx) = icosphere_1280();
    assert_eq!(sph_idx.len() / 3, 1280);
    let sph_locked = vec![false; sph_pos.len()];
    let (s_out, s_lods) =
        generate_shared_vb_lods(&sph_pos, &sph_idx, &sph_locked, None, &[1.0, 0.5, 0.25]);
    assert_eq!(s_lods.len(), 3);
    assert_eq!(lod_slice(&s_out, &s_lods[0]), sph_idx.as_slice());
    assert!(
        s_lods[1].index_count / 3 <= 704,
        "sphere lod1={}",
        s_lods[1].index_count / 3
    );
    assert!(
        s_lods[2].index_count / 3 <= 384,
        "sphere lod2={}",
        s_lods[2].index_count / 3
    );
    for lod in &s_lods {
        assert_valid_lod_indices(lod_slice(&s_out, lod), sph_pos.len());
    }

    for ratios in [&[][..], &[1.0][..]] {
        let (ro, rl) = generate_shared_vb_lods(&sph_pos, &sph_idx, &sph_locked, None, ratios);
        assert_eq!(rl.len(), 1);
        assert_eq!(ro, sph_idx);
    }
    let (du, dl) = generate_shared_vb_lods(&sph_pos, &sph_idx, &sph_locked, None, &[1.0, 0.5, 0.5]);
    assert_eq!(dl.len(), 2);
    assert_valid_lod_indices(lod_slice(&du, &dl[1]), sph_pos.len());
}

#[test]
fn qem_lods_preserve_boundary_locked_seams_and_bone_palette_boundaries() {
    let (nx, nz) = (16usize, 32usize);
    let (pos, idx) = curved_grid(nx, nz);
    let bounds = boundary_vertices(&idx);
    let mut locked = vec![false; pos.len()];
    let stride = nx + 1;
    let mut seam_verts = BTreeSet::new();
    for z in 0..=nz {
        let vi = z * stride + (nx / 2);
        locked[vi] = true;
        seam_verts.insert(vi as u32);
    }
    let (out, lods) = generate_shared_vb_lods(&pos, &idx, &locked, None, &[1.0, 0.5, 0.25]);
    assert_eq!(lods.len(), 3);
    for lod in &lods {
        let used = used_vertices(lod_slice(&out, lod));
        for &bv in &bounds {
            assert!(used.contains(&bv), "boundary vertex {bv} collapsed");
        }
        for &sv in &seam_verts {
            assert!(used.contains(&sv), "locked seam vertex {sv} collapsed");
        }
    }

    let bone_ids: Vec<[u8; 4]> = (0..pos.len())
        .map(|vi| {
            let x = vi % stride;
            if x < nx / 2 {
                [0, 0, 0, 0]
            } else {
                [1, 0, 0, 0]
            }
        })
        .collect();
    let unlocked = vec![false; pos.len()];
    let mut bone_seam = BTreeSet::new();
    for z in 0..=nz {
        bone_seam.insert((z * stride + (nx / 2 - 1)) as u32);
        bone_seam.insert((z * stride + (nx / 2)) as u32);
    }
    let (b_out, b_lods) =
        generate_shared_vb_lods(&pos, &idx, &unlocked, Some(&bone_ids), &[1.0, 0.5, 0.25]);
    assert!(b_lods.len() >= 2);
    for lod in &b_lods {
        let slice = lod_slice(&b_out, lod);
        assert_valid_lod_indices(slice, pos.len());
        let used = used_vertices(slice);
        for &sv in &bone_seam {
            assert!(used.contains(&sv), "bone boundary vertex {sv} collapsed");
        }
        let cross_tris = slice
            .chunks_exact(3)
            .filter(|t| {
                let b0 = bone_ids[t[0] as usize];
                let b1 = bone_ids[t[1] as usize];
                let b2 = bone_ids[t[2] as usize];
                b0 != b1 || b1 != b2
            })
            .count();
        let orig_cross_tris = idx
            .chunks_exact(3)
            .filter(|t| {
                let b0 = bone_ids[t[0] as usize];
                let b1 = bone_ids[t[1] as usize];
                let b2 = bone_ids[t[2] as usize];
                b0 != b1 || b1 != b2
            })
            .count();
        assert_eq!(cross_tris, orig_cross_tris);
    }
}

#[test]
fn cook_glb_lods_false_vs_ratios_vs_auto_keep_identical_sim0_and_uv_seams() {
    let tmp = TempDir::new("models3d_lod_cook");
    let dir = tmp.path();
    std::fs::create_dir_all(dir.join("art")).expect("art dir");
    std::fs::write(dir.join("art/big.glb"), grid_glb(16, 32, Some(8))).expect("write big.glb");
    std::fs::write(dir.join("art/small.glb"), grid_glb(4, 4, None)).expect("write small.glb");

    let pack_json = |spec_json: &str| {
        let spec: ModelSpec = serde_json::from_str(spec_json).expect("parse ModelSpec");
        let mut map = BTreeMap::new();
        map.insert("terrain".to_owned(), spec);
        pack_models(dir, &map).expect("pack_models").remove(0).l3d
    };

    let off = pack_json(r#"{"path":"art/big.glb","lods":false}"#);
    let custom = pack_json(r#"{"path":"art/big.glb","lods":[1.0,0.5,0.25]}"#);
    let auto_big = pack_json(r#"{"path":"art/big.glb"}"#);
    let true_big = pack_json(r#"{"path":"art/big.glb","lods":true}"#);
    let auto_small = pack_json(r#"{"path":"art/small.glb"}"#);
    let custom_small = pack_json(r#"{"path":"art/small.glb","lods":[1.0,0.5,0.25]}"#);

    let v_off = L3dView::parse(&off).expect("parse off");
    let v_custom = L3dView::parse(&custom).expect("parse custom");
    let v_auto_big = L3dView::parse(&auto_big).expect("parse auto_big");
    let v_true_big = L3dView::parse(&true_big).expect("parse true_big");
    let v_auto_small = L3dView::parse(&auto_small).expect("parse auto_small");
    let v_custom_small = L3dView::parse(&custom_small).expect("parse custom_small");
    v_off.verify_full_sha256().expect("sha off");
    v_custom.verify_full_sha256().expect("sha custom");
    v_auto_big.verify_full_sha256().expect("sha auto_big");
    v_true_big.verify_full_sha256().expect("sha true_big");
    v_auto_small.verify_full_sha256().expect("sha auto_small");
    v_custom_small
        .verify_full_sha256()
        .expect("sha custom_small");

    assert_eq!(v_off.header().sim_sha256, v_custom.header().sim_sha256);
    assert_eq!(
        v_off.header().sim_fingerprint,
        v_custom.header().sim_fingerprint
    );
    assert_eq!(
        v_off.chunk_bytes(*b"SIM0").unwrap(),
        v_custom.chunk_bytes(*b"SIM0").unwrap()
    );
    assert_eq!(v_off.header().sim_sha256, v_auto_big.header().sim_sha256);
    assert_eq!(
        v_off.chunk_bytes(*b"SIM0").unwrap(),
        v_auto_big.chunk_bytes(*b"SIM0").unwrap()
    );
    assert_eq!(auto_big, true_big);

    let m_off = v_off.meta().expect("meta off");
    let m_custom = v_custom.meta().expect("meta custom");
    let m_auto_big = v_auto_big.meta().expect("meta auto_big");
    let m_auto_small = v_auto_small.meta().expect("meta auto_small");
    let m_custom_small = v_custom_small.meta().expect("meta custom_small");

    assert_eq!(m_off.submeshes[0].lods.len(), 1);
    assert_eq!(m_custom.submeshes[0].lods.len(), 3);
    assert_eq!(m_auto_big.submeshes[0].lods.len(), 3);
    assert_eq!(m_auto_small.submeshes[0].lods.len(), 1);
    assert_eq!(m_custom_small.submeshes[0].lods.len(), 3);
    assert_eq!(
        m_off.submeshes[0].vertex_count,
        m_custom.submeshes[0].vertex_count
    );

    let sm_c = &m_custom.submeshes[0];
    assert!(sm_c.lods[1].index_count / 3 <= 563);
    assert!(sm_c.lods[2].index_count / 3 <= 307);
    let vert_raw = v_custom.chunk_bytes(*b"VERT").unwrap();
    let indx_raw = v_custom.chunk_bytes(*b"INDX").unwrap();
    let stride = sm_c.vertex_format.byte_stride();
    let mut pos_counts: BTreeMap<[u32; 3], usize> = BTreeMap::new();
    for vi in 0..sm_c.vertex_count as usize {
        let base = sm_c.vertex_offset as usize + vi * stride;
        let key = [0, 4, 8]
            .map(|o| u32::from_le_bytes(vert_raw[base + o..base + o + 4].try_into().unwrap()));
        *pos_counts.entry(key).or_insert(0) += 1;
    }
    let seam_indices: BTreeSet<u32> = (0..sm_c.vertex_count)
        .filter(|&vi| {
            let base = sm_c.vertex_offset as usize + vi as usize * stride;
            let key = [0, 4, 8]
                .map(|o| u32::from_le_bytes(vert_raw[base + o..base + o + 4].try_into().unwrap()));
            pos_counts[&key] >= 2
        })
        .collect();
    assert_eq!(
        seam_indices.len(),
        66,
        "expected 33*2 split UV seam vertices"
    );
    let iw = sm_c.index_width.byte_stride();
    for lod in &sm_c.lods {
        let start = sm_c.index_byte_offset as usize + lod.index_offset as usize * iw;
        let bytes = &indx_raw[start..start + lod.index_count as usize * iw];
        let decoded: Vec<u32> = if iw == 2 {
            bytes
                .chunks_exact(2)
                .map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
                .collect()
        } else {
            bytes
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect()
        };
        assert_valid_lod_indices(&decoded, sm_c.vertex_count as usize);
        let used = used_vertices(&decoded);
        for &sv in &seam_indices {
            assert!(used.contains(&sv), "UV seam vertex {sv} collapsed in LOD");
        }
    }
}

#[test]
fn submesh_lod_inputs_reads_skinned_joints_negative_zero_seams_and_morph_locks() {
    for (format, joint_off) in [
        (VertexFormatId::Skinned44, 32usize),
        (VertexFormatId::SkinnedUv1_52, 40usize),
    ] {
        let stride = format.byte_stride();
        let mut vb = vec![0u8; stride * 3];
        let write_pos = |buf: &mut [u8], vi: usize, p: [f32; 3]| {
            for (a, c) in p.into_iter().enumerate() {
                let off = vi * stride + a * 4;
                buf[off..off + 4].copy_from_slice(&c.to_le_bytes());
            }
        };
        write_pos(&mut vb, 0, [0.0, 1.0, 2.0]);
        write_pos(&mut vb, 1, [-0.0, 1.0, 2.0]);
        write_pos(&mut vb, 2, [3.0, 4.0, 5.0]);
        vb[joint_off..joint_off + 4].copy_from_slice(&[1, 2, 3, 4]);
        vb[stride + joint_off..stride + joint_off + 4].copy_from_slice(&[5, 6, 7, 8]);
        vb[2 * stride + joint_off..2 * stride + joint_off + 4].copy_from_slice(&[9, 0, 0, 0]);
        let opt = OptimizedSubmesh {
            format,
            index_width: IndexWidth::U16,
            vertex_bytes: vb,
            vertex_count: 3,
            indices_u32: vec![0, 1, 2],
            morphs: vec![SparseMorphTarget {
                name: "bump".to_owned(),
                pos_scale: [1.0f32.to_bits(); 3],
                nrm_scale: [0; 3],
                tan_scale: [0; 3],
                entries: vec![SparseMorphDelta {
                    vertex_index: 2,
                    dpos: [1, 0, 0],
                    dnrm: None,
                    dtan: None,
                }],
            }],
        };
        let inputs = submesh_lod_inputs(&opt);
        assert_eq!(inputs.positions.len(), 3);
        assert_eq!(inputs.locked, vec![true, true, true]);
        assert_eq!(
            inputs.bone_ids,
            Some(vec![[1, 2, 3, 4], [5, 6, 7, 8], [9, 0, 0, 0]])
        );
    }
}

#[test]
fn cook_model_to_l3d2_keeps_morph_vertices_locked_and_lod0_edges() {
    let (pos, idx) = curved_grid(16, 32);
    let vertices: Vec<L3dVertexWords> = pos
        .iter()
        .map(|p| L3dVertexWords {
            pos: p.map(f32::to_bits),
            normal: [0.0f32, 1.0, 0.0].map(f32::to_bits),
            uv0: [0.0f32, 0.0].map(f32::to_bits),
            tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
            color_rgba8: 0xFFFF_FFFF,
            uv1: [0; 2],
            joints_u8x4: 0,
            weights_unorm16x4: [0, 0],
        })
        .collect();
    let mut pos_deltas = vec![[0u32; 3]; vertices.len()];
    let mut morph_pos_bits = BTreeSet::new();
    for z in 6..12 {
        let vi = z * 17 + 8;
        pos_deltas[vi] = [0.0f32.to_bits(), 0.2f32.to_bits(), 0.0f32.to_bits()];
        morph_pos_bits.insert(pos[vi].map(f32::to_bits));
    }
    let model = ModelAsset3d {
        fingerprint: [9u8; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3 {
                min: Vec3Fx::ZERO,
                max: Vec3Fx::ONE,
            },
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0],
            colliders: Vec::new(),
        },
        submeshes: vec![SubmeshAsset3d {
            name: "m".to_owned(),
            part_order: None,
            group: 0,
            material: None,
            skin: None,
            bone_palette: Vec::new(),
            vertices,
            indices: idx,
            morph_targets: vec![MorphTargetAsset3d {
                name: "wave".to_owned(),
                pos_deltas,
                normal_deltas: Vec::new(),
                tangent_deltas: Vec::new(),
            }],
            default_morph_weights: vec![Fx::ZERO],
        }],
        materials: Vec::new(),
        textures: Vec::<DecodedTexture3d>::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    };
    let blob = cook_model_to_l3d2(
        &model,
        &ModelPackOptions {
            lod_ratios: Some(vec![1.0, 0.5, 0.25]),
            keep_edges: true,
            ..ModelPackOptions::default()
        },
    )
    .expect("cook morph lods");
    let view = L3dView::parse(&blob).expect("parse");
    view.verify_full_sha256().expect("sha");
    let meta = view.meta().expect("meta");
    let sm = &meta.submeshes[0];
    assert_eq!(sm.lods.len(), 3);
    let vert_raw = view.chunk_bytes(*b"VERT").unwrap();
    let indx_raw = view.chunk_bytes(*b"INDX").unwrap();
    let edge_raw = view.chunk_bytes(*b"EDGE").unwrap();
    let stride = sm.vertex_format.byte_stride();
    let mut morph_verts = BTreeSet::new();
    for vi in 0..sm.vertex_count {
        let base = sm.vertex_offset as usize + vi as usize * stride;
        let key = [0, 4, 8]
            .map(|o| u32::from_le_bytes(vert_raw[base + o..base + o + 4].try_into().unwrap()));
        if morph_pos_bits.contains(&key) {
            morph_verts.insert(vi);
        }
    }
    assert_eq!(morph_verts.len(), morph_pos_bits.len());
    let iw = sm.index_width.byte_stride();
    let read_lod = |lod: &LodRange3d| -> Vec<u32> {
        let start = sm.index_byte_offset as usize + lod.index_offset as usize * iw;
        let bytes = &indx_raw[start..start + lod.index_count as usize * iw];
        bytes
            .chunks_exact(2)
            .map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
            .collect()
    };
    for lod in &sm.lods {
        let used = used_vertices(&read_lod(lod));
        for &mv in &morph_verts {
            assert!(used.contains(&mv), "morph vertex {mv} collapsed");
        }
    }
    let lod0_edges: BTreeSet<[u32; 2]> = read_lod(&sm.lods[0])
        .chunks_exact(3)
        .flat_map(|t| {
            [
                [t[0].min(t[1]), t[0].max(t[1])],
                [t[1].min(t[2]), t[1].max(t[2])],
                [t[2].min(t[0]), t[2].max(t[0])],
            ]
        })
        .collect();
    let edge_count = u32::from_le_bytes(edge_raw[4..8].try_into().unwrap()) as usize;
    assert_eq!(edge_count, lod0_edges.len() * 2);
}

#[test]
fn eval_quadric_matches_squared_plane_distance_off_origin() {
    let p0 = [10.0f64, 20.0, -15.0];
    let p1 = [12.0, 21.0, -15.0];
    let p2 = [10.0, 22.0, -12.0];
    let tri_pos = [p0, p1, p2];
    let q = tri_plane_quadric(&tri_pos, [0, 1, 2]);
    let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
    let n_raw = [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ];
    let n_len = dot3(n_raw, n_raw).sqrt();
    let n = n_raw.map(|c| c / n_len);
    let d = -dot3(n, p0);
    for probe in [
        p0,
        p1,
        p2,
        [13.0, 21.0, -12.0],
        [7.5, 18.25, -19.0],
        [0.0, 0.0, 0.0],
    ] {
        let dist = dot3(n, probe) + d;
        let expected = dist * dist;
        let actual = eval_quadric(q, probe);
        assert!(
            (actual - expected).abs() <= 1e-9,
            "probe={probe:?} expected={expected} actual={actual}"
        );
    }
}

#[test]
fn qem_lods_are_translation_invariant_and_preserve_ridge_on_off_origin_grid() {
    let (nx, nz) = (16usize, 32usize);
    let stride = nx + 1;
    let shift = [10.0f32, 20.0, -15.0];
    let flat_grid = |offset: [f32; 3]| -> (Vec<[f32; 3]>, Vec<u32>) {
        let (mut pos, idx) = curved_grid(nx, nz);
        for p in &mut pos {
            p[0] += offset[0];
            p[1] = offset[1];
            p[2] += offset[2];
        }
        (pos, idx)
    };
    let (orig_pos, orig_idx) = flat_grid([0.0, 0.0, 0.0]);
    let (off_pos, off_idx) = flat_grid(shift);
    let locked = vec![false; orig_pos.len()];
    let (orig_out, orig_lods) =
        generate_shared_vb_lods(&orig_pos, &orig_idx, &locked, None, &[1.0, 0.5, 0.25]);
    let (off_out, off_lods) =
        generate_shared_vb_lods(&off_pos, &off_idx, &locked, None, &[1.0, 0.5, 0.25]);
    assert_eq!(off_lods.len(), 3);
    assert_eq!(orig_out, off_out);
    assert_eq!(orig_lods, off_lods);
    assert_eq!(off_lods[1].max_screen_error_px, 1);
    assert_eq!(off_lods[2].max_screen_error_px, 2);

    let (mut ridge_pos, ridge_idx) = flat_grid(shift);
    let mut ridge_verts = BTreeSet::new();
    for z in 12..=20 {
        let vi = z * stride + (nx / 2);
        ridge_pos[vi][1] += 0.5;
        ridge_verts.insert(vi as u32);
    }
    let (r_out, r_lods) =
        generate_shared_vb_lods(&ridge_pos, &ridge_idx, &locked, None, &[1.0, 0.5]);
    assert_eq!(r_lods.len(), 2);
    assert!(r_lods[1].index_count / 3 <= 563);
    assert_eq!(r_lods[1].max_screen_error_px, 1);
    let lod1 = lod_slice(&r_out, &r_lods[1]);
    let used_lod1 = used_vertices(lod1);
    // Both ridge step endpoints sit on non-coplanar planes, so any collapse has nonzero QEM error,
    // while strictly coplanar interior vertices collapse at zero error.
    for corner in [(12 * stride + nx / 2) as u32, (20 * stride + nx / 2) as u32] {
        assert!(
            used_lod1.contains(&corner),
            "ridge corner vertex {corner} collapsed before coplanar interior"
        );
    }
    // Every surviving vertex along the raised ridge line keeps full height; total ridge span is preserved.
    let mut ridge_edges = BTreeSet::new();
    for t in lod1.chunks_exact(3) {
        for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
            if ridge_verts.contains(&a) && ridge_verts.contains(&b) {
                ridge_edges.insert([a.min(b), a.max(b)]);
            }
        }
    }
    let ridge_span: f32 = ridge_edges
        .iter()
        .map(|&[a, b]| (ridge_pos[a as usize][2] - ridge_pos[b as usize][2]).abs())
        .sum();
    let expected_span = (20 - 12) as f32 * (4.0 / nz as f32);
    assert!(
        (ridge_span - expected_span).abs() <= 1e-5,
        "ridge_span={ridge_span} expected={expected_span}"
    );
}
