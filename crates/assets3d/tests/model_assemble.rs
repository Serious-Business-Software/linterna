use assets3d::{Asset3dError, L3D_MAGIC, L3dVertexWords, ModelAsset3d};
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

#[test]
fn model_asset_assembles_72_byte_vertex_words_and_deterministic_fingerprint() {
    assert_eq!(&L3D_MAGIC, b"L3D1");
    assert_eq!(std::mem::size_of::<L3dVertexWords>(), 72);

    let mut bin2 = Vec::new();
    for w in [0u32, 0, 0, 0x3F80_0000, 0, 0, 0, 0x3F80_0000, 0] {
        bin2.extend_from_slice(&w.to_le_bytes());
    }
    bin2.extend_from_slice(&[0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
    for _ in 0..3 {
        for w in [0x3F40_0000u32, 0x3E80_0000, 0, 0] {
            bin2.extend_from_slice(&w.to_le_bytes());
        }
    }
    for w in [0u32, 0x3E80_0000, 0x3F00_0000] {
        bin2.extend_from_slice(&w.to_le_bytes());
    }
    let glb2 = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [
                { "name": "mesh_node", "mesh": 0, "skin": 0 },
                { "name": "j0", "children": [2] },
                { "name": "j1", "translation": [0, 1, 0] }
            ],
            "skins": [{ "joints": [1, 2] }],
            "meshes": [{
                "primitives": [{
                    "attributes": { "POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2 }
                }]
            }],
            "animations": [{
                "name": "idle",
                "samplers": [{ "input": 3, "output": 0 }],
                "channels": [{ "sampler": 0, "target": { "node": 2, "path": "translation" } }]
            }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
                { "buffer": 0, "byteOffset": 36, "byteLength": 12 },
                { "buffer": 0, "byteOffset": 48, "byteLength": 48 },
                { "buffer": 0, "byteOffset": 96, "byteLength": 12 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5121, "count": 3, "type": "VEC4" },
                { "bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC4" },
                { "bufferView": 3, "componentType": 5126, "count": 3, "type": "SCALAR" }
            ]
        }),
        &bin2,
    );

    let (m1, _) = ModelAsset3d::from_glb_bytes(&glb2).expect("assemble");
    let (m2, _) = ModelAsset3d::from_glb_bytes(&glb2).expect("assemble2");
    assert_eq!(m1.fingerprint, m2.fingerprint);
    assert_ne!(m1.fingerprint, [0u8; 32]);
    assert_eq!(m1.submeshes.len(), 1);
    assert_eq!(m1.submeshes[0].indices, vec![0, 1, 2]);
    assert_eq!(m1.submeshes[0].vertices[0].color_rgba8, 0xFFFF_FFFF);
    assert_eq!(
        m1.submeshes[0].vertices[0].joints_u8x4,
        u32::from_le_bytes([0, 1, 0, 0])
    );
    assert_eq!(m1.skins.len(), 1);
    assert_eq!(m1.clips.len(), 1);
    assert!(matches!(
        Asset3dError::InvalidL3d("x"),
        Asset3dError::InvalidL3d("x")
    ));
}
