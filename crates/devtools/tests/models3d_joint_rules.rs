//! `cargo xtask assets` carries the limits and springs of a model's joints into its pack.

use assets3d::{
    JOINT_RULES_TAG, JointRules3d, L3dSimBundle, L3dView, LimitKind3d, LimitRule3d, RuleFrom3d,
};
use devtools::models3d_pack::{L3d2Profile, ModelSpec, pack_models_with_profile};
use fixed::{Angle, Fx, Vec3Fx};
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

fn pack(bytes: &[u8], profile: L3d2Profile) -> Result<Vec<u8>, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("linterna_joint_rules_{}_{next}", std::process::id());
    let dir: PathBuf = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("arm.glb"), bytes).unwrap();
    let models = BTreeMap::from([("arm".to_owned(), ModelSpec::Path("arm.glb".into()))]);
    let packed = pack_models_with_profile(&dir, &models, profile);
    std::fs::remove_dir_all(&dir).unwrap();
    let packed = packed.map_err(|e| format!("{e:#}"))?;
    Ok(packed.into_iter().next().unwrap().l3d)
}

fn rules() -> [Value; 3] {
    [
        json!({"spring": {"hertz": 5}}),
        json!({"limit": {"kind": "hinge", "axis": [1, 0, 0], "min": 0, "max": 150, "straight": [0, 0, 0]}}),
        json!({"limit": {"kind": "cone", "axis": [0, 1, 0], "swing": 40}, "spring": {"hertz": 7}}),
    ]
}

#[test]
fn rules_follow_their_joints_into_the_pack() {
    let bytes = pack(&arm(rules()), L3d2Profile::Portable).unwrap();
    let sim = L3dSimBundle::decode(&bytes).unwrap();
    let packed = JointRules3d::decode(&bytes).unwrap();
    let joints = &sim.skins[0].joints;
    assert_eq!(packed.joints, 3);
    let name = |joint: u16| joints[usize::from(joint)].name.as_str();
    let limits: Vec<_> = packed.limits.iter().map(|l| name(l.joint)).collect();
    assert_eq!(limits, ["fore", "hand"]);
    let springs = packed.springs.iter();
    let springs: Vec<_> = springs.map(|s| (name(s.joint), s.hertz)).collect();
    assert_eq!(
        springs,
        [("upper", Fx::from_int(5)), ("hand", Fx::from_int(7))]
    );
    let elbow = LimitRule3d {
        joint: 1,
        from: RuleFrom3d::Straight(Vec3Fx::ZERO),
        kind: LimitKind3d::Hinge {
            axis: Vec3Fx::X,
            min: Angle::ZERO,
            max: Angle::from_degrees(150),
        },
    };
    assert_eq!(packed.limits[0], elbow);
}

#[test]
fn only_the_rules_and_the_fingerprint_are_new() {
    let none = [json!({}), json!({}), json!({})];
    let plain = pack(&arm(none), L3d2Profile::Portable).unwrap();
    let with = pack(&arm(rules()), L3d2Profile::Portable).unwrap();
    let [plain_view, with_view] = [&plain, &with].map(|b| L3dView::parse(b).unwrap());
    assert!(plain_view.chunk_entry(JOINT_RULES_TAG).is_none());
    assert!(with_view.chunk_entry(JOINT_RULES_TAG).is_some());
    let [mut a, b] = [&plain, &with].map(|b| L3dSimBundle::decode(b).unwrap());
    assert_ne!(a.sim_fingerprint, b.sim_fingerprint);
    assert_eq!(b.sim_fingerprint, with_view.header().sim_fingerprint);
    a.sim_fingerprint = b.sim_fingerprint;
    assert_eq!(a, b);
    // One number of one rule is another model, and the same rules are the same one.
    let mut other = rules();
    other[0]["spring"]["hertz"] = json!(6);
    let other = pack(&arm(other), L3d2Profile::Portable).unwrap();
    let other = L3dSimBundle::decode(&other).unwrap().sim_fingerprint;
    assert_ne!(other, b.sim_fingerprint);
    let phone = pack(&arm(rules()), L3d2Profile::MobileEtc2).unwrap();
    let phone = L3dSimBundle::decode(&phone).unwrap().sim_fingerprint;
    assert_eq!(phone, b.sim_fingerprint);
    assert_eq!(pack(&arm(rules()), L3d2Profile::Portable).unwrap(), with);
}

#[test]
fn a_broken_rule_stops_the_pack_and_names_the_model_and_the_joint() {
    let mut broken = rules();
    broken[1]["limit"]["max"] = json!(200);
    let why = pack(&arm(broken), L3d2Profile::Portable).unwrap_err();
    for part in [
        "model arm",
        "\"fore\"",
        "max is not from -180 to 180 degrees",
    ] {
        assert!(why.contains(part), "{why}");
    }
}
