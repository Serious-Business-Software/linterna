#![cfg(feature = "d3")]

use assets3d::model::ModelAsset3d;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Mesh3dId, ModelPack, Pose3d,
    Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::readback::RgbaImage;
use serde_json::json;

fn wp(x: f32, y: f32, z: f32) -> WorldPos3 {
    let f = |v: f32| Fx((v * 65536.0).round() as i32);
    WorldPos3::from_units(f(x), f(y), f(z))
}

fn png_bytes(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
    out
}

fn pack_glb(root: serde_json::Value, mut bin: Vec<u8>) -> Vec<u8> {
    let mut j = serde_json::to_vec(&root).unwrap();
    while !j.len().is_multiple_of(4) {
        j.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + j.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(j.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&j);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&bin);
    out
}

fn quad_glb(mat: serde_json::Value, images_png: &[&[u8]], exts: &[&str]) -> &'static [u8] {
    let mut bin = Vec::new();
    let pos: [f32; 12] = [
        -1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0, -1.0, 1.0, 0.0,
    ];
    let nrm: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
    let uv: [f32; 8] = [0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0];
    let tan: [f32; 16] = [
        1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0,
    ];
    let idx: [u16; 6] = [0, 1, 2, 0, 2, 3];

    let mut bvs = Vec::new();
    let push_f = |bin: &mut Vec<u8>, bvs: &mut Vec<serde_json::Value>, xs: &[f32]| {
        let off = bin.len();
        for &v in xs {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        bvs.push(json!({ "buffer": 0, "byteOffset": off, "byteLength": bin.len() - off }));
    };
    push_f(&mut bin, &mut bvs, &pos);
    push_f(&mut bin, &mut bvs, &nrm);
    push_f(&mut bin, &mut bvs, &uv);
    push_f(&mut bin, &mut bvs, &tan);
    let idx_off = bin.len();
    for i in idx {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    bvs.push(json!({ "buffer": 0, "byteOffset": idx_off, "byteLength": 12 }));

    let mut imgs = Vec::new();
    let mut texs = Vec::new();
    for (ti, p) in images_png.iter().enumerate() {
        let off = bin.len();
        bin.extend_from_slice(p);
        let bv_i = bvs.len();
        bvs.push(json!({ "buffer": 0, "byteOffset": off, "byteLength": p.len() }));
        imgs.push(json!({ "bufferView": bv_i, "mimeType": "image/png" }));
        texs.push(json!({ "source": ti }));
    }

    let root = json!({
        "asset": { "version": "2.0", "extras": { "renderForward": "-Z" } },
        "extensionsUsed": exts,
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": bvs,
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [-1, -1, 0], "max": [1, 1, 0] },
            { "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2" },
            { "bufferView": 3, "componentType": 5126, "count": 4, "type": "VEC4" },
            { "bufferView": 4, "componentType": 5123, "count": 6, "type": "SCALAR" }
        ],
        "images": imgs,
        "textures": texs,
        "materials": [mat],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2, "TANGENT": 3 }, "indices": 4, "material": 0 }] }],
        "nodes": [{ "name": "quad", "mesh": 0 }],
        "scenes": [{ "nodes": [0] }],
        "scene": 0
    });
    let glb = pack_glb(root, bin);
    let (model, _) = ModelAsset3d::from_glb_bytes(&glb).expect("parse glb");
    Box::leak(model.encode_l3d().into_boxed_slice())
}

fn px(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.pixels[i],
        img.pixels[i + 1],
        img.pixels[i + 2],
        img.pixels[i + 3],
    ]
}

fn luma(p: [u8; 4]) -> u32 {
    u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])
}

