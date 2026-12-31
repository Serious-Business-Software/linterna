//! `cargo xtask assets` carries the colliders of a model's joints, and what its springs feel, into its pack.

use assets3d::{BodyRules3d, JOINT_RULES_TAG, JointRules3d, L3dSimBundle, L3dView};
use devtools::models3d_pack::{L3d2Profile, ModelSpec, pack_models_with_profile};
use fixed::Fx;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn glb(root: &Value) -> Vec<u8> {
    let mut text = root.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    for word in [2, 20 + text.len() as u32, text.len() as u32, 0x4E4F_534A] {
        out.extend(word.to_le_bytes());
    }
    out.extend(text);
    out
}

/// An arm whose joints are listed from the hand up, so that the packer has to turn them round.
fn arm(rules: [Value; 3]) -> Vec<u8> {
    let [upper, fore, hand] = rules.map(|r| json!({ "linterna": r }));
    glb(&json!({
        "asset": {"version": "2.0", "extras": {"renderForward": "-Z"}},
        "scenes": [{"nodes": [0]}],
        "nodes": [
            {"name": "upper", "children": [1], "extras": upper},
            {"name": "fore", "children": [2], "translation": [0, 1, 0], "extras": fore},
            {"name": "hand", "translation": [0, 1, 0], "extras": hand},
        ],
        "skins": [{"joints": [2, 1, 0]}],
    }))
}

fn pack(bytes: &[u8]) -> Result<Vec<u8>, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("linterna_body_rules_{}_{next}", std::process::id());
    let dir: PathBuf = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("arm.glb"), bytes).unwrap();
    let models = BTreeMap::from([("arm".to_owned(), ModelSpec::Path("arm.glb".into()))]);
    let packed = pack_models_with_profile(&dir, &models, L3d2Profile::Portable);
    std::fs::remove_dir_all(&dir).unwrap();
    let packed = packed.map_err(|e| format!("{e:#}"))?;
    Ok(packed.into_iter().next().unwrap().l3d)
}

fn rules() -> [Value; 3] {
    [
        json!({"collider": [{"radius": 3}, {"radius": 1, "to": [0, 1, 0]}, {"radius": 2}]}),
        json!({"spring": {"hertz": 5}, "collider": {"radius": 4, "groups": [2]}}),
        json!({"spring": {"hertz": 7, "radius": 0.5, "groups": [0, 2], "wind": 1.5}}),
    ]
}

fn fingerprint(bytes: &[u8]) -> [u8; 32] {
    L3dSimBundle::decode(bytes).unwrap().sim_fingerprint
}

#[test]
fn colliders_and_feels_follow_their_joints_into_the_pack() {
    let bytes = pack(&arm(rules())).unwrap();
    let sim = L3dSimBundle::decode(&bytes).unwrap();
    let packed = BodyRules3d::decode(&bytes).unwrap();
    let joints = &sim.skins[0].joints;
    let name = |joint: u16| joints[usize::from(joint)].name.as_str();
    // Those of one joint stay in the order of the file.
    let colliders: Vec<_> = packed
        .colliders
        .iter()
        .map(|c| (name(c.joint), c.radius.0 >> 16, c.groups))
        .collect();
    let upper = |radius| ("upper", radius, 1);
    assert_eq!(
        colliders,
        [upper(3), upper(1), upper(2), ("fore", 4, 0b100)]
    );
    assert_eq!(packed.feels.len(), 1);
    let feel = packed.feels[0];
    assert_eq!((name(feel.joint), feel.groups), ("hand", 0b101));
    let half = Fx::ratio(1, 2);
    assert_eq!((feel.radius, feel.wind), (half, Fx::ONE + half));
    assert_eq!(packed.joints.springs.len(), 2);
    assert_eq!(JointRules3d::decode(&bytes).unwrap(), packed.joints);
}

#[test]
fn a_collider_makes_another_model_and_none_leaves_the_rules_as_they_were() {
    let with = pack(&arm(rules())).unwrap();
    assert_eq!(pack(&arm(rules())).unwrap(), with);
    let mut other = rules();
    other[1]["collider"]["radius"] = json!(4.5);
    assert_ne!(fingerprint(&pack(&arm(other)).unwrap()), fingerprint(&with));
    let springs = |feel: Value| [json!({}), json!({}), json!({ "spring": feel })];
    let plain = pack(&arm(springs(json!({"hertz": 7})))).unwrap();
    let nothing = json!({"hertz": 7, "radius": 0, "groups": [], "wind": 0});
    let nothing = pack(&arm(springs(nothing))).unwrap();
    // All but the number that stands for the source file.
    let [a, b] = [&plain, &nothing].map(|bytes| {
        let rules = L3dView::parse(bytes).unwrap().chunk_bytes(JOINT_RULES_TAG);
        (
            L3dSimBundle::decode(bytes).unwrap(),
            rules.unwrap().to_vec(),
        )
    });
    assert_eq!(a, b);
    assert_eq!(a.1[0], 1);
    // A physics shape is not one for springs.
    let mut word = springs(json!({"hertz": 7}));
    word[0] = json!({"collider": "box"});
    assert_eq!(
        BodyRules3d::decode(&pack(&arm(word)).unwrap())
            .unwrap()
            .colliders,
        []
    );
}

#[test]
fn a_broken_collider_stops_the_pack_and_names_the_model_and_the_joint() {
    let mut broken = rules();
    broken[0]["collider"][2]["radius"] = json!(0);
    let why = pack(&arm(broken)).unwrap_err();
    for part in ["model arm", "\"upper\"", "radius is not above 0"] {
        assert!(why.contains(part), "{why}");
    }
}
