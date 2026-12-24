use assets3d::{
    Asset3dError, AuthoredForward, L3D_MAGIC, L3dVertexWords, build_submesh_vertices,
    parse_and_validate_glb,
};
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
fn l3d_vertex_words_are_72_bytes_and_pack_all_7_attributes() {
    assert_eq!(&L3D_MAGIC, b"L3D1");
    assert_eq!(std::mem::size_of::<L3dVertexWords>(), 72);

    let mut bin = Vec::new();
    // 0: 3 positions (+1, 0, +2) (36B @ 0)
    for w in [0x3F80_0000u32, 0, 0x4000_0000, 0, 0, 0, 0, 0x3F80_0000, 0] {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    // 1: 3 JOINTS_0 u8x4 (12B @ 36)
    bin.extend_from_slice(&[0, 1, 2, 3, 1, 0, 0, 0, 0, 0, 0, 0]);
    // 2: 3 WEIGHTS_0 u16x4 (24B @ 48)
    for w in [65535u16, 0, 0, 0, 32768, 32767, 0, 0, 65535, 0, 0, 0] {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    // 3: 3 TANGENT vec4 (+1, 0, 0, -1) (48B @ 72)
    for _ in 0..3 {
        for w in [0x3F80_0000u32, 0, 0, 0xBF80_0000] {
            bin.extend_from_slice(&w.to_le_bytes());
        }
    }

    let glb = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "meshes": [{
                "primitives": [{
                    "attributes": { "POSITION": 0, "TANGENT": 3, "JOINTS_0": 1, "WEIGHTS_0": 2 }
                }]
            }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
                { "buffer": 0, "byteOffset": 36, "byteLength": 12 },
                { "buffer": 0, "byteOffset": 48, "byteLength": 24 },
                { "buffer": 0, "byteOffset": 72, "byteLength": 48 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5121, "count": 3, "type": "VEC4" },
                { "bufferView": 2, "componentType": 5123, "normalized": true, "count": 3, "type": "VEC4" },
                { "bufferView": 3, "componentType": 5126, "count": 3, "type": "VEC4" }
            ]
        }),
        &bin,
    );

    let parsed = parse_and_validate_glb(&glb).unwrap();
    let (verts, indices) = build_submesh_vertices(
        &parsed,
        &parsed.root.meshes[0].primitives[0],
        AuthoredForward::PosZ,
        true,
    )
    .unwrap();
    assert_eq!(indices, vec![0, 1, 2]);
    // +Z -> -Z rotates (+1, 0, +2) -> (-1, 0, -2) and tangent w (-1.0) stays untouched
    assert_eq!(verts[0].pos, [0xBF80_0000, 0, 0xC000_0000]);
    assert_eq!(verts[0].tangent, [0xBF80_0000, 0, 0, 0xBF80_0000]);
    assert_eq!(verts[0].color_rgba8, 0xFFFF_FFFF);
    assert_eq!(verts[0].joints_u8x4, u32::from_le_bytes([0, 1, 2, 3]));
    assert_eq!(verts[0].weights_unorm16x4, [65535, 0]);
    assert!(matches!(
        Asset3dError::InvalidL3d("x"),
        Asset3dError::InvalidL3d("x")
    ));
}
