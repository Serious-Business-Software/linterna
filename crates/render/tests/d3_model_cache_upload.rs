#![cfg(feature = "d3")]

use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::material::{DecodedTexture3d, MaterialAsset3d, UvTransform3d};
use assets3d::model::ModelAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use fixed::{Aabb3, Fx, Vec3Fx};
use game::Rgba;
use game::d3::{AlphaMode3d, Mesh3dId, ModelPack};
use render::d3::Renderer3d;
use render::gpu::Gpu;
use wgpu::TextureFormat;

fn packed_model_l3d() -> &'static [u8] {
    let verts = vec![
        L3dVertexWords {
            pos: [-1.0f32, -1.0, 0.0].map(f32::to_bits),
            normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
            uv0: [0.0f32, 1.0].map(f32::to_bits),
            tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
            color_rgba8: 0xFFFF_FFFF,
            uv1: [0.0f32, 1.0].map(f32::to_bits),
            joints_u8x4: 0,
            weights_unorm16x4: [0, 0],
        },
        L3dVertexWords {
            pos: [1.0f32, -1.0, 0.0].map(f32::to_bits),
            normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
            uv0: [1.0f32, 1.0].map(f32::to_bits),
            tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
            color_rgba8: 0xFFFF_FFFF,
            uv1: [1.0f32, 1.0].map(f32::to_bits),
            joints_u8x4: 0,
            weights_unorm16x4: [0, 0],
        },
        L3dVertexWords {
            pos: [0.0f32, 1.0, 0.0].map(f32::to_bits),
            normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
            uv0: [0.5f32, 0.0].map(f32::to_bits),
            tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
            color_rgba8: 0xFFFF_FFFF,
            uv1: [0.5f32, 0.0].map(f32::to_bits),
            joints_u8x4: 0,
            weights_unorm16x4: [0, 0],
        },
    ];
    let model = ModelAsset3d {
        fingerprint: [3u8; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0],
            colliders: Vec::new(),
        },
        submeshes: vec![SubmeshAsset3d {
            name: "tri".to_owned(),
            part_order: None,
            group: 0,
            material: Some(0),
            skin: None,
            bone_palette: Vec::new(),
            vertices: verts,
            indices: vec![0, 1, 2],
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
        }],
        materials: vec![MaterialAsset3d {
            base_color: Rgba::new(255, 255, 255, 255),
            metallic: 128,
            roughness: 64,
            emissive: Rgba::new(255, 128, 0, 255),
            emissive_strength: Fx::ONE,
            alpha_mode: AlphaMode3d::Mask { cutoff: 128 },
            double_sided: true,
            unlit: false,
            uv_transform: UvTransform3d::default(),
            base_color_tex: Some(0),
            normal_tex: Some(1),
            metallic_roughness_tex: Some(2),
            occlusion_tex: Some(3),
            emissive_tex: Some(4),
        }],
        textures: vec![
            DecodedTexture3d {
                width: 1,
                height: 1,
                rgba: vec![200, 100, 50, 255],
            },
            DecodedTexture3d {
                width: 1,
                height: 1,
                rgba: vec![128, 255, 128, 255],
            },
            DecodedTexture3d {
                width: 1,
                height: 1,
                rgba: vec![0, 64, 128, 255],
            },
            DecodedTexture3d {
                width: 1,
                height: 1,
                rgba: vec![192, 192, 192, 255],
            },
            DecodedTexture3d {
                width: 1,
                height: 1,
                rgba: vec![255, 64, 0, 255],
            },
        ],
        skins: Vec::new(),
        clips: Vec::new(),
    };
    Box::leak(model.encode_l3d().into_boxed_slice())
}

#[test]
fn model_pack_decodes_lazily_and_uploads_all_pbr_textures() {
    let Ok(gpu) = Gpu::new_headless() else {
        return;
    };
    let mut r3d = Renderer3d::new(&gpu, TextureFormat::Rgba8UnormSrgb);
    let blobs: &'static [&'static [u8]] = Box::leak(vec![packed_model_l3d()].into_boxed_slice());
    let pack: &'static ModelPack = Box::leak(Box::new(ModelPack { blobs }));
    let id = Mesh3dId { pack, index: 0 };
    assert_eq!(r3d.cached_model_count(), 0);

    let first = r3d.ensure_model(&gpu, id).expect("cached model");
    assert_eq!(first.submeshes.len(), 1);
    assert_eq!(first.materials.len(), 1);
    assert_eq!(first.submeshes[0].index_count, 3);
    assert_eq!(first.submeshes[0].edge_count, 6);
    assert_eq!(r3d.cached_model_count(), 1);

    let second = r3d.ensure_model(&gpu, id).expect("reused cached model");
    assert_eq!(second.submeshes[0].index_count, 3);
    assert_eq!(r3d.cached_model_count(), 1);

    let oob = Mesh3dId { pack, index: 99 };
    assert!(r3d.ensure_model(&gpu, oob).is_none());
}
