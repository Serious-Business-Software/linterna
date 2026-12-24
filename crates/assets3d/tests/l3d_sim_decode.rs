use assets3d::{Asset3dError, ModelAsset3d};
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
fn l3d_sim_decode_verifies_checksum_and_roundtrips_simulation_metadata() {
    let mut bin = Vec::new();
    for w in [0u32, 0, 0, 0x3F80_0000, 0, 0, 0, 0x3F80_0000, 0] {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    let glb = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": [0, 1] }],
            "nodes": [
                { "name": "box-convex", "mesh": 0 },
                { "name": "hand_r", "translation": [0.4, 1, 0.2], "extras": { "renderLandmark": "hand_r" } }
            ],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
            "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
            "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }]
        }),
        &bin,
    );
    let (model, _) = ModelAsset3d::from_glb_bytes(&glb).unwrap();
    let encoded = model.encode_l3d();
    let (fp, sim) = ModelAsset3d::decode_l3d_sim(&encoded).expect("decode_l3d_sim");
    assert_eq!(fp, model.fingerprint);
    assert_eq!(sim, model.sim);

    assert!(matches!(
        ModelAsset3d::decode_l3d_sim(&encoded[..12]),
        Err(Asset3dError::InvalidL3d(_))
    ));
    let mut tampered = encoded.clone();
    tampered[42] ^= 0xFF;
    assert!(matches!(
        ModelAsset3d::decode_l3d_sim(&tampered),
        Err(Asset3dError::InvalidL3d(_))
    ));
}
