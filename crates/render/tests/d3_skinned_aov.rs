#![cfg(feature = "d3")]

use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::model::ModelAsset3d;
use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Material3d, Mesh3dId, ModelPack, Pose3d, Projection3d,
};
use game::{Color, DrawList};
use render::capture::{CapturePass3d, Capturer};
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

fn pack_model_blob() -> &'static [u8] {
    let verts = vec![
        v_skinned([-0.8, -0.35, 0.0]),
        v_skinned([0.8, -0.35, 0.0]),
        v_skinned([0.8, 0.35, 0.0]),
        v_skinned([-0.8, 0.35, 0.0]),
    ];
    let indices = vec![0, 1, 2, 0, 2, 3];
    let mt = MorphTargetAsset3d {
        name: "lift".into(),
        pos_deltas: vec![[0.0f32, 1.5, 0.0].map(f32::to_bits); verts.len()],
        normal_deltas: Vec::new(),
        tangent_deltas: Vec::new(),
    };
    let model = ModelAsset3d {
        fingerprint: [2; 32],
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

static BLOB_A: LazyLock<&'static [u8]> = LazyLock::new(pack_model_blob);
static BLOBS_A: LazyLock<[&'static [u8]; 1]> = LazyLock::new(|| [*BLOB_A]);
static PACK_A: LazyLock<ModelPack> = LazyLock::new(|| ModelPack { blobs: &*BLOBS_A });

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

#[test]
fn skinned_mesh_render_aov_follows_bone_and_morph_and_double_sided_override() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let mesh_a = Mesh3dId {
        pack: &PACK_A,
        index: 0,
    };
    let mut list = DrawList3d::new();
    list.set_camera(cam(1.75, 6.0, 1.75));
    let bone_up = Affine3::from_trs(
        Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
        QuatFx::IDENTITY,
        Vec3Fx::ONE,
    );
    let bones = list.push_skin_pose(&[bone_up]);
    let mw = list.push_morph_weights(&[(0, Fx::ONE)]);
    list.push(
        77,
        DrawItem3d::SkinnedMesh {
            pose: Pose3d::default(),
            scale: Vec3Fx::ONE,
            mesh: mesh_a,
            group_mask: u64::MAX,
            skin_pose: bones,
            morph_weights: mw,
            material_override: None,
            cast_shadows: false,
        },
    );

    let (w, h) = (64usize, 64usize);
    let ids = cap.capture_ids_3d(&list, [64, 64]).expect("object ids");
    let upper_hits = ids.ids[..(h / 2) * w]
        .iter()
        .filter(|&&id| id == Some(77))
        .count();
    let lower_hits = ids.ids[(h / 2) * w..]
        .iter()
        .filter(|&&id| id == Some(77))
        .count();
    assert!(
        upper_hits > 20,
        "AOV ObjectId missed skinned+morphed +3.5Y position (upper_hits={upper_hits}, lower_hits={lower_hits})"
    );
    assert_eq!(lower_hits, 0, "AOV ObjectId drew at rest pose");

    let depth = cap.capture_depth_3d(&list, [64, 64]).expect("depth");
    let min_upper = depth.depth_metres[..(h / 2) * w]
        .iter()
        .copied()
        .fold(f32::INFINITY, f32::min);
    let min_lower = depth.depth_metres[(h / 2) * w..]
        .iter()
        .copied()
        .fold(f32::INFINITY, f32::min);
    assert!(min_upper < 10.0, "Depth missed skinned+morphed mesh");
    assert!(min_lower > 29.0, "Depth hit stale rest pose");

    let normals = cap
        .capture_pass_3d(
            &list,
            &DrawList::default(),
            [64, 64],
            CapturePass3d::WorldNormal,
        )
        .expect("normals");
    let upper_norm = normals.pixels[..(h / 2) * w * 4]
        .chunks_exact(4)
        .any(|p| p[3] > 0);
    let lower_norm = normals.pixels[(h / 2) * w * 4..]
        .chunks_exact(4)
        .any(|p| p[3] > 0);
    assert!(
        upper_norm && !lower_norm,
        "WorldNormal must follow skinned+morphed pose"
    );

    let wire = cap
        .capture_pass_3d(
            &list,
            &DrawList::default(),
            [64, 64],
            CapturePass3d::Wireframe,
        )
        .expect("wireframe");
    let upper_wire = wire.pixels[..(h / 2) * w * 4]
        .chunks_exact(4)
        .any(|p| p[0] > 128);
    let lower_wire = wire.pixels[(h / 2) * w * 4..]
        .chunks_exact(4)
        .any(|p| p[0] > 128);
    assert!(
        upper_wire && !lower_wire,
        "Wireframe must follow skinned+morphed pose"
    );

    let back_cam = cam(3.5, -5.0, 3.5);
    let make_back = |double_sided| {
        let mut dl = DrawList3d::new();
        dl.set_camera(back_cam);
        let b = dl.push_skin_pose(&[bone_up]);
        let m = dl.push_morph_weights(&[(0, Fx::ONE)]);
        dl.push(
            77,
            DrawItem3d::SkinnedMesh {
                pose: Pose3d::default(),
                scale: Vec3Fx::ONE,
                mesh: mesh_a,
                group_mask: u64::MAX,
                skin_pose: b,
                morph_weights: m,
                material_override: Some(Material3d {
                    double_sided,
                    ..Material3d::pbr(Color::White)
                }),
                cast_shadows: false,
            },
        );
        dl
    };
    let culled = cap
        .capture_ids_3d(&make_back(false), [64, 64])
        .expect("culled back");
    let dbl = cap
        .capture_ids_3d(&make_back(true), [64, 64])
        .expect("double sided back");
    assert_eq!(culled.ids.iter().filter(|id| **id == Some(77)).count(), 0);
    assert!(dbl.ids.iter().filter(|id| **id == Some(77)).count() > 20);
}
