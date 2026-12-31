//! Colliders, and what springs feel, come from the extras of a glTF file's joints, as `docs/joint-rules-format.md` has them.

use assets3d::{
    Asset3dError, BodyRules3d, ColliderRule3d, FeelRule3d, JointRules3d, ModelAsset3d,
    extract_model_sim, parse_and_validate_glb,
};
use fixed::{Fx, Vec3Fx};
use serde_json::{Value, json};

fn glb(json: &str) -> Vec<u8> {
    let mut text = json.as_bytes().to_vec();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    for word in [2, 20 + text.len() as u32, text.len() as u32, 0x4E4F_534A] {
        out.extend(word.to_le_bytes());
    }
    out.extend(text);
    out
}

/// A file whose nodes hang on each other in a row and are the joints of its skin, for a model that faces `forward`.
fn file(nodes: &Value, forward: &str) -> Vec<u8> {
    let mut nodes = nodes.as_array().unwrap().clone();
    let count = nodes.len();
    for (i, node) in nodes.iter_mut().enumerate().take(count - 1) {
        node["children"] = json!([i + 1]);
    }
    let all: Vec<usize> = (0..count).collect();
    let root = json!({
        "asset": {"version": "2.0", "extras": {"renderForward": forward}},
        "scenes": [{"nodes": [0]}],
        "nodes": nodes,
        "skins": [{"joints": all}],
    });
    glb(&root.to_string())
}

fn joint(name: &str, linterna: Value) -> Value {
    json!({"name": name, "extras": {"linterna": linterna}})
}

fn read(nodes: &Value) -> BodyRules3d {
    BodyRules3d::from_glb(&file(nodes, "-Z")).unwrap()
}

fn fx(text: &str) -> Fx {
    Fx::from_decimal(text).unwrap()
}

#[test]
fn the_coat_of_the_format_page_is_read() {
    let page = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/joint-rules-format.md"
    );
    let page = std::fs::read_to_string(page).unwrap();
    let from = page.split("```json\n").nth(2).unwrap();
    let nodes: Value = serde_json::from_str(from.split("```").next().unwrap()).unwrap();
    let rules = read(&nodes);
    let thigh = ColliderRule3d {
        joint: 0,
        from: Vec3Fx::ZERO,
        to: Vec3Fx::new(Fx::ZERO, fx("0.42"), Fx::ZERO),
        radius: fx("0.09"),
        groups: 0b10,
    };
    let coat = FeelRule3d {
        joint: 1,
        radius: fx("0.02"),
        groups: 0b10,
        wind: fx("0.8"),
    };
    assert_eq!(rules.joints.joints, 2);
    assert_eq!(rules.joints.springs.len(), 1);
    assert_eq!((rules.colliders, rules.feels), (vec![thigh], vec![coat]));
}

#[test]
fn what_is_left_out_has_the_values_of_the_page() {
    let nodes = json!([
        joint(
            "a",
            json!({"collider": [{"radius": 1}, {"radius": 2, "from": [1, 2, 3], "groups": [0, 31, 0]}]})
        ),
        joint(
            "b",
            json!({"spring": {"groups": [], "wind": 0, "radius": 0}})
        ),
        joint("c", json!({"collider": [], "spring": {"wind": 2}})),
    ]);
    let rules = read(&nodes);
    let ball = ColliderRule3d {
        joint: 0,
        from: Vec3Fx::ZERO,
        to: Vec3Fx::ZERO,
        radius: Fx::ONE,
        groups: 1,
    };
    let at = Vec3Fx::new(Fx::ONE, Fx::from_int(2), Fx::from_int(3));
    let other = ColliderRule3d {
        from: at,
        to: at,
        radius: Fx::from_int(2),
        groups: 1 | 1 << 31,
        ..ball
    };
    assert_eq!(rules.colliders, [ball, other]);
    // A spring that feels nothing leaves nothing behind.
    let windy = FeelRule3d {
        joint: 2,
        radius: Fx::ZERO,
        groups: 0,
        wind: Fx::from_int(2),
    };
    assert_eq!(rules.feels, [windy]);
    assert_eq!(rules.joints.springs.len(), 2);
    // Who asks for limits and springs alone gets them.
    let joints = JointRules3d::from_glb(&file(&nodes, "-Z")).unwrap();
    assert_eq!(joints, rules.joints);
}

#[test]
fn colliders_turn_with_a_model_that_faces_another_way() {
    let nodes = json!([joint(
        "a",
        json!({"collider": {"radius": 1, "from": [1, 2, 3], "to": [0, 0, 4]}})
    )]);
    let ends = |forward| {
        let rules = BodyRules3d::from_glb(&file(&nodes, forward)).unwrap();
        (rules.colliders[0].from, rules.colliders[0].to)
    };
    let v = |x, y, z| Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z));
    assert_eq!(ends("-Z"), (v(1, 2, 3), v(0, 0, 4)));
    assert_eq!(ends("+Z"), (v(-1, 2, -3), v(0, 0, -4)));
}

