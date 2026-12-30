//! A file can have a skin of up to 65,536 joints, and one that claims more is refused before any room is made for them.

use assets3d::{
    Asset3dError, AuthoredForward, JointAsset3d, L3dSimBundle, MAX_SKIN_JOINTS, ModelAsset3d,
    ModelSimData, SkinBindAsset3d, decode_sim0, encode_sim0,
};
use fixed::{Aabb3, Affine3, QuatFx, Vec3Fx};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Found again in the bytes of a file: the number of joints stands behind it and a matrix.
const NAME: &str = "the skin of the test";

fn skin(joints: usize) -> SkinBindAsset3d {
    let joint = |i: usize| JointAsset3d {
        name: String::new(),
        parent: i.checked_sub(1).map(|p| p as u16),
        rest_pos: Vec3Fx::Y,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkinBindAsset3d {
        name: NAME.into(),
        joints: (0..joints).map(joint).collect(),
        root_transform: Affine3::IDENTITY,
    }
}

fn sim() -> ModelSimData {
    ModelSimData {
        authored_forward: AuthoredForward::NegZ,
        bounds: Aabb3::default(),
        sockets: Vec::new(),
        equipment_sets: Vec::new(),
        submesh_groups: Vec::new(),
        colliders: Vec::new(),
    }
}

fn bundle(joints: usize) -> L3dSimBundle {
    L3dSimBundle {
        sim_fingerprint: [3; 32],
        sim: sim(),
        skins: vec![skin(joints)],
        clips: Vec::new(),
        morph_count: 0,
        default_morph_weights: Vec::new(),
    }
}

fn model(joints: usize) -> ModelAsset3d {
    ModelAsset3d {
        fingerprint: [3; 32],
        sim: sim(),
        submeshes: Vec::new(),
        materials: Vec::new(),
        textures: Vec::new(),
        skins: vec![skin(joints)],
        clips: Vec::new(),
    }
}

/// Makes the file say that its skin has this many joints.
fn claim(bytes: &mut [u8], joints: u32) {
    let name = bytes.windows(NAME.len()).position(|w| w == NAME.as_bytes());
    let at = name.unwrap() + NAME.len() + 48;
    bytes[at..at + 4].copy_from_slice(&joints.to_le_bytes());
}

#[test]
fn a_skin_of_65536_joints_is_read_back_as_it_was() {
    assert_eq!(MAX_SKIN_JOINTS, 65_536);
    let most = bundle(MAX_SKIN_JOINTS);
    let read = decode_sim0(&encode_sim0(&most)).unwrap();
    assert_eq!(read.skins[0].joints.len(), 65_536);
    assert!(read == most);
    let most = model(MAX_SKIN_JOINTS);
    assert!(ModelAsset3d::decode_l3d(&most.encode_l3d()).unwrap() == most);
}

#[test]
fn a_file_with_one_joint_too_many_is_refused() {
    let found = decode_sim0(&encode_sim0(&bundle(MAX_SKIN_JOINTS + 1)));
    let count = MAX_SKIN_JOINTS + 1;
    assert!(matches!(found, Err(Asset3dError::TooManyJoints { count: c }) if c == count));
    let found = ModelAsset3d::decode_l3d(&model(count).encode_l3d());
    assert!(matches!(found, Err(Asset3dError::TooManyJoints { count: c }) if c == count));
}

#[test]
fn a_huge_claim_in_a_tiny_file_is_refused_by_what_it_claims() {
    for joints in [65_537, 1 << 24, u32::MAX] {
        let mut raw = encode_sim0(&bundle(2));
        claim(&mut raw, joints);
        let text = decode_sim0(&raw).unwrap_err().to_string();
        assert_eq!(
            text,
            format!("a skin has {joints} joints, and a file can have at most 65536 in one")
        );

        let mut raw = model(2).encode_l3d();
        claim(&mut raw, joints);
        let body = raw.len() - 32;
        let sum = Sha256::digest(&raw[..body]);
        raw[body..].copy_from_slice(&sum);
        let found = ModelAsset3d::decode_l3d(&raw).unwrap_err().to_string();
        assert_eq!(found, text);
    }
    // Within the cap, a claim of more than there is stays the error that it was.
    let mut raw = encode_sim0(&bundle(2));
    claim(&mut raw, 65_536);
    let found = decode_sim0(&raw);
    assert!(matches!(found, Err(Asset3dError::InvalidL3d("count"))));
}

fn glb(root: &Value) -> Vec<u8> {
    let mut text = serde_json::to_vec(root).unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let words = [
        0x4654_6C67,
        2,
        20 + text.len() as u32,
        text.len() as u32,
        0x4E4F_534A,
    ];
    let mut out: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    out.extend(text);
    out
}

/// A source file with one row of joints, each a child of the one before.
fn chain(joints: usize) -> Vec<u8> {
    let node = |i: usize| match i + 1 < joints {
        true => json!({ "translation": [0, 0.25, 0], "children": [i + 1] }),
        false => json!({ "translation": [0, 0.25, 0] }),
    };
    glb(&json!({
        "asset": { "version": "2.0" },
        "nodes": (0..joints).map(node).collect::<Vec<_>>(),
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "skins": [{ "joints": (0..joints).collect::<Vec<_>>() }],
    }))
}

#[test]
fn a_source_file_can_have_as_many_joints_in_a_row_and_no_more() {
    let (model, _) = ModelAsset3d::from_glb_bytes(&chain(MAX_SKIN_JOINTS)).unwrap();
    let joints = &model.skins[0].joints;
    assert_eq!(joints.len(), 65_536);
    assert_eq!(joints[0].parent, None);
    assert_eq!(joints[65_535].parent, Some(65_534));

    let found = ModelAsset3d::from_glb_bytes(&chain(MAX_SKIN_JOINTS + 1));
    let Err(Asset3dError::TooManyJoints { count }) = found else {
        panic!("not refused by its joints");
    };
    assert_eq!(count, 65_537);
}

#[test]
fn a_ring_of_nodes_is_still_found() {
    let ring = glb(&json!({
        "asset": { "version": "2.0" },
        "nodes": [{ "children": [1] }, { "children": [3, 2] }, { "children": [1] }, {}],
    }));
    let found = ModelAsset3d::from_glb_bytes(&ring);
    assert!(matches!(found, Err(Asset3dError::NodeCycle)));
    // Two ways to one node are no ring.
    let two_ways = glb(&json!({
        "asset": { "version": "2.0" },
        "nodes": [{ "children": [1, 2] }, { "children": [2] }, {}],
    }));
    assert!(ModelAsset3d::from_glb_bytes(&two_ways).is_ok());
}
