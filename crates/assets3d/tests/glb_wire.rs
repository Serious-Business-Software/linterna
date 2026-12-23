use assets3d::{Asset3dError, JsonDecimal, parse_glb_chunks};
use fixed::Fx;

fn pack_glb(json: &[u8], bin: Option<&[u8]>) -> Vec<u8> {
    let mut j_pad = json.to_vec();
    while !j_pad.len().is_multiple_of(4) {
        j_pad.push(b' ');
    }
    let mut b_pad = bin.map(|b| b.to_vec()).unwrap_or_default();
    while !b_pad.len().is_multiple_of(4) {
        b_pad.push(0);
    }
    let total = 12 + 8 + j_pad.len() + if bin.is_some() { 8 + b_pad.len() } else { 0 };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(j_pad.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&j_pad);
    if bin.is_some() {
        out.extend_from_slice(&(b_pad.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        out.extend_from_slice(&b_pad);
    }
    out
}

#[test]
fn glb_wire_rejects_bad_magic_and_truncated_chunk_lengths() {
    assert!(matches!(
        parse_glb_chunks(b"not_a_glb_12"),
        Err(Asset3dError::BadMagic)
    ));
    let mut truncated = Vec::from(*b"glTF");
    truncated.extend_from_slice(&2u32.to_le_bytes());
    truncated.extend_from_slice(&100u32.to_le_bytes());
    assert!(matches!(
        parse_glb_chunks(&truncated),
        Err(Asset3dError::LengthMismatch)
    ));

    let mut header_only = Vec::from(*b"glTF");
    header_only.extend_from_slice(&2u32.to_le_bytes());
    header_only.extend_from_slice(&12u32.to_le_bytes());
    assert!(matches!(
        parse_glb_chunks(&header_only),
        Err(Asset3dError::MissingJsonChunk)
    ));

    let mut overflow = Vec::from(*b"glTF");
    overflow.extend_from_slice(&2u32.to_le_bytes());
    overflow.extend_from_slice(&24u32.to_le_bytes());
    overflow.extend_from_slice(&u32::MAX.to_le_bytes());
    overflow.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    overflow.extend_from_slice(b"{}  ");
    assert!(matches!(
        parse_glb_chunks(&overflow),
        Err(Asset3dError::ChunkOverflow | Asset3dError::LengthMismatch)
    ));
}

#[test]
fn glb_wire_parses_arcilla_json_decimals_and_extras_without_floats() {
    let json = br#"{
        "asset": { "version": "2.0", "extras": { "renderForward": "+Z" } },
        "scene": 0,
        "scenes": [{ "nodes": [0], "extras": { "renderForward": "+Z" } }],
        "nodes": [{
            "name": "hand_socket",
            "matrix": [1,0,0,0, 0,1,0,0, 0,0,1,0, 0.4,1.0,1e-1,1],
            "weights": [0.5, 0.25],
            "extras": { "renderLandmark": "right_hand" }
        }],
        "meshes": [{
            "primitives": [{
                "attributes": { "POSITION": 0 },
                "extras": { "renderPartName": "torso", "renderPartOrder": 2 }
            }],
            "extras": { "targetNames": ["smile"] }
        }],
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
    }"#;
    let bin = [1u8, 2, 3, 4];
    let glb = pack_glb(json, Some(&bin));
    let parsed = parse_glb_chunks(&glb).expect("valid glb");
    assert_eq!(parsed.bin, &bin);
    assert_eq!(
        parsed
            .root
            .asset
            .extras
            .as_ref()
            .and_then(|e| e.render_forward.as_deref()),
        Some("+Z")
    );
    let m = parsed.root.nodes[0].matrix.as_ref().expect("matrix");
    assert_eq!(
        m[12].to_fx().expect("0.4"),
        Fx::from_decimal("0.4").unwrap()
    );
    assert_eq!(
        m[14].to_fx().expect("1e-1"),
        Fx::from_decimal("0.1").unwrap()
    );
    let dec: JsonDecimal = serde_json::from_str("0.5").expect("json decimal");
    assert_eq!(dec.to_q30().expect("q30"), 1 << 29);
    assert!(parsed.root.meshes[0].primitives[0].indices.is_none());
    assert_eq!(
        parsed.root.meshes[0].primitives[0]
            .extras
            .as_ref()
            .and_then(|e| e.render_part_name.as_deref()),
        Some("torso")
    );
    assert!(parsed.root.accessors[0].buffer_view.is_none());
    assert!(parsed.root.accessors[0].sparse.is_some());
}
