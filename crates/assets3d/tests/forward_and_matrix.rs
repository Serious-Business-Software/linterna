use assets3d::{
    Asset3dError, AuthoredForward, GlbNode, decompose_node_matrix, node_local_trs,
    parse_and_validate_glb, resolve_forward,
};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use serde_json::json;

fn pack_glb(json: serde_json::Value) -> Vec<u8> {
    let mut j_pad = serde_json::to_vec(&json).expect("json");
    while !j_pad.len().is_multiple_of(4) {
        j_pad.push(b' ');
    }
    let total = 12 + 8 + j_pad.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(j_pad.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&j_pad);
    out
}

#[test]
fn resolve_forward_and_matrix_decomposition_are_float_free() {
    let def_glb = pack_glb(json!({ "asset": { "version": "2.0" } }));
    assert_eq!(
        resolve_forward(&parse_and_validate_glb(&def_glb).unwrap().root).unwrap(),
        AuthoredForward::PosZ
    );

    let conflict_glb = pack_glb(json!({
        "asset": { "version": "2.0", "extras": { "renderForward": "+Z" } },
        "scene": 0,
        "scenes": [{ "nodes": [], "extras": { "renderForward": "-Z" } }]
    }));
    assert!(matches!(
        resolve_forward(&parse_and_validate_glb(&conflict_glb).unwrap().root),
        Err(Asset3dError::ConflictingForward)
    ));

    let pos_x = AuthoredForward::PosX;
    assert_eq!(
        pos_x.turn_quat(),
        QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN)
    );
    assert_eq!(
        AuthoredForward::PosZ.turn_f32_words([0x3F80_0000, 0x0000_0000, 0x8000_0000]),
        [0xBF80_0000, 0x0000_0000, 0x0000_0000]
    );

    // Column-major matrix with 90-deg +Z rotation, scale (2, 3, 4), translation (0.4, 1.0, 0.2)
    let node: GlbNode = serde_json::from_value(json!({
        "matrix": [0,2,0,0, -3,0,0,0, 0,0,4,0, 0.4,1.0,2e-1,1]
    }))
    .unwrap();
    let (t, r, s) = decompose_node_matrix(node.matrix.as_ref().unwrap()).unwrap();
    assert_eq!(
        t,
        Vec3Fx::new(
            Fx::from_decimal("0.4").unwrap(),
            Fx::ONE,
            Fx::from_decimal("0.2").unwrap()
        )
    );
    assert_eq!(
        s,
        Vec3Fx::new(Fx::from_int(2), Fx::from_int(3), Fx::from_int(4))
    );
    assert_eq!(r, QuatFx::from_axis_angle(Vec3Fx::Z, Angle::QUARTER_TURN));
    assert_eq!(node_local_trs(&node).unwrap(), (t, r, s));
}
