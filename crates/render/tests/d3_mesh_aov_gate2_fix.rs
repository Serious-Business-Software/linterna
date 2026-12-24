#![cfg(feature = "d3")]

use assets3d::model::ModelAsset3d;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Light3dKind, Material3d, Mesh3dId, ModelPack, Pose3d,
    Primitive3d, Projection3d,
};
use game::render::Viewport;
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::CapturePass3d;

fn unit_box_l3d() -> &'static [u8] {
    let f = |v: f32| v.to_bits();
    #[rustfmt::skip]
    let verts: [f32; 72] = [
        -0.5, -0.5,  0.5,   0.5, -0.5,  0.5,   0.5,  0.5,  0.5,  -0.5,  0.5,  0.5,
         0.5, -0.5, -0.5,  -0.5, -0.5, -0.5,  -0.5,  0.5, -0.5,   0.5,  0.5, -0.5,
         0.5, -0.5,  0.5,   0.5, -0.5, -0.5,   0.5,  0.5, -0.5,   0.5,  0.5,  0.5,
        -0.5, -0.5, -0.5,  -0.5, -0.5,  0.5,  -0.5,  0.5,  0.5,  -0.5,  0.5, -0.5,
        -0.5,  0.5,  0.5,   0.5,  0.5,  0.5,   0.5,  0.5, -0.5,  -0.5,  0.5, -0.5,
        -0.5, -0.5, -0.5,   0.5, -0.5, -0.5,   0.5, -0.5,  0.5,  -0.5, -0.5,  0.5,
    ];
    let norms: [f32; 72] = [
        0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, //
        0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, -1.0, //
        1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, //
        -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, //
        0.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0, //
    ];
    let mut bin = Vec::new();
    let po = bin.len();
    verts
        .iter()
        .for_each(|&v| bin.extend_from_slice(&f(v).to_le_bytes()));
    let pl = bin.len() - po;
    let no = bin.len();
    norms
        .iter()
        .for_each(|&v| bin.extend_from_slice(&f(v).to_le_bytes()));
    let nl = bin.len() - no;
    let io = bin.len();
    for face in 0u16..6 {
        let b = face * 4;
        for idx in [b, b + 1, b + 2, b, b + 2, b + 3] {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
    }
    let il = bin.len() - io;
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let json = format!(
        r#"{{
          "asset":{{"version":"2.0","extras":{{"renderForward":"-Z"}}}},
          "buffers":[{{"byteLength":{}}}],
          "bufferViews":[
            {{"buffer":0,"byteOffset":{po},"byteLength":{pl}}},
            {{"buffer":0,"byteOffset":{no},"byteLength":{nl}}},
            {{"buffer":0,"byteOffset":{io},"byteLength":{il}}}
          ],
          "accessors":[
            {{"bufferView":0,"componentType":5126,"count":24,"type":"VEC3"}},
            {{"bufferView":1,"componentType":5126,"count":24,"type":"VEC3"}},
            {{"bufferView":2,"componentType":5123,"count":36,"type":"SCALAR"}}
          ],
          "nodes":[{{"mesh":0}}],
          "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}},"indices":2}}]}}]
        }}"#,
        bin.len()
    );
    let mut jb = json.into_bytes();
    while !jb.len().is_multiple_of(4) {
        jb.push(b' ');
    }
    let total = 12 + 8 + jb.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total);
    glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total as u32).to_le_bytes());
    glb.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    glb.extend_from_slice(&jb);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    glb.extend_from_slice(&bin);
    let (model, _) = ModelAsset3d::from_glb_bytes(&glb).expect("valid glb box");
    Box::leak(model.encode_l3d().into_boxed_slice())
}

#[test]
fn primitive_after_mesh_binds_own_draw_uniform_offset_across_aov_passes() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let blobs: &'static [&'static [u8]] = Box::leak(vec![unit_box_l3d()].into_boxed_slice());
    let pack: &'static ModelPack = Box::leak(Box::new(ModelPack { blobs }));
    let mesh = Mesh3dId { pack, index: 0 };

    let mut list = DrawList3d::new();
    list.set_camera(Camera3d {
        eye: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(7)),
        orientation: QuatFx::IDENTITY,
        projection: Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 2),
            far: Fx::from_int(50),
        },
        viewport: Viewport::FULL,
    });
    list.push(
        10,
        DrawItem3d::Mesh {
            pose: Pose3d {
                pos: WorldPos3::from_units(Fx::from_int(-2), Fx::ZERO, Fx::ZERO),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh,
            submesh: None,
            material_override: None,
            cast_shadows: false,
        },
    );
    list.push(
        20,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::from_units(Fx::from_int(2), Fx::ZERO, Fx::ZERO),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::splat(Fx::ratio(3, 2)),
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::Rgba(Rgba::new(180, 180, 190, 255))),
            cast_shadows: false,
        },
    );
    list.push(
        30,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ZERO, Fx::from_int(-1), Fx::from_int(-1)),
            },
            color: Color::White,
            intensity: Fx::ONE,
            shadows: false,
        },
    );

    let size = [160, 120];
    let ids = cap.capture_ids_3d(&list, size).expect("capture ObjectId");
    let left_count = ids
        .ids
        .chunks_exact(size[0] as usize)
        .flat_map(|row| &row[..size[0] as usize / 2])
        .filter(|&&id| id == Some(10))
        .count();
    let right_count = ids
        .ids
        .chunks_exact(size[0] as usize)
        .flat_map(|row| &row[size[0] as usize / 2..])
        .filter(|&&id| id == Some(20))
        .count();
    assert!(
        left_count >= 50,
        "expected left-half Mesh object id 10 pixels >= 50, got {left_count}"
    );
    assert!(
        right_count >= 50,
        "expected right-half Primitive object id 20 pixels >= 50, got {right_count}"
    );

    let depth = cap.capture_depth_3d(&list, size).expect("capture Depth");
    let right_min_depth = depth
        .depth_metres
        .chunks_exact(size[0] as usize)
        .flat_map(|row| &row[size[0] as usize / 2..])
        .copied()
        .fold(f32::INFINITY, f32::min);
    assert!(
        right_min_depth < 10.0,
        "expected right-half Primitive depth < 10m, got {right_min_depth}"
    );

    let normal = cap
        .capture_pass_3d(
            &list,
            &DrawList::default(),
            size,
            CapturePass3d::WorldNormal,
        )
        .expect("capture WorldNormal");
    let right_norm_nonblack = normal
        .pixels
        .chunks_exact(4 * size[0] as usize)
        .flat_map(|row| row[4 * (size[0] as usize / 2)..].chunks_exact(4))
        .filter(|px| px[0] > 0 || px[1] > 0 || px[2] > 0)
        .count();
    assert!(
        right_norm_nonblack >= 50,
        "expected right-half WorldNormal pixels >= 50, got {right_norm_nonblack}"
    );

    let wire = cap
        .capture_pass_3d(&list, &DrawList::default(), size, CapturePass3d::Wireframe)
        .expect("capture Wireframe");
    let right_wire_nonblack = wire
        .pixels
        .chunks_exact(4 * size[0] as usize)
        .flat_map(|row| row[4 * (size[0] as usize / 2)..].chunks_exact(4))
        .filter(|px| px[0] > 0 || px[1] > 0 || px[2] > 0)
        .count();
    assert!(
        right_wire_nonblack >= 10,
        "expected right-half Wireframe edge pixels >= 10, got {right_wire_nonblack}"
    );
}
