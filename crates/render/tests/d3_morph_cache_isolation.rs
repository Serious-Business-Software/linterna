#![cfg(feature = "d3")]

use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::model::ModelAsset3d;
use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Material3d, Mesh3dId, ModelPack, Pose3d, Projection3d,
    Shading3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use std::sync::LazyLock;

fn v_skinned(p: [f32; 3]) -> L3dVertexWords {
    L3dVertexWords {
        pos: p.map(f32::to_bits),
        normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
        uv0: [0.0f32, 0.0].map(f32::to_bits),
        tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        color_rgba8: 0xFFFF_FFFF,
        uv1: [0.0f32, 0.0].map(f32::to_bits),
        joints_u8x4: 0,
        weights_unorm16x4: [0x0000_FFFF, 0],
    }
}

fn pack_model_blob(quad_cols: usize, morph_dy: f32) -> &'static [u8] {
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    for c in 0..quad_cols {
        let x0 = -0.8 + (1.6 / quad_cols as f32) * c as f32;
        let x1 = -0.8 + (1.6 / quad_cols as f32) * (c + 1) as f32;
        let base = verts.len() as u32;
        verts.extend([
            v_skinned([x0, -0.35, 0.0]),
            v_skinned([x1, -0.35, 0.0]),
            v_skinned([x1, 0.35, 0.0]),
            v_skinned([x0, 0.35, 0.0]),
        ]);
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let mt = MorphTargetAsset3d {
        name: "lift".into(),
        pos_deltas: vec![[0.0f32, morph_dy, 0.0].map(f32::to_bits); verts.len()],
        normal_deltas: Vec::new(),
        tangent_deltas: Vec::new(),
    };
    let model = ModelAsset3d {
        fingerprint: [1; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_points(&[
                Vec3Fx::splat(Fx::from_int(-2)),
                Vec3Fx::splat(Fx::from_int(3)),
            ])
            .unwrap(),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0],
            colliders: Vec::new(),
        },
        submeshes: vec![SubmeshAsset3d {
            name: "body".into(),
            part_order: None,
            group: 0,
            material: None,
            skin: None,
            bone_palette: Vec::new(),
            vertices: verts,
            indices,
            morph_targets: vec![mt],
            default_morph_weights: vec![Fx::ZERO],
        }],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    };
    Box::leak(model.encode_l3d().into_boxed_slice())
}

static BLOB_A: LazyLock<&'static [u8]> = LazyLock::new(|| pack_model_blob(1, 1.5));
static BLOB_B: LazyLock<&'static [u8]> = LazyLock::new(|| pack_model_blob(4, 0.5));
static BLOBS_A: LazyLock<[&'static [u8]; 1]> = LazyLock::new(|| [*BLOB_A]);
static BLOBS_B: LazyLock<[&'static [u8]; 1]> = LazyLock::new(|| [*BLOB_B]);
static PACK_A: LazyLock<ModelPack> = LazyLock::new(|| ModelPack { blobs: &*BLOBS_A });
static PACK_B: LazyLock<ModelPack> = LazyLock::new(|| ModelPack { blobs: &*BLOBS_B });

fn cam(eye_y: f32, eye_z: f32, look_y: f32) -> Camera3d {
    let to_fx = |v: f32| Fx((v * 65536.0) as i32);
    Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, to_fx(eye_y), to_fx(eye_z)),
        WorldPos3::from_units(Fx::ZERO, to_fx(look_y), Fx::ZERO),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 5),
            far: Fx::from_int(30),
        },
    )
}

fn unlit_white() -> Material3d {
    Material3d {
        shading: Shading3d::Unlit,
        ..Material3d::pbr(Color::White)
    }
}

fn quadrant_lit(img: &render::readback::RgbaImage, right: bool, upper: bool) -> bool {
    let (w, h) = (img.width as usize, img.height as usize);
    let xr = if right { (w / 2)..w } else { 0..(w / 2) };
    let yr = if upper { 0..(h / 2) } else { (h / 2)..h };
    for y in yr {
        for x in xr.clone() {
            let i = (y * w + x) * 4;
            if img.pixels[i] > 180 && img.pixels[i + 1] > 180 && img.pixels[i + 2] > 180 {
                return true;
            }
        }
    }
    false
}

#[test]
fn same_draw_id_model_pack_switch_and_eviction_with_morph_cache() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let mesh_a = Mesh3dId {
        pack: &PACK_A,
        index: 0,
    };
    let mesh_b = Mesh3dId {
        pack: &PACK_B,
        index: 0,
    };

    let mut list = DrawList3d::new();
    list.set_camera(cam(0.75, 5.0, 0.75));
    let pose_l = Pose3d {
        pos: WorldPos3::from_units(Fx::ratio(-3, 2), Fx::ZERO, Fx::ZERO),
        rot: QuatFx::IDENTITY,
    };
    let pose_r = Pose3d {
        pos: WorldPos3::from_units(Fx::ratio(3, 2), Fx::ZERO, Fx::ZERO),
        rot: QuatFx::IDENTITY,
    };
    let bones = list.push_skin_pose(&[Affine3::IDENTITY]);
    let mw0 = list.push_morph_weights(&[(0, Fx::ratio(1, 10))]);
    let mw1 = list.push_morph_weights(&[(0, Fx::ONE)]);
    for (pose, morph_weights) in [(pose_l, mw0), (pose_r, mw1)] {
        list.push(
            0,
            DrawItem3d::SkinnedMesh {
                pose,
                scale: Vec3Fx::ONE,
                mesh: mesh_a,
                group_mask: u64::MAX,
                skin_pose: bones,
                morph_weights,
                material_override: Some(unlit_white()),
                cast_shadows: false,
            },
        );
    }
    let img = cap
        .capture_3d(&list, &DrawList::default(), [64, 64])
        .expect("capture dual draw_id=0");
    assert!(
        quadrant_lit(&img, false, false),
        "left slightly-morphed mesh missing from lower-left"
    );
    assert!(
        !quadrant_lit(&img, false, true),
        "left mesh collided with right morphed vertex buffer"
    );
    assert!(
        quadrant_lit(&img, true, true),
        "right morphed mesh missing from upper-right"
    );
    assert!(
        !quadrant_lit(&img, true, false),
        "right morphed mesh failed to lift to upper-right"
    );
    assert_eq!(
        cap.composer()
            .d3()
            .skin_pipelines()
            .expect("skin pipes")
            .morph_vbufs
            .len(),
        2
    );

    let mut list_b = DrawList3d::new();
    list_b.set_camera(cam(0.25, 4.0, 0.25));
    let bones_b = list_b.push_skin_pose(&[Affine3::IDENTITY]);
    let mw_b = list_b.push_morph_weights(&[(0, Fx::ratio(4, 5))]);
    list_b.push(
        0,
        DrawItem3d::SkinnedMesh {
            pose: Pose3d::default(),
            scale: Vec3Fx::ONE,
            mesh: mesh_b,
            group_mask: u64::MAX,
            skin_pose: bones_b,
            morph_weights: mw_b,
            material_override: Some(unlit_white()),
            cast_shadows: false,
        },
    );
    let img_b = cap
        .capture_3d(&list_b, &DrawList::default(), [64, 64])
        .expect("capture larger ModelPack B at draw_id=0");
    assert!(quadrant_lit(&img_b, false, true) || quadrant_lit(&img_b, true, true));
    assert_eq!(
        cap.composer()
            .d3()
            .skin_pipelines()
            .expect("skin pipes")
            .morph_vbufs
            .len(),
        1,
        "unused frame morph buffers must be evicted after frame submission"
    );
}
