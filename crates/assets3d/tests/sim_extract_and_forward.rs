use assets3d::{
    Asset3dError, AuthoredForward, ColliderTag3d, extract_model_sim, parse_and_validate_glb,
};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};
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

fn push_vec3(bin: &mut Vec<u8>, bits: [u32; 3]) {
    for b in bits {
        bin.extend_from_slice(&b.to_le_bytes());
    }
}

#[test]
fn rest_forward_normalization_rotates_without_mirroring_handedness() {
    // 3 vertices on front triangle at (+1, 0, +2), (+2, 0, +2), (+1, +1, +2)
    let mut bin = Vec::new();
    push_vec3(&mut bin, [0x3F80_0000, 0x0000_0000, 0x4000_0000]);
    push_vec3(&mut bin, [0x4000_0000, 0x0000_0000, 0x4000_0000]);
    push_vec3(&mut bin, [0x3F80_0000, 0x3F80_0000, 0x4000_0000]);

    let make_doc = |fwd: Option<&str>| {
        let mut root = json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [
                { "name": "skeleton_path", "children": [1, 2, 3] },
                { "name": "body", "mesh": 0 },
                {
                    "name": "hand_r",
                    "matrix": [1,0,0,0, 0,1,0,0, 0,0,1,0, 0.4,1.0,2e-1,1],
                    "extras": { "renderLandmark": "right_hand" }
                },
                { "name": "hitbox-convex", "mesh": 0 }
            ],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
            "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
            "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }]
        });
        if let Some(f) = fwd {
            root["asset"]["extras"] = json!({ "renderForward": f });
        }
        pack_glb(root, &bin)
    };

    // Default (omitted renderForward -> +Z -> rotated 180 deg around +Y to face -Z)
    let default_bytes = make_doc(None);
    let parsed_def = parse_and_validate_glb(&default_bytes).expect("default valid");
    let sim_def = extract_model_sim(&parsed_def).expect("extract default");
    assert_eq!(sim_def.authored_forward, AuthoredForward::PosZ);
    assert_eq!(sim_def.sockets.len(), 1);
    assert_eq!(sim_def.sockets[0].name, "right_hand");
    assert_eq!(
        sim_def.sockets[0].local_pos,
        Vec3Fx::new(
            Fx::from_decimal("-0.4").unwrap(),
            Fx::ONE,
            Fx::from_decimal("-0.2").unwrap()
        )
    );
    assert_eq!(sim_def.sockets[0].local_rot, QuatFx::IDENTITY);
    assert_eq!(sim_def.colliders.len(), 1);
    assert_eq!(sim_def.colliders[0].kind, ColliderTag3d::Convex);
    assert_eq!(
        sim_def.colliders[0].aabb.min,
        Vec3Fx::new(Fx::from_int(-2), Fx::ZERO, Fx::from_int(-2))
    );
    assert_eq!(
        sim_def.colliders[0].aabb.max,
        Vec3Fx::new(Fx::from_int(-1), Fx::ONE, Fx::from_int(-2))
    );

    // Explicit -Z keeps positions unchanged
    let neg_z_bytes = make_doc(Some("-Z"));
    let sim_neg_z = extract_model_sim(&parse_and_validate_glb(&neg_z_bytes).unwrap()).unwrap();
    assert_eq!(sim_neg_z.authored_forward, AuthoredForward::NegZ);
    assert_eq!(
        sim_neg_z.sockets[0].local_pos,
        Vec3Fx::new(
            Fx::from_decimal("0.4").unwrap(),
            Fx::ONE,
            Fx::from_decimal("0.2").unwrap()
        )
    );

    // Explicit +X turns +90 deg around +Y (+X -> -Z, +Z -> +X)
    let pos_x_bytes = make_doc(Some("+X"));
    let sim_pos_x = extract_model_sim(&parse_and_validate_glb(&pos_x_bytes).unwrap()).unwrap();
    assert_eq!(sim_pos_x.authored_forward, AuthoredForward::PosX);
    assert_eq!(
        sim_pos_x.sockets[0].local_pos,
        Vec3Fx::new(
            Fx::from_decimal("0.2").unwrap(),
            Fx::ONE,
            Fx::from_decimal("-0.4").unwrap()
        )
    );
    assert_eq!(
        AuthoredForward::PosX.turn_quat(),
        QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN)
    );

    // Conflicting asset vs scene renderForward fails
    let conflict = json!({
        "asset": { "version": "2.0", "extras": { "renderForward": "+Z" } },
        "scene": 0,
        "scenes": [{ "nodes": [], "extras": { "renderForward": "-Z" } }]
    });
    let conflict_bytes = pack_glb(conflict, &[]);
    assert!(matches!(
        extract_model_sim(&parse_and_validate_glb(&conflict_bytes).unwrap()),
        Err(Asset3dError::ConflictingForward)
    ));
}

#[test]
fn equipment_groups_over_64_fail_by_name() {
    let mut bin = Vec::new();
    push_vec3(&mut bin, [0, 0, 0]);
    push_vec3(&mut bin, [0x3F80_0000, 0, 0]);
    push_vec3(&mut bin, [0, 0x3F80_0000, 0]);

    let make_equip_glb = |equip_count: usize, extra_submeshes: usize| {
        let mut nodes = vec![json!({ "name": "body", "mesh": 0 })];
        let mut scene_nodes = vec![0u32];
        for i in 0..equip_count {
            let idx = nodes.len() as u32;
            scene_nodes.push(idx);
            nodes.push(json!({
                "name": format!("eq_node_{i}"),
                "mesh": 0,
                "extras": { "renderEquipment": { "id": format!("eq_{i}"), "parts": ["a"] } }
            }));
        }
        for i in 0..extra_submeshes {
            let idx = nodes.len() as u32;
            scene_nodes.push(idx);
            nodes.push(json!({
                "name": format!("extra_part_{i}"),
                "mesh": 0,
                "extras": { "renderEquipment": { "id": "eq_0", "parts": ["b"] } }
            }));
        }
        pack_glb(
            json!({
                "asset": { "version": "2.0" },
                "scene": 0,
                "scenes": [{ "nodes": scene_nodes }],
                "nodes": nodes,
                "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
                "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
                "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }]
            }),
            &bin,
        )
    };

    // 1 body (group 0) + 63 equipment groups (1..=63) = 64 groups, 80 submeshes -> succeeds
    let ok_bytes = make_equip_glb(63, 16);
    let sim = extract_model_sim(&parse_and_validate_glb(&ok_bytes).unwrap()).expect("64 groups ok");
    assert_eq!(sim.equipment_sets.len(), 63);
    assert_eq!(sim.submesh_groups.len(), 80);
    assert_eq!(sim.submesh_groups[0], 0);
    assert_eq!(sim.submesh_groups[63], 63);

    // 1 body + 64 equipment groups = 65 groups -> fails
    let bad_bytes = make_equip_glb(64, 0);
    assert!(matches!(
        extract_model_sim(&parse_and_validate_glb(&bad_bytes).unwrap()),
        Err(Asset3dError::TooManyEquipmentGroups { count: 65 })
    ));
}