/// A file with one joint, which has a triangle and `collider`.
fn triangle(collider: &str) -> Vec<u8> {
    let mut out = glb(&format!(
        r#"{{"asset": {{"version": "2.0"}}, "scenes": [{{"nodes": [0]}}], "skins": [{{"joints": [0]}}],
        "nodes": [{{"name": "part", "mesh": 0, "extras": {{"linterna": {{"collider": {collider}}}}}}}],
        "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0}}}}]}}],
        "buffers": [{{"byteLength": 36}}], "bufferViews": [{{"buffer": 0, "byteLength": 36}}],
        "accessors": [{{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}}]}}"#
    ));
    let one = 0x3F80_0000u32;
    let places = [[0, 0, 0], [one, 0, 0], [0, one, 0]];
    out.extend(36u32.to_le_bytes());
    out.extend(0x004E_4942u32.to_le_bytes());
    out.extend(places.iter().flatten().flat_map(|w| w.to_le_bytes()));
    let len = out.len() as u32;
    out[8..12].copy_from_slice(&len.to_le_bytes());
    out
}

#[test]
fn a_word_is_still_the_shape_of_a_mesh_and_an_object_is_not() {
    // How many colliders physics gets, how many springs get, and how many parts are drawn.
    let counts = |collider: &str| {
        let bytes = triangle(collider);
        let sim = extract_model_sim(&parse_and_validate_glb(&bytes).unwrap()).unwrap();
        let springs = BodyRules3d::from_glb(&bytes).unwrap().colliders.len();
        let drawn = ModelAsset3d::from_glb_bytes(&bytes).unwrap().0;
        (sim.colliders.len(), springs, drawn.submeshes.len())
    };
    assert_eq!(counts(r#""convex""#), (1, 0, 0));
    assert_eq!(counts("null"), (0, 0, 1));
    assert_eq!(counts(r#"{"radius": 1}"#), (0, 1, 1));
    assert_eq!(counts(r#"[{"radius": 1}, {"radius": 2}]"#), (0, 2, 1));
}

#[test]
fn a_mistake_names_the_joint_and_the_field() {
    let cases = [
        (r#""collider": {}"#, "missing field `radius`"),
        (
            r#""collider": {"radius": 0}"#,
            "collider: radius is not above 0",
        ),
        (
            r#""collider": {"radius": -0.5}"#,
            "collider: radius is not above 0",
        ),
        (
            r#""collider": [{"radius": 1}, {"radius": 0}]"#,
            "collider: radius is not above 0",
        ),
        (r#""collider": {"radius": 1, "to": [0, 1]}"#, "collider: "),
        (
            r#""collider": {"radius": 1, "groups": [32]}"#,
            "groups: 32 is not from 0 to 31",
        ),
        (r#""collider": {"radius": 1, "groups": [-1]}"#, "collider: "),
        (
            r#""collider": {"radius": 1, "height": 2}"#,
            "unknown field `height`",
        ),
        (r#""collider": {"radius": 99999}"#, "radius: "),
        (r#""spring": {"radius": -1}"#, "spring: radius is below 0"),
        (
            r#""spring": {"wind": 10.5}"#,
            "spring: wind is not from 0 to 10",
        ),
        (
            r#""spring": {"wind": -1}"#,
            "spring: wind is not from 0 to 10",
        ),
        (
            r#""spring": {"groups": [40]}"#,
            "spring: groups: 40 is not from 0 to 31",
        ),
    ];
    for (rules, why) in cases {
        let bytes = glb(&format!(
            r#"{{"asset": {{"version": "2.0"}}, "scenes": [{{"nodes": [0]}}], "skins": [{{"joints": [0, 1]}}],
            "nodes": [{{"name": "a", "children": [1]}}, {{"name": "elbow", "extras": {{"linterna": {{{rules}}}}}}}]}}"#
        ));
        match BodyRules3d::from_glb(&bytes) {
            Err(Asset3dError::BadJointRule { joint, problem }) => {
                assert_eq!(joint, "elbow", "{rules}");
                assert!(problem.contains(why), "{rules}: {problem}");
            }
            other => panic!("{rules}: {other:?}"),
        }
        // The model itself does not depend on them.
        assert!(ModelAsset3d::from_glb_bytes(&bytes).is_ok());
    }
    // A collider for springs has to be on a joint, and one that is no word, object or list is no file.
    let hat = |collider: &str| {
        glb(&format!(
            r#"{{"asset": {{"version": "2.0"}}, "skins": [{{"joints": [0]}}],
            "nodes": [{{}}, {{"name": "hat", "extras": {{"linterna": {{"collider": {collider}}}}}}}]}}"#
        ))
    };
    match BodyRules3d::from_glb(&hat(r#"{"radius": 1}"#)) {
        Err(Asset3dError::BadJointRule { joint, problem }) => {
            assert_eq!(joint, "hat");
            assert!(problem.contains("first skin"), "{problem}");
        }
        other => panic!("{other:?}"),
    }
    assert!(BodyRules3d::from_glb(&hat("7")).is_err());
}
