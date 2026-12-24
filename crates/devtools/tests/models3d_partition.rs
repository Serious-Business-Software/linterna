use assets3d::animation::{JointAsset3d, SkinBindAsset3d};
use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::material::{MaterialAsset3d, UvTransform3d};
use assets3d::model::ModelAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use devtools::models3d::prepare_model_for_pack;
use fixed::{Aabb3, Affine3, Fx, QuatFx, Vec3Fx};
use game::Rgba;
use game::d3::AlphaMode3d;
use std::collections::BTreeSet;

fn f3(v: [f32; 3]) -> [u32; 3] {
    v.map(f32::to_bits)
}

fn f2(v: [f32; 2]) -> [u32; 2] {
    v.map(f32::to_bits)
}

fn unpack_f3(w: [u32; 3]) -> [f32; 3] {
    w.map(f32::from_bits)
}

fn pack_weights(w: [u16; 4]) -> [u32; 2] {
    [
        u32::from(w[0]) | (u32::from(w[1]) << 16),
        u32::from(w[2]) | (u32::from(w[3]) << 16),
    ]
}

fn unpack_weights(w: [u32; 2]) -> [u16; 4] {
    [
        (w[0] & 0xFFFF) as u16,
        (w[0] >> 16) as u16,
        (w[1] & 0xFFFF) as u16,
        (w[1] >> 16) as u16,
    ]
}

fn make_90_bone_skin() -> SkinBindAsset3d {
    let joints = (0..90u16)
        .map(|i| JointAsset3d {
            name: format!("j_{i}"),
            parent: i.checked_sub(1),
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        })
        .collect();
    SkinBindAsset3d {
        name: "armature".to_owned(),
        joints,
        root_transform: Affine3::IDENTITY,
    }
}

fn make_tri_vert(pos: [f32; 3], uv: [f32; 2], j0: u8, j1: u8) -> L3dVertexWords {
    L3dVertexWords {
        pos: f3(pos),
        normal: [0; 3],
        uv0: f2(uv),
        tangent: [0; 4],
        color_rgba8: 0xFFFF_FFFF,
        uv1: [0; 2],
        joints_u8x4: u32::from_le_bytes([j0, j1, 0, 0]),
        weights_unorm16x4: pack_weights([40000, 25535, 0, 0]),
    }
}

