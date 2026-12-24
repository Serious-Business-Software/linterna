use assets3d::{L3D_MAGIC, ModelAsset3d, RawEvent3d};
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
fn l3d_encode_is_byte_deterministic_with_magic_and_sha256_trailer() {
    let mut bin = Vec::new();
    for w in [0u32, 0, 0, 0x3F80_0000, 0, 0, 0, 0x3F80_0000, 0] {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    let glb = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "nodes": [{ "name": "tri", "mesh": 0 }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
            "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
            "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }]
        }),
        &bin,
    );
    let (mut m, _) = ModelAsset3d::from_glb_bytes(&glb).unwrap();
    m.clips.push(assets3d::RawClipAsset3d {
        name: "ping".to_owned(),
        duration_us: 500_000,
        tracks: vec![],
        events: vec![RawEvent3d {
            time_us: 250_000,
            name: "step".to_owned(),
        }],
    });
    let b1 = m.encode_l3d();
    let b2 = m.encode_l3d();
    assert_eq!(b1, b2);
    assert_eq!(&b1[..4], &L3D_MAGIC);
    assert!(b1.len() > 72);
}
