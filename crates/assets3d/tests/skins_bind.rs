use assets3d::{Asset3dError, AuthoredForward, extract_skins, parse_and_validate_glb};
use fixed::{Affine3, Fx, Vec3Fx};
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

fn push_mat4(bin: &mut Vec<u8>, cols: [[u32; 4]; 4]) {
    for c in cols {
        for w in c {
            bin.extend_from_slice(&w.to_le_bytes());
        }
    }
}

#[test]
fn skins_extract_wrapper_rest_chain_and_inverse_bind_with_forward_turn() {
    // Wrapper (0, 1, 0) -> joint 0 at (1, 0, 2) -> joint 1 at (0, 2, 0).
    // Authored world positions: joint 0 = (1, 1, 2), joint 1 = (1, 3, 2).
    let mut bin = Vec::new();
    // IBM0 = translate(-1, -1, -2)
    push_mat4(
        &mut bin,
        [
            [0x3F80_0000, 0, 0, 0],
            [0, 0x3F80_0000, 0, 0],
            [0, 0, 0x3F80_0000, 0],
            [0xBF80_0000, 0xBF80_0000, 0xC000_0000, 0x3F80_0000],
        ],
    );
    // IBM1 = translate(-1, -3, -2)
    push_mat4(
        &mut bin,
        [
            [0x3F80_0000, 0, 0, 0],
            [0, 0x3F80_0000, 0, 0],
            [0, 0, 0x3F80_0000, 0],
            [0xBF80_0000, 0xC040_0000, 0xC000_0000, 0x3F80_0000],
        ],
    );

    let glb = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [
                { "name": "skeleton_path", "translation": [0, 1, 0], "children": [1] },
                { "name": "j0", "translation": [1, 0, 2], "children": [2] },
                { "name": "j1", "translation": [0, 2, 0] }
            ],
            "skins": [{ "name": "arm", "joints": [1, 2], "inverseBindMatrices": 0 }],
            "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 128 }],
            "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 2, "type": "MAT4" }]
        }),
        &bin,
    );
    let parsed = parse_and_validate_glb(&glb).unwrap();
    let skins = extract_skins(&parsed, AuthoredForward::PosZ).unwrap();
    assert_eq!(skins.len(), 1);
    let s = &skins[0];
    assert_eq!(s.joints.len(), 2);
    assert_eq!(s.joints[0].parent, None);
    assert_eq!(s.joints[1].parent, Some(0));

    let j0_local = Affine3::from_trs(
        s.joints[0].rest_pos,
        s.joints[0].rest_rot,
        s.joints[0].rest_scale,
    );
    let j1_local = Affine3::from_trs(
        s.joints[1].rest_pos,
        s.joints[1].rest_rot,
        s.joints[1].rest_scale,
    );
    let w0 = s.root_transform.then(j0_local);
    let w1 = w0.then(j1_local);
    assert_eq!(
        w1.translation,
        Vec3Fx::new(Fx::from_int(-1), Fx::from_int(3), Fx::from_int(-2))
    );
    assert_eq!(w0.then(s.joints[0].inverse_bind), Affine3::IDENTITY);
    assert_eq!(w1.then(s.joints[1].inverse_bind), Affine3::IDENTITY);

    let dup_glb = pack_glb(
        json!({
            "asset": { "version": "2.0" },
            "nodes": [{ "name": "j0" }],
            "skins": [{ "joints": [0, 0] }]
        }),
        &[],
    );
    assert!(matches!(
        extract_skins(
            &parse_and_validate_glb(&dup_glb).unwrap(),
            AuthoredForward::PosZ
        ),
        Err(Asset3dError::DuplicateJoint { node: 0 })
    ));
}