#[test]
fn pbr_normal_map_and_uv_transform_match_gltf_plus_y_convention() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let checker = png_bytes(
        2,
        2,
        &[
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ],
    );
    let n_up = png_bytes(1, 1, &[128, 240, 160, 255]);
    let n_dn = png_bytes(1, 1, &[128, 15, 160, 255]);
    let white = png_bytes(1, 1, &[255, 255, 255, 255]);

    let uv_blob = quad_glb(
        json!({
            "extensions": { "KHR_materials_unlit": {} },
            "pbrMetallicRoughness": {
                "baseColorTexture": {
                    "index": 0,
                    "extensions": { "KHR_texture_transform": { "offset": [0.55, 0.55], "scale": [0.4, 0.4] } }
                }
            }
        }),
        &[&checker],
        &["KHR_materials_unlit", "KHR_texture_transform"],
    );
    let n_up_blob = quad_glb(
        json!({
            "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "metallicFactor": 0.0, "roughnessFactor": 0.9 },
            "normalTexture": { "index": 1 }
        }),
        &[&white, &n_up],
        &[],
    );
    let n_dn_blob = quad_glb(
        json!({
            "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "metallicFactor": 0.0, "roughnessFactor": 0.9 },
            "normalTexture": { "index": 1 }
        }),
        &[&white, &n_dn],
        &[],
    );
    let blobs: &'static [&'static [u8]] =
        Box::leak(vec![uv_blob, n_up_blob, n_dn_blob].into_boxed_slice());
    let pack: &'static ModelPack = Box::leak(Box::new(ModelPack { blobs }));

    let mut list_uv = DrawList3d::default();
    list_uv.set_camera(Camera3d::look_at(
        wp(0.0, 0.0, 2.0),
        wp(0.0, 0.0, 0.0),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    ));
    list_uv.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        tonemap: Tonemap3d::None,
        ..Default::default()
    });
    list_uv.push(
        1,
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
    let empty2d = DrawList::default();
    let img_uv = cap.capture_3d(&list_uv, &empty2d, [64, 64]).unwrap();
    let c = px(&img_uv, 32, 32);
    assert!(
        c[0] > 180 && c[1] > 180 && c[2] < 30,
        "expected yellow UV crop, got {c:?}"
    );

    let mut list_n = DrawList3d::default();
    list_n.set_camera(Camera3d::look_at(
        wp(0.0, 0.0, 3.5),
        wp(0.0, 0.0, 0.0),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    ));
    list_n.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    list_n.push(
        10,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ZERO, Fx::from_int(-1), Fx::ratio(-1, 5)),
            },
            color: Color::White,
            intensity: Fx::from_int(2),
            shadows: false,
        },
    );
    list_n.push(
        1,
        DrawItem3d::Mesh {
            pose: Pose3d {
                pos: wp(-1.1, 0.0, 0.0),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId { pack, index: 1 },
            submesh: None,
            material_override: None,
            cast_shadows: false,
        },
    );
    list_n.push(
        2,
        DrawItem3d::Mesh {
            pose: Pose3d {
                pos: wp(1.1, 0.0, 0.0),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId { pack, index: 2 },
            submesh: None,
            material_override: None,
            cast_shadows: false,
        },
    );

    let img_n = cap.capture_3d(&list_n, &empty2d, [128, 64]).unwrap();
    let left_l = luma(px(&img_n, 40, 32));
    let right_l = luma(px(&img_n, 88, 32));
    assert!(
        left_l > right_l + 60,
        "glTF +Y green-up normal must face overhead light brighter: left={left_l} right={right_l}"
    );
}

#[test]
fn pbr_ao_roughness_emissive_and_shadow_work_for_glb_meshes() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let white = png_bytes(1, 1, &[255, 255, 255, 255]);
    let ao_dark = png_bytes(1, 1, &[20, 20, 20, 255]);
    let em_tex = png_bytes(1, 1, &[0, 220, 120, 255]);

    let ao_hi_blob = quad_glb(
        json!({ "pbrMetallicRoughness": { "metallicFactor": 0.0, "roughnessFactor": 1.0 }, "occlusionTexture": { "index": 0 } }),
        &[&white],
        &[],
    );
    let ao_lo_blob = quad_glb(
        json!({ "pbrMetallicRoughness": { "metallicFactor": 0.0, "roughnessFactor": 1.0 }, "occlusionTexture": { "index": 0 } }),
        &[&ao_dark],
        &[],
    );
    let em_blob = quad_glb(
        json!({
            "pbrMetallicRoughness": { "baseColorFactor": [0, 0, 0, 1], "metallicFactor": 0.0, "roughnessFactor": 1.0 },
            "emissiveFactor": [1.0, 1.0, 1.0],
            "emissiveTexture": { "index": 0 },
            "extensions": { "KHR_materials_emissive_strength": { "emissiveStrength": 2.0 } }
        }),
        &[&em_tex],
        &["KHR_materials_emissive_strength"],
    );
    let blobs: &'static [&'static [u8]] =
        Box::leak(vec![ao_hi_blob, ao_lo_blob, em_blob].into_boxed_slice());
    let pack: &'static ModelPack = Box::leak(Box::new(ModelPack { blobs }));

    let mut list = DrawList3d::default();
    list.set_camera(Camera3d::look_at(
        wp(0.0, 0.0, 3.8),
        wp(0.0, 0.0, 0.0),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::White),
        ambient_intensity: Fx::ONE,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    let s7 = Vec3Fx::splat(Fx::ratio(7, 10));
    for (id, x, idx) in [(1u32, -1.4, 0u16), (2, 0.0, 1), (3, 1.4, 2)] {
        list.push(
            id,
            DrawItem3d::Mesh {
                pose: Pose3d {
                    pos: wp(x, 0.0, 0.0),
                    rot: QuatFx::IDENTITY,
                },
                scale: s7,
                mesh: Mesh3dId { pack, index: idx },
                submesh: None,
                material_override: None,
                cast_shadows: false,
            },
        );
    }

    let empty2d = DrawList::default();
    let img = cap.capture_3d(&list, &empty2d, [120, 60]).unwrap();
    let hi = luma(px(&img, 41, 30));
    let lo = luma(px(&img, 60, 30));
    let em = px(&img, 79, 30);
    assert!(
        hi > lo + 80,
        "AO occlusion must darken ambient: hi={hi} lo={lo}"
    );
    assert!(
        em[1] > 150 && em[2] > 50 && em[0] < 30,
        "expected green-cyan emissive, got {em:?}"
    );

    let rough_lo_png = png_bytes(1, 1, &[0, 30, 0, 255]);
    let rough_hi_png = png_bytes(1, 1, &[0, 240, 0, 255]);
    let g_blob = quad_glb(
        json!({ "pbrMetallicRoughness": { "metallicFactor": 1.0, "roughnessFactor": 1.0, "metallicRoughnessTexture": { "index": 0 } } }),
        &[&rough_lo_png],
        &[],
    );
    let m_blob = quad_glb(
        json!({ "pbrMetallicRoughness": { "metallicFactor": 1.0, "roughnessFactor": 1.0, "metallicRoughnessTexture": { "index": 0 } } }),
        &[&rough_hi_png],
        &[],
    );
    let rblobs: &'static [&'static [u8]] = Box::leak(vec![g_blob, m_blob].into_boxed_slice());
    let rpack: &'static ModelPack = Box::leak(Box::new(ModelPack { blobs: rblobs }));
    let rlist = |idx: u16| {
        let mut l = DrawList3d::default();
        l.set_camera(Camera3d::look_at(
            wp(0.0, 0.0, 3.0),
            wp(0.0, 0.0, 0.0),
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(60),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(50),
            },
        ));
        l.set_environment(Environment3d {
            sky: Sky3d::Solid(Color::Black),
            ambient_intensity: Fx::ZERO,
            fog: None,
            tonemap: Tonemap3d::None,
        });
        l.push(
            10,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-1)),
                },
                color: Color::White,
                intensity: Fx::ratio(1, 2),
                shadows: true,
            },
        );
        l.push(
            1,
            DrawItem3d::Mesh {
                pose: Pose3d {
                    pos: wp(0.0, 0.0, 0.0),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                mesh: Mesh3dId {
                    pack: rpack,
                    index: idx,
                },
                submesh: None,
                material_override: None,
                cast_shadows: false,
            },
        );
        l
    };
    let glossy_l = luma(px(
        &cap.capture_3d(&rlist(0), &empty2d, [64, 64]).unwrap(),
        32,
        32,
    ));
    let matte_l = luma(px(
        &cap.capture_3d(&rlist(1), &empty2d, [64, 64]).unwrap(),
        32,
        32,
    ));
    assert!(
        glossy_l > matte_l + 150,
        "roughness channel G=30 must give tighter brighter specular than G=240: glossy={glossy_l} matte={matte_l}"
    );

    let mut slist = DrawList3d::default();
    slist.set_camera(Camera3d::look_at(
        wp(0.0, 0.0, 3.0),
        wp(0.0, 0.0, 0.0),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    ));
    slist.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    slist.push(
        10,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::from_int(-1), Fx::ZERO, Fx::from_int(-1)),
            },
            color: Color::White,
            intensity: Fx::from_int(2),
            shadows: true,
        },
    );
    slist.push(
        1,
        DrawItem3d::Mesh {
            pose: Pose3d {
                pos: wp(0.0, 0.0, 0.0),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::splat(Fx::from_int(2)),
            mesh: Mesh3dId {
                pack: rpack,
                index: 1,
            },
            submesh: None,
            material_override: None,
            cast_shadows: false,
        },
    );
    slist.push(
        2,
        DrawItem3d::Mesh {
            pose: Pose3d {
                pos: wp(0.8, 0.0, 1.0),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::splat(Fx::ratio(1, 2)),
            mesh: Mesh3dId { pack, index: 0 },
            submesh: None,
            material_override: None,
            cast_shadows: true,
        },
    );
    let simg = cap.capture_3d(&slist, &empty2d, [64, 64]).unwrap();
    let shadowed = luma(px(&simg, 28, 32));
    let lit_side = luma(px(&simg, 14, 32));
    assert!(
        lit_side > shadowed + 30,
        "caster mesh must cast directional shadow: lit={lit_side} shadowed={shadowed}"
    );
}
