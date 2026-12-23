use assets3d::{Asset3dError, parse_and_validate_glb};
use serde_json::json;

fn pack_test_glb(json: serde_json::Value, bin: &[u8]) -> Vec<u8> {
    let mut j_pad = serde_json::to_vec(&json).expect("json bytes");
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

fn tri_bin() -> Vec<u8> {
    let mut bin = Vec::new();
    let verts: [[u32; 3]; 3] = [
        [0x0000_0000, 0x0000_0000, 0x0000_0000],
        [0x3F80_0000, 0x0000_0000, 0x0000_0000],
        [0x0000_0000, 0x3F80_0000, 0x0000_0000],
    ];
    for v in verts {
        for w in v {
            bin.extend_from_slice(&w.to_le_bytes());
        }
    }
    bin
}

#[test]
fn glb_validator_rejects_overflowing_accessors_cycles_and_nan_vertices() {
    let overflow_json = json!({
        "asset": { "version": "2.0" },
        "bufferViews": [{ "buffer": 0, "byteOffset": u32::MAX - 4, "byteLength": 16 }]
    });
    assert!(matches!(
        parse_and_validate_glb(&pack_test_glb(overflow_json, &[0; 32])),
        Err(Asset3dError::BufferBoundsOverflow)
    ));

    let cycle_json = json!({
        "asset": { "version": "2.0" },
        "nodes": [{ "children": [1] }, { "children": [0] }]
    });
    assert!(matches!(
        parse_and_validate_glb(&pack_test_glb(cycle_json, &[])),
        Err(Asset3dError::NodeCycle)
    ));

    let mut nan_bin = tri_bin();
    nan_bin[4..8].copy_from_slice(&0x7FC0_0000u32.to_le_bytes());
    let nan_json = json!({
        "asset": { "version": "2.0" },
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }]
    });
    assert!(matches!(
        parse_and_validate_glb(&pack_test_glb(nan_json, &nan_bin)),
        Err(Asset3dError::NonFiniteVertex)
    ));

    let mut idx_bin = tri_bin();
    idx_bin.extend_from_slice(&0u16.to_le_bytes());
    idx_bin.extend_from_slice(&1u16.to_le_bytes());
    idx_bin.extend_from_slice(&4u16.to_le_bytes());
    let oob_idx_json = json!({
        "asset": { "version": "2.0" },
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 6 }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" }
        ],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }]
    });
    assert!(matches!(
        parse_and_validate_glb(&pack_test_glb(oob_idx_json, &idx_bin)),
        Err(Asset3dError::IndexOutOfBounds)
    ));

    let mut sparse_bin = Vec::new();
    sparse_bin.extend_from_slice(&3u16.to_le_bytes());
    sparse_bin.extend_from_slice(&[0u8; 2]);
    sparse_bin.extend_from_slice(&0x3F80_0000u32.to_le_bytes());
    sparse_bin.extend_from_slice(&0u32.to_le_bytes());
    sparse_bin.extend_from_slice(&0u32.to_le_bytes());
    let sparse_oob_json = json!({
        "asset": { "version": "2.0" },
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 2 },
            { "buffer": 0, "byteOffset": 4, "byteLength": 12 }
        ],
        "accessors": [{
            "componentType": 5126,
            "count": 3,
            "type": "VEC3",
            "sparse": {
                "count": 1,
                "indices": { "bufferView": 0, "componentType": 5123 },
                "values": { "bufferView": 1 }
            }
        }]
    });
    assert!(matches!(
        parse_and_validate_glb(&pack_test_glb(sparse_oob_json, &sparse_bin)),
        Err(Asset3dError::IndexOutOfBounds)
    ));

    let valid_non_indexed_json = json!({
        "asset": { "version": "2.0" },
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }]
    });
    assert!(parse_and_validate_glb(&pack_test_glb(valid_non_indexed_json, &tri_bin())).is_ok());

    let mut four_verts = tri_bin();
    four_verts.extend_from_slice(&[0u8; 12]);
    let bad_tri_count_json = json!({
        "asset": { "version": "2.0" },
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 48 }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3" }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }]
    });
    assert!(matches!(
        parse_and_validate_glb(&pack_test_glb(bad_tri_count_json, &four_verts)),
        Err(Asset3dError::InvalidTriangleCount)
    ));

    let bad_quat_json = json!({
        "asset": { "version": "2.0" },
        "nodes": [{ "rotation": [1.5, 0, 0, 0] }]
    });
    assert!(matches!(
        parse_and_validate_glb(&pack_test_glb(bad_quat_json, &[])),
        Err(Asset3dError::NonUnitQuaternion)
    ));
}
