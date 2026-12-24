#![cfg(feature = "d3")]

use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::model::ModelAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use fixed::{Aabb3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::DrawList;
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Pose3d, Projection3d};
use render::capture::Capturer;
use render::d3::CapturePass3d;

fn wp(x: f32, y: f32, z: f32) -> WorldPos3 {
    let f = |v: f32| Fx((v * 65536.0).round() as i32);
    WorldPos3::from_units(f(x), f(y), f(z))
}

fn packed_quad_l3d() -> &'static [u8] {
    let v = |p: [f32; 3]| L3dVertexWords {
        pos: p.map(f32::to_bits),
        normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
        uv0: [0.0f32, 0.0].map(f32::to_bits),
        tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        color_rgba8: 0xFFFF_FFFF,
        uv1: [0.0f32, 0.0].map(f32::to_bits),
        joints_u8x4: 0,
        weights_unorm16x4: [0, 0],
    };
    let model = ModelAsset3d {
        fingerprint: [9u8; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0],
            colliders: Vec::new(),
        },
        submeshes: vec![SubmeshAsset3d {
            name: "quad".to_owned(),
            part_order: None,
            group: 0,
            material: None,
            skin: None,
            bone_palette: Vec::new(),
            vertices: vec![
                v([-1.0, -1.0, 0.0]),
                v([1.0, -1.0, 0.0]),
                v([1.0, 1.0, 0.0]),
                v([-1.0, 1.0, 0.0]),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
        }],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    };
    Box::leak(model.encode_l3d().into_boxed_slice())
}

#[test]
fn mesh_renders_depth_world_normal_object_id_and_wireframe_aovs() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let blobs: &'static [&'static [u8]] = Box::leak(vec![packed_quad_l3d()].into_boxed_slice());
    let pack: &'static ModelPack = Box::leak(Box::new(ModelPack { blobs }));

    let mut list = DrawList3d::default();
    list.set_camera(Camera3d::look_at(
        wp(0.0, 0.0, 3.0),
        wp(0.0, 0.0, 0.0),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    ));
    list.push(
        42,
        DrawItem3d::Mesh {
            pose: Pose3d {
                pos: wp(0.0, 0.0, 0.0),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId { pack, index: 0 },
            submesh: None,
            material_override: None,
            cast_shadows: false,
        },
    );

    let sz = [64, 64];
    let center = 32 * 64 + 32;
    let ids = cap.capture_ids_3d(&list, sz).expect("ids");
    assert_eq!(ids.ids[center], Some(42));

    let depth = cap.capture_depth_3d(&list, sz).expect("depth");
    assert!(
        (depth.depth_metres[center] - 3.0).abs() < 0.2,
        "depth={}",
        depth.depth_metres[center]
    );

    let normals = cap
        .capture_pass_3d(&list, &DrawList::default(), sz, CapturePass3d::WorldNormal)
        .expect("world normal");
    let px_n = &normals.pixels[center * 4..center * 4 + 4];
    assert!(
        px_n[2] > 230 && px_n[3] == 255,
        "expected +Z normal, got {px_n:?}"
    );

    let wire = cap
        .capture_pass_3d(&list, &DrawList::default(), sz, CapturePass3d::Wireframe)
        .expect("wireframe");
    assert!(
        wire.pixels
            .chunks_exact(4)
            .any(|p| p[0] > 200 || p[1] > 200),
        "expected wireframe edge pixels"
    );
}
