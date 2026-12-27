//! A web pack (`Portable`) must not make a download larger than the older `L3D1` file did once a server compressed it.

use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::l3d2::{L3dView, crc32_ieee};
use assets3d::l3d2_types::{ChunkCodec, L3d2Profile};
use assets3d::material::{DecodedTexture3d, MaterialAsset3d, UvTransform3d};
use assets3d::model::ModelAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use fixed::{Aabb3, Fx, Vec3Fx};
use game::Rgba;
use game::d3::AlphaMode3d;
use miniz_oxide::deflate::compress_to_vec;

const SIDE: u32 = 256;
/// The header, chunk directory and footer, which do not grow with the model.
const CONTAINER_BYTES: usize = 1024;

/// The same scrambled bits for the same numbers.
fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ seed;
    for _ in 0..2 {
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    }
    h ^ (h >> 16)
}

fn image(texel: impl Fn(u32, u32) -> [u8; 3]) -> DecodedTexture3d {
    let all = (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y)));
    DecodedTexture3d {
        width: SIDE,
        height: SIDE,
        rgba: all
            .flat_map(|(x, y)| {
                let [r, g, b] = texel(x, y);
                [r, g, b, 255]
            })
            .collect(),
    }
}

/// Smooth hills with a little grain, as in a photograph.
fn photo(seed: u32) -> DecodedTexture3d {
    image(|x, y| {
        let corner = |cx, cy| hash(cx % 8, cy % 8, seed) & 0x7F;
        let (cx, cy, fx, fy) = (x / 32, y / 32, x % 32, y % 32);
        let top = corner(cx, cy) * (32 - fx) + corner(cx + 1, cy) * fx;
        let low = corner(cx, cy + 1) * (32 - fx) + corner(cx + 1, cy + 1) * fx;
        let hill = (top * (32 - fy) + low * fy) / 1024;
        let grain = hash(x, y, !seed) & 7;
        [64 + hill + grain, 70 + hill, 90 + hill / 2 + grain].map(|v| v as u8)
    })
}

/// One of sixteen colours for each `cell` by `cell` square.
fn pixel_art(cell: u32) -> DecodedTexture3d {
    image(|x, y| {
        let color = hash(x / cell, y / cell, 5) & 15;
        let [r, g, b, _] = hash(color, 0, 77).to_le_bytes();
        [r, g, b]
    })
}

fn gradient() -> DecodedTexture3d {
    image(|x, y| [x, y, (x + y) / 2].map(|v| v as u8))
}

fn model(textures: Vec<DecodedTexture3d>) -> ModelAsset3d {
    let slot = |i: u32| (textures.len() > i as usize).then_some(i);
    let vert = |x: f32, y: f32| L3dVertexWords {
        pos: [x, y, 0.0].map(f32::to_bits),
        normal: [0.0f32, 0.0, 1.0].map(f32::to_bits),
        uv0: [x, y].map(f32::to_bits),
        tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        color_rgba8: 0xFFFF_FFFF,
        uv1: [0; 2],
        joints_u8x4: 0,
        weights_unorm16x4: [0, 0],
    };
    ModelAsset3d {
        fingerprint: [7; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3 {
                min: Vec3Fx::ZERO,
                max: Vec3Fx::ONE,
            },
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0],
            colliders: Vec::new(),
        },
        submeshes: vec![SubmeshAsset3d {
            name: "mesh".to_owned(),
            part_order: None,
            group: 0,
            material: Some(0),
            skin: None,
            bone_palette: Vec::new(),
            vertices: vec![vert(0.0, 0.0), vert(1.0, 0.0), vert(0.0, 1.0)],
            indices: vec![0, 1, 2],
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
        }],
        materials: vec![MaterialAsset3d {
            base_color: Rgba::new(255, 255, 255, 255),
            metallic: 255,
            roughness: 255,
            emissive: Rgba::new(0, 0, 0, 255),
            emissive_strength: Fx::ONE,
            alpha_mode: AlphaMode3d::Opaque,
            double_sided: false,
            unlit: false,
            uv_transform: UvTransform3d::default(),
            base_color_tex: slot(0),
            normal_tex: slot(1),
            metallic_roughness_tex: slot(2),
            occlusion_tex: slot(3),
            emissive_tex: None,
        }],
        textures,
        skins: Vec::new(),
        clips: Vec::new(),
    }
}

fn cook(model: &ModelAsset3d, profile: L3d2Profile) -> Vec<u8> {
    let options = ModelPackOptions {
        profile,
        ..ModelPackOptions::default()
    };
    cook_model_to_l3d2(model, &options).expect("cook")
}

#[test]
fn a_web_pack_is_never_a_larger_download_than_the_old_format() {
    let kinds = [
        ("photo", vec![photo(1)]),
        ("photo maps", vec![photo(1), photo(2), photo(3), photo(4)]),
        ("pixel art", vec![pixel_art(8)]),
        ("fine pixel art", vec![pixel_art(1)]),
        ("gradient", vec![gradient()]),
        ("mixed", vec![pixel_art(1), photo(2)]),
    ];
    let mut larger = Vec::new();
    for (name, textures) in kinds {
        let model = model(textures);
        let old = compress_to_vec(&model.encode_l3d(), 6).len();
        let new = cook(&model, L3d2Profile::Portable).len();
        if new > old + CONTAINER_BYTES {
            larger.push(format!("{name}: {old} -> {new}"));
        }
    }
    assert!(larger.is_empty(), "larger downloads: {larger:#?}");
}

#[test]
fn a_web_pack_of_a_photo_is_much_smaller_than_the_old_format() {
    let model = model(vec![photo(1)]);
    let old = compress_to_vec(&model.encode_l3d(), 6).len();
    let new = cook(&model, L3d2Profile::Portable).len();
    assert!(new * 4 < old * 3, "{old} -> {new}");
}

#[test]
fn a_web_pack_stores_the_full_size_only_and_reads_back_exactly() {
    let model = model(vec![photo(1), photo(2), photo(3), photo(4)]);
    let blob = cook(&model, L3d2Profile::Portable);
    let view = L3dView::parse(&blob).expect("parse");
    let meta = view.meta().expect("meta");
    assert!(meta.textures.iter().all(|t| t.mips.len() == 1));
    assert_eq!(
        view.chunk_entry(*b"TEXD").expect("textures").codec,
        ChunkCodec::DeflateRows
    );
    let back = ModelAsset3d::decode_l3d(&blob).expect("decode");
    assert_eq!(back.textures[0].rgba, model.textures[0].rgba);

    // The GPU reads these as they are, so they keep their smaller levels.
    for profile in [L3d2Profile::DesktopBc, L3d2Profile::MobileEtc2] {
        let blob = cook(&model, profile);
        let meta = L3dView::parse(&blob).expect("parse").meta().expect("meta");
        assert!(meta.textures.iter().all(|t| t.mips.len() == 9));
    }
}

/// Every load runs the checksum over the whole pack, so it is quick, and its values must stay as they were.
#[test]
fn crc32_ieee_matches_the_bit_by_bit_definition_at_every_length() {
    let bytes: Vec<u8> = (0..67u32).map(|i| (i * i * 31 + 7) as u8).collect();
    for len in 0..=bytes.len() {
        let mut want = !0u32;
        for &b in &bytes[..len] {
            want ^= u32::from(b);
            for _ in 0..8 {
                want = (want >> 1) ^ (0xEDB8_8320 & (want & 1).wrapping_neg());
            }
        }
        assert_eq!(crc32_ieee(&bytes[..len]), !want, "{len} bytes");
    }
}
