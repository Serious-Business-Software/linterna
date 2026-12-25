#![cfg(feature = "d3")]

use assets3d::model::ModelAsset3d;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Mesh3dId, ModelPack, Pose3d, Projection3d,
    Sky3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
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

/// The middle of a model with a 256 pixel texture, drawn about 40 pixels wide.
fn far_quad(mat: serde_json::Value, texel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<[u8; 4]> {
    let mut rgba = Vec::new();
    for y in 0..256 {
        for x in 0..256 {
            rgba.extend_from_slice(&texel(x, y));
        }
    }
    let blob = quad_glb(
        mat,
        &[&png_bytes(256, 256, &rgba)],
        &["KHR_materials_unlit"],
    );
    let blobs: &'static [&'static [u8]] = Box::leak(vec![blob].into_boxed_slice());
    let pack: &'static ModelPack = Box::leak(Box::new(ModelPack { blobs }));
    let mut list = DrawList3d::new();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(45),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(50),
    };
    let eye = wp(0.03, 0.02, 7.7);
    list.set_camera(Camera3d::look_at(eye, wp(0.03, 0.02, 0.0), Vec3Fx::Y, proj));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::rgb(0, 0, 255))),
        tonemap: Tonemap3d::None,
        ..Default::default()
    });
    list.push(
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
    let mut cap = Capturer::new().expect("headless gpu");
    let img = cap
        .capture_3d(&list, &DrawList::default(), [128, 128])
        .unwrap();
    let middle = 52..76;
    middle
        .clone()
        .flat_map(|y| middle.clone().map(move |x| (x, y)))
        .map(|(x, y)| img.pixel(x, y))
        .collect()
}

#[test]
fn a_fine_pattern_far_away_is_its_average_and_not_noise() {
    let mat = json!({
        "extensions": { "KHR_materials_unlit": {} },
        "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } }
    });
    let pixels = far_quad(mat, |x, y| {
        let v = if (x + y) % 2 == 0 { 255 } else { 0 };
        [v, v, v, 255]
    });
    // Half the light of white is 188 in sRGB. Averaging the stored bytes would give 128.
    for p in pixels {
        assert!(p[0].abs_diff(188) <= 3, "{p:?}");
    }
}

#[test]
fn clear_texels_do_not_darken_a_cut_out_far_away() {
    let mat = json!({
        "alphaMode": "MASK",
        "alphaCutoff": 0.25,
        "extensions": { "KHR_materials_unlit": {} },
        "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } }
    });
    let pixels = far_quad(mat, |x, _| {
        if x % 2 == 0 {
            [255, 0, 0, 255]
        } else {
            [0, 0, 0, 0]
        }
    });
    for p in pixels {
        assert!(p[0] >= 252 && p[1] < 4 && p[2] < 4, "{p:?}");
    }
}
