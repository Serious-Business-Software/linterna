use assets3d::{Asset3dError, AuthoredForward, extract_morph_targets, parse_and_validate_glb};
use fixed::Fx;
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
fn arcilla_256_morph_targets_sparse_and_tangent_deltas_import_and_257_fails() {
    let mut bin = Vec::new();
    // Base POSITION: 3 verts (36 bytes @ 0)
    for w in [0u32, 0, 0, 0x3F80_0000, 0, 0, 0, 0x3F80_0000, 0] {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    // Dense POSITION delta (36 bytes @ 36): vertex 0 = (1.0, 2.0, 3.0)
    for w in [0x3F80_0000u32, 0x4000_0000, 0x4040_0000, 0, 0, 0, 0, 0, 0] {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    // Sparse index u16 [1] padded to 4 bytes (4 bytes @ 72, bv len 2)
    bin.extend_from_slice(&1u16.to_le_bytes());
    bin.extend_from_slice(&[0u8; 2]);
    // Sparse TANGENT value VEC3 (12 bytes @ 76): (-1.0, 0.0, 2.0)
    for w in [0xBF80_0000u32, 0, 0x4000_0000] {
        bin.extend_from_slice(&w.to_le_bytes());
    }
    // Sparse index u32 [2] (4 bytes @ 88)
    bin.extend_from_slice(&2u32.to_le_bytes());

    let mut targets = vec![json!({ "POSITION": 1, "NORMAL": 2, "TANGENT": 3 })];
    let mut names = vec!["smile".to_owned()];
    for i in 1..256 {
        names.push(format!("shape_{i}"));
        targets.push(json!({ "POSITION": 2, "TANGENT": 4 }));
    }

    let doc = json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [
            { "name": "skeleton_path", "translation": [0, 1, 0], "children": [1] },
            { "name": "head", "mesh": 0 }
        ],
        "meshes": [{
            "extras": { "targetNames": names },
            "weights": [0.5],
            "primitives": [{
                "attributes": { "POSITION": 0 },
                "extras": { "renderPartName": "face", "renderPartOrder": 1 },
                "targets": targets
            }]
        }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 36, "byteLength": 36 },
            { "buffer": 0, "byteOffset": 72, "byteLength": 2 },
            { "buffer": 0, "byteOffset": 76, "byteLength": 12 },
            { "buffer": 0, "byteOffset": 88, "byteLength": 4 }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3" },
            { "componentType": 5126, "count": 3, "type": "VEC3" },
            {
                "componentType": 5126,
                "count": 3,
                "type": "VEC3",
                "sparse": {
                    "count": 1,
                    "indices": { "bufferView": 2, "componentType": 5123 },
                    "values": { "bufferView": 3 }
                }
            },
            {
                "componentType": 5126,
                "count": 3,
                "type": "VEC3",
                "sparse": {
                    "count": 1,
                    "indices": { "bufferView": 4, "componentType": 5125 },
                    "values": { "bufferView": 3 }
                }
            }
        ]
    });

    let glb_256 = pack_glb(doc.clone(), &bin);
    let parsed_256 = parse_and_validate_glb(&glb_256).unwrap();
    let sets = extract_morph_targets(&parsed_256, AuthoredForward::PosZ).unwrap();
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].part_name.as_deref(), Some("face"));
    assert_eq!(sets[0].part_order, Some(1));
    assert_eq!(sets[0].default_weights, vec![Fx::ratio(1, 2)]);
    assert_eq!(sets[0].targets.len(), 256);
    assert_eq!(sets[0].targets[0].name, "smile");
    // +Z -> -Z turns (1.0, 2.0, 3.0) to (-1.0, 2.0, -3.0)
    assert_eq!(
        sets[0].targets[0].pos_deltas[0],
        [0xBF80_0000, 0x4000_0000, 0xC040_0000]
    );
    // Omitted bufferView NORMAL is zero
    assert_eq!(sets[0].targets[0].normal_deltas[0], [0, 0, 0]);
    // Sparse u16 TANGENT on vertex 1: (-1.0, 0.0, 2.0) turns to (+1.0, 0.0, -2.0)
    assert_eq!(
        sets[0].targets[0].tangent_deltas[1],
        [0x3F80_0000, 0, 0xC000_0000]
    );
    // Sparse u32 TANGENT on vertex 2
    assert_eq!(
        sets[0].targets[1].tangent_deltas[2],
        [0x3F80_0000, 0, 0xC000_0000]
    );

    let mut too_many = doc;
    too_many["meshes"][0]["primitives"][0]["targets"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "POSITION": 2 }));
    let glb_257 = pack_glb(too_many, &bin);
    assert!(matches!(
        extract_morph_targets(
            &parse_and_validate_glb(&glb_257).unwrap(),
            AuthoredForward::PosZ
        ),
        Err(Asset3dError::TooManyMorphTargets { count: 257 })
    ));
}
