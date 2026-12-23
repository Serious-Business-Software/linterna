use assets3d::{Asset3dError, ParsedGlb, parse_glb_chunks};
use fixed::Fx;
use serde_json::json;

fn pack_test_glb(json: serde_json::Value, bin: &[u8]) -> Vec<u8> {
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
fn accessor_decoder_rejects_overflow_and_reads_dense_omitted_and_sparse() {
    let overflow_json = json!({
        "asset": { "version": "2.0" },
        "bufferViews": [{ "buffer": 0, "byteOffset": u32::MAX - 4, "byteLength": 16 }]
    });
    let glb = pack_test_glb(overflow_json, &[0; 32]);
    let raw = parse_glb_chunks(&glb).expect("chunks");
    assert!(matches!(
        ParsedGlb::from_chunks(raw),
        Err(Asset3dError::BufferBoundsOverflow)
    ));

    let mut sparse_bin = Vec::new();
    sparse_bin.extend_from_slice(&[2u8, 0, 0, 0]);
    sparse_bin.extend_from_slice(&0x3F80_0000u32.to_le_bytes());
    sparse_bin.extend_from_slice(&0xC000_0000u32.to_le_bytes());
    sparse_bin.extend_from_slice(&0x3F00_0000u32.to_le_bytes());
    sparse_bin.extend_from_slice(&1u16.to_le_bytes());
    sparse_bin.extend_from_slice(&2u16.to_le_bytes());
    sparse_bin.extend_from_slice(&0u16.to_le_bytes());

    let sparse_ok = json!({
        "asset": { "version": "2.0" },
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 1 },
            { "buffer": 0, "byteOffset": 4, "byteLength": 12 },
            { "buffer": 0, "byteOffset": 16, "byteLength": 6 }
        ],
        "accessors": [
            {
                "componentType": 5126,
                "count": 3,
                "type": "VEC3",
                "sparse": {
                    "count": 1,
                    "indices": { "bufferView": 0, "componentType": 5121 },
                    "values": { "bufferView": 1 }
                }
            },
            { "bufferView": 2, "componentType": 5123, "count": 3, "type": "SCALAR" }
        ]
    });
    let glb_ok = pack_test_glb(sparse_ok, &sparse_bin);
    let parsed = ParsedGlb::from_chunks(parse_glb_chunks(&glb_ok).unwrap()).expect("valid sparse");
    let vecs = parsed.read_vec3_fx(0).expect("vec3 fx");
    assert_eq!(vecs.len(), 3);
    assert_eq!(vecs[0].x, Fx::ZERO);
    assert_eq!(vecs[2].x, Fx::ONE);
    assert_eq!(vecs[2].y, Fx::from_int(-2));
    assert_eq!(vecs[2].z, Fx::ratio(1, 2));
    assert_eq!(parsed.read_indices(1).expect("indices"), vec![1, 2, 0]);

    let mut sparse_oob_bin = sparse_bin;
    sparse_oob_bin[0] = 3;
    let glb_oob = pack_test_glb(
        json!({
            "asset": { "version": "2.0" },
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 1 },
                { "buffer": 0, "byteOffset": 4, "byteLength": 12 }
            ],
            "accessors": [{
                "componentType": 5126,
                "count": 3,
                "type": "VEC3",
                "sparse": {
                    "count": 1,
                    "indices": { "bufferView": 0, "componentType": 5121 },
                    "values": { "bufferView": 1 }
                }
            }]
        }),
        &sparse_oob_bin,
    );
    assert!(matches!(
        ParsedGlb::from_chunks(parse_glb_chunks(&glb_oob).unwrap()),
        Err(Asset3dError::IndexOutOfBounds)
    ));
}
