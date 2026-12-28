use assets3d::ModelAsset3d;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::{Color, DrawList, Rgba, d3::*};
use render::capture::Capturer;

#[test]
fn gltf_half_light_matches_an_srgb_override() {
    let mut json = br#"{
        "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]}],
        "extensionsUsed":["KHR_materials_unlit"],
        "materials":[{"doubleSided":true,"extensions":{"KHR_materials_unlit":{}},
            "pbrMetallicRoughness":{"baseColorFactor":[0.5,0,0,1]},"emissiveFactor":[0,0.5,0]}],
        "buffers":[{"byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[-1,-1,0],"max":[1,1,0]}]
    }"#.to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let size = json.len() as u32;
    let mut glb: Vec<u8> = [0x46546c67u32, 2, 28 + size + 36, size, 0x4e4f534a]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    glb.extend(json);
    glb.extend([36, 0x004e4942].into_iter().flat_map(u32::to_le_bytes));
    glb.extend(
        [-1., -1., 0., 1., -1., 0., 0., 1., 0.]
            .into_iter()
            .flat_map(f32::to_le_bytes),
    );
    let model = ModelAsset3d::from_glb_bytes(&glb).unwrap().0;
    let encoded: &'static [u8] = model.encode_l3d().leak();
    let pack = Box::leak(Box::new(ModelPack {
        blobs: Box::leak(Box::new([encoded])),
    }));
    let mut cap = Capturer::new().expect("headless GPU");
    let mut draw = |material_override, linear| {
        let mut list = DrawList3d::new();
        list.set_linear_model_factors(linear);
        list.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(3)),
            WorldPos3::ORIGIN,
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(60),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(20),
            },
        ));
        list.push(
            1,
            DrawItem3d::Mesh {
                pose: Pose3d {
                    pos: WorldPos3::ORIGIN,
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                mesh: Mesh3dId { pack, index: 0 },
                submesh: None,
                material_override,
                cast_shadows: false,
            },
        );
        cap.capture_3d(&list, &DrawList::default(), [64, 64])
            .unwrap()
            .pixel(32, 32)
    };
    let mut paint = Material3d::pbr(Color::Rgba(Rgba::rgb(188, 0, 0)));
    paint.double_sided = true;
    paint.shading = Shading3d::Unlit;
    paint.emissive = Rgba::rgb(0, 188, 0);
    paint.emissive_strength = Fx::ONE;
    let reference = draw(Some(paint), false);
    assert_eq!(reference, draw(Some(paint), true));
    let imported = draw(None, true);
    assert_ne!(imported, draw(None, false));
    assert!(
        reference[0] > 100 && reference[1] > 100 && reference[2] < 60,
        "{reference:?}"
    );
    for channel in 0..3 {
        assert!(
            reference[channel].abs_diff(imported[channel]) <= 2,
            "game {reference:?}, GLB {imported:?}"
        );
    }
}
