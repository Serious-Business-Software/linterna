use assets3d::{Asset3dError, ModelAsset3d, RawEvent3d};
use serde_json::json;

fn pack_glb(json: serde_json::Value, bin: &[u8]) -> Vec<u8> {
    let mut j_pad = serde_json::to_vec(&json).expect("json");
    while !j_pad.len().is_multiple_of(4) {
        j_pad.push(b' ');
    }
    let mut b_pad = bin.to_vec();
    while !b_pad.len().is_multiple_of(4) {
        b_pad.push(0);
    }
    let total = 12 + 8 + j_pad.len() + 8 + b_pad.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(j_pad.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&j_pad);
    out.extend_from_slice(&(b_pad.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&b_pad);
    out
}

fn make_rgba_png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 1, 1);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().unwrap();
    w.write_image_data(&[255, 128, 64, 255]).unwrap();
    drop(w);
    out
}

#[test]
fn l3d_codec_is_deterministic_roundtrips_and_rejects_corrupt_bytes() {
    let png = make_rgba_png();
    let mut bin = Vec::new();
    // 0: pos 3 verts (36B @ 0)
    for w in [0u32, 0, 0, 0x3F80_0000, 0, 0, 0, 0x3F80_0000, 0] {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    // 1: joints u8x4 (12B @ 36)
    bin.extend_from_slice(&[0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
    // 2: weights u16x4 (24B @ 48)
    for w in [65535u16, 0, 0, 0, 32768, 32767, 0, 0, 65535, 0, 0, 0] {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    // 3: key times (12B @ 72)
    for w in [0u32, 0x3E80_0000, 0x3F00_0000] {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    // 4: png bytes
    let png_off = bin.len();
    bin.extend_from_slice(&png);

    let glb = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [
                { "name": "hero", "mesh": 0, "skin": 0, "children": [1] },
                { "name": "j0", "children": [2] },
                { "name": "j1", "translation": [0, 1, 0] },
                { "name": "hand_r", "translation": [0.4, 1, 0.2], "extras": { "renderLandmark": "hand_r" } }
            ],
            "skins": [{ "name": "rig", "joints": [1, 2] }],
            "meshes": [{
                "extras": { "targetNames": ["blink"] },
                "primitives": [{
                    "attributes": { "POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2 },
                    "material": 0,
                    "targets": [{ "POSITION": 0 }]
                }]
            }],
            "images": [{ "bufferView": 4, "mimeType": "image/png" }],
            "textures": [{ "source": 0 }],
            "materials": [{
                "alphaMode": "MASK",
                "alphaCutoff": 0.5,
                "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } }
            }],
            "animations": [{
                "name": "run",
                "samplers": [{ "input": 3, "output": 0 }],
                "channels": [{ "sampler": 0, "target": { "node": 2, "path": "translation" } }]
            }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
                { "buffer": 0, "byteOffset": 36, "byteLength": 12 },
                { "buffer": 0, "byteOffset": 48, "byteLength": 24 },
                { "buffer": 0, "byteOffset": 72, "byteLength": 12 },
                { "buffer": 0, "byteOffset": png_off, "byteLength": png.len() }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5121, "count": 3, "type": "VEC4" },
                { "bufferView": 2, "componentType": 5123, "normalized": true, "count": 3, "type": "VEC4" },
                { "bufferView": 3, "componentType": 5126, "count": 3, "type": "SCALAR" }
            ]
        }),
        &bin,
    );

    let (mut model, _) = ModelAsset3d::from_glb_bytes(&glb).expect("from_glb");
    assert!(!model.skins.is_empty());
    assert!(!model.clips.is_empty());
    model.clips[0].events.push(RawEvent3d {
        time_us: 250_000,
        name: "footstep".to_owned(),
    });

    let e1 = model.encode_l3d();
    let e2 = model.encode_l3d();
    assert_eq!(e1, e2);
    let decoded = ModelAsset3d::decode_l3d(&e1).expect("decode_l3d");
    assert_eq!(decoded, model);

    // Truncated and bit-flipped bytes fail cleanly without panicking
    assert!(matches!(
        ModelAsset3d::decode_l3d(&e1[..10]),
        Err(Asset3dError::InvalidL3d(_))
    ));
    let mut bad_crc = e1.clone();
    bad_crc[42] ^= 0xFF;
    assert!(matches!(
        ModelAsset3d::decode_l3d(&bad_crc),
        Err(Asset3dError::InvalidL3d(_))
    ));
}
