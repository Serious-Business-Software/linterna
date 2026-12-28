//! Models to pack, made from a mesh.
#![allow(dead_code)]

use assets3d::{
    AuthoredForward, L3dVertexWords, MaterialAsset3d, ModelAsset3d, ModelSimData,
    MorphTargetAsset3d, SubmeshAsset3d, UvTransform3d,
};
use fixed::{Aabb3, Fx, Vec3Fx};
use game::Rgba;
use game::d3::AlphaMode3d;

pub fn part((positions, tris): &(Vec<[f32; 3]>, Vec<[u32; 3]>)) -> SubmeshAsset3d {
    let vertex = |p: &[f32; 3]| L3dVertexWords {
        pos: p.map(f32::to_bits),
        normal: {
            let l = p.iter().map(|v| v * v).sum::<f32>().sqrt();
            p.map(|v| (v / l).to_bits())
        },
        uv0: [0; 2],
        tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        color_rgba8: 0xFFFF_FFFF,
        uv1: [0; 2],
        joints_u8x4: 0,
        weights_unorm16x4: [0; 2],
    };
    SubmeshAsset3d {
        name: "rock".to_owned(),
        part_order: None,
        group: 0,
        material: Some(0),
        skin: None,
        bone_palette: Vec::new(),
        vertices: positions.iter().map(vertex).collect(),
        indices: tris.iter().flatten().copied().collect(),
        morph_targets: Vec::new(),
        default_morph_weights: Vec::new(),
    }
}

/// The part, with one vertex that a morph target moves.
pub fn moving(mut part: SubmeshAsset3d) -> SubmeshAsset3d {
    let mut pos_deltas = vec![[0; 3]; part.vertices.len()];
    pos_deltas[0] = [0.5f32.to_bits(); 3];
    part.morph_targets = vec![MorphTargetAsset3d {
        name: "dent".to_owned(),
        pos_deltas,
        normal_deltas: Vec::new(),
        tangent_deltas: Vec::new(),
    }];
    part.default_morph_weights = vec![Fx::ZERO];
    part
}

pub fn model(submeshes: Vec<SubmeshAsset3d>, alpha_mode: AlphaMode3d) -> ModelAsset3d {
    ModelAsset3d {
        fingerprint: [9; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0; submeshes.len()],
            colliders: Vec::new(),
        },
        submeshes,
        materials: vec![MaterialAsset3d {
            base_color: Rgba::new(255, 255, 255, 255),
            metallic: 0,
            roughness: 200,
            emissive: Rgba::new(0, 0, 0, 255),
            emissive_strength: Fx::ONE,
            alpha_mode,
            double_sided: false,
            unlit: false,
            uv_transform: UvTransform3d::default(),
            base_color_tex: None,
            normal_tex: None,
            metallic_roughness_tex: None,
            occlusion_tex: None,
            emissive_tex: None,
        }],
        textures: Vec::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    }
}