fn make_90_bone_submesh(name: &str, group: u8, tri_range: std::ops::Range<u16>) -> SubmeshAsset3d {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for t in tri_range {
        let base = vertices.len() as u32;
        let x = f32::from(t);
        let j0 = (t % 90) as u8;
        let j1 = ((t + 1) % 90) as u8;
        let j2 = ((t + 2) % 90) as u8;
        vertices.push(make_tri_vert([x, 0.0, 0.0], [0.0, 0.0], j0, j1));
        vertices.push(make_tri_vert([x + 1.0, 0.0, 0.0], [1.0, 0.0], j1, j2));
        vertices.push(make_tri_vert([x, 1.0, 0.0], [0.0, 1.0], j2, j0));
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    SubmeshAsset3d {
        name: name.to_owned(),
        part_order: None,
        group,
        material: Some(0),
        skin: Some(0),
        bone_palette: (0..90u16).collect(),
        vertices,
        indices,
        morph_targets: Vec::new(),
        default_morph_weights: Vec::new(),
    }
}

fn base_model(submeshes: Vec<SubmeshAsset3d>, normal_tex: Option<u32>) -> ModelAsset3d {
    let submesh_groups = submeshes.iter().map(|s| s.group).collect();
    ModelAsset3d {
        fingerprint: [7u8; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups,
            colliders: Vec::new(),
        },
        submeshes,
        materials: vec![MaterialAsset3d {
            base_color: Rgba::new(255, 255, 255, 255),
            metallic: 0,
            roughness: 255,
            emissive: Rgba::new(0, 0, 0, 255),
            emissive_strength: Fx::ZERO,
            alpha_mode: AlphaMode3d::Opaque,
            double_sided: false,
            unlit: false,
            uv_transform: UvTransform3d::default(),
            base_color_tex: None,
            normal_tex,
            metallic_roughness_tex: None,
            occlusion_tex: None,
            emissive_tex: None,
        }],
        textures: Vec::new(),
        skins: vec![make_90_bone_skin()],
        clips: Vec::new(),
    }
}

fn tri_signature(sm: &SubmeshAsset3d, tri: &[u32]) -> ([u32; 9], [u16; 6]) {
    let vs = [
        &sm.vertices[tri[0] as usize],
        &sm.vertices[tri[1] as usize],
        &sm.vertices[tri[2] as usize],
    ];
    let pos = [
        vs[0].pos[0],
        vs[0].pos[1],
        vs[0].pos[2],
        vs[1].pos[0],
        vs[1].pos[1],
        vs[1].pos[2],
        vs[2].pos[0],
        vs[2].pos[1],
        vs[2].pos[2],
    ];
    let mut g_joints = [0u16; 6];
    for (vi, v) in vs.iter().enumerate() {
        let j = v.joints_u8x4.to_le_bytes();
        let w = unpack_weights(v.weights_unorm16x4);
        assert!(w[0] > 0 && w[1] > 0);
        g_joints[vi * 2] = sm.bone_palette[usize::from(j[0])];
        g_joints[vi * 2 + 1] = sm.bone_palette[usize::from(j[1])];
    }
    (pos, g_joints)
}

#[test]
fn skin_partitioner_splits_90_bone_mesh_into_valid_64_bone_batches() {
    let body = make_90_bone_submesh("body", 0, 0..90);
    let expected: BTreeSet<_> = body
        .indices
        .chunks_exact(3)
        .map(|t| tri_signature(&body, t))
        .collect();

    let mut model = base_model(vec![body], Some(0));
    prepare_model_for_pack(&mut model).expect("prepare_model_for_pack");

    assert!(model.submeshes.len() >= 2, "expected 90-bone mesh to split");
    let mut actual = BTreeSet::new();
    for sm in &model.submeshes {
        assert!(sm.bone_palette.len() <= 64);
        assert!(!sm.indices.is_empty());
        for v in &sm.vertices {
            let j = v.joints_u8x4.to_le_bytes();
            let w = unpack_weights(v.weights_unorm16x4);
            for slot in 0..4 {
                if w[slot] > 0 {
                    assert!(usize::from(j[slot]) < sm.bone_palette.len());
                }
            }
            let n = unpack_f3(v.normal);
            let n_len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!((n_len - 1.0).abs() < 1e-4, "normal len {n_len}");
            assert!((n[2] - 1.0).abs() < 1e-4, "expected +Z normal, got {n:?}");

            let t = v.tangent.map(f32::from_bits);
            let t_len = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
            assert!((t_len - 1.0).abs() < 1e-4, "tangent len {t_len}");
            let dot = n[0] * t[0] + n[1] * t[1] + n[2] * t[2];
            assert!(dot.abs() < 1e-4, "tangent not orthogonal: dot={dot}");
            assert!((t[3].abs() - 1.0).abs() < 1e-5, "handedness w={}", t[3]);
            assert!((t[0] - 1.0).abs() < 1e-4 && (t[3] - 1.0).abs() < 1e-4);
        }
        for tri in sm.indices.chunks_exact(3) {
            actual.insert(tri_signature(sm, tri));
        }
    }
    assert_eq!(actual, expected);
}

#[test]
fn tangents_only_synthesized_when_normal_tex_present() {
    let sub = make_90_bone_submesh("plain", 0, 0..2);
    let mut model = base_model(vec![sub], None);
    prepare_model_for_pack(&mut model).expect("prepare");
    for sm in &model.submeshes {
        for v in &sm.vertices {
            let n = unpack_f3(v.normal);
            assert!((n[2] - 1.0).abs() < 1e-4);
            assert_eq!(v.tangent, [0; 4]);
        }
    }
}

#[test]
fn equipment_groups_survive_partitioning() {
    let body = make_90_bone_submesh("body", 0, 0..90);
    let sword = make_90_bone_submesh("sword", 1, 200..204);
    let body_tris: BTreeSet<_> = body
        .indices
        .chunks_exact(3)
        .map(|t| tri_signature(&body, t))
        .collect();
    let sword_tris: BTreeSet<_> = sword
        .indices
        .chunks_exact(3)
        .map(|t| tri_signature(&sword, t))
        .collect();

    let mut model = base_model(vec![body, sword], None);
    prepare_model_for_pack(&mut model).expect("prepare");

    let mask_body_only = 1u64 << 0;
    let body_out: BTreeSet<_> = model
        .submeshes
        .iter()
        .filter(|sm| (mask_body_only & (1u64 << sm.group)) != 0)
        .flat_map(|sm| sm.indices.chunks_exact(3).map(|t| tri_signature(sm, t)))
        .collect();
    assert_eq!(body_out, body_tris);

    let mask_sword_only = 1u64 << 1;
    let sword_out: BTreeSet<_> = model
        .submeshes
        .iter()
        .filter(|sm| (mask_sword_only & (1u64 << sm.group)) != 0)
        .flat_map(|sm| sm.indices.chunks_exact(3).map(|t| tri_signature(sm, t)))
        .collect();
    assert_eq!(sword_out, sword_tris);
    assert_eq!(
        model.sim.submesh_groups,
        model.submeshes.iter().map(|s| s.group).collect::<Vec<_>>()
    );
}
