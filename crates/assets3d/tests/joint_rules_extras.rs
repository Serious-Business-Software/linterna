//! Limits and springs come from the extras of a glTF file's joints, as `docs/joint-rules-format.md` has them.

use assets3d::{
    Asset3dError, JointRules3d, LimitKind3d, LimitRule3d, ModelAsset3d, RuleFrom3d, SpringRule3d,
};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};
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

fn fx(text: &str) -> Fx {
    Fx::from_decimal(text).unwrap()
}

fn dir(x: &str, y: &str, z: &str) -> Vec3Fx {
    Vec3Fx::new(fx(x), fx(y), fx(z))
}

fn degrees(d: i32) -> Angle {
    Angle::from_degrees(d)
}

/// The nodes in the example of the format page.
fn example() -> Value {
    let page = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/joint-rules-format.md"
    );
    let page = std::fs::read_to_string(page).unwrap();
    let from = page.split("```json\n").nth(1).unwrap();
    serde_json::from_str(from.split("```").next().unwrap()).unwrap()
}

#[test]
fn the_example_of_the_format_page_is_read() {
    let rules = JointRules3d::from_glb(&file(&example(), "-Z")).unwrap();
    let cone = |center, swing, side, twist: [i32; 2]| LimitKind3d::Cone {
        axis: Vec3Fx::Y,
        center,
        swing: degrees(swing),
        side,
        twist_min: degrees(twist[0]),
        twist_max: degrees(twist[1]),
    };
    let hinge = |min, max| LimitKind3d::Hinge {
        axis: Vec3Fx::X,
        min: degrees(min),
        max: degrees(max),
    };
    let up = dir("0", "0.9", "0.436");
    let wrist = cone(Vec3Fx::Y, 66, Some((Vec3Fx::X, degrees(30))), [-10, 10]);
    let limits = [
        (RuleFrom3d::Rest, cone(up, 80, None, [-45, 60])),
        (RuleFrom3d::Straight(Vec3Fx::ZERO), hinge(0, 150)),
        (RuleFrom3d::Rest, wrist),
        (RuleFrom3d::Rest, hinge(-5, 90)),
    ];
    let limits = (0..).zip(limits);
    let limits = limits.map(|(joint, (from, kind))| LimitRule3d { joint, from, kind });
    let hand = SpringRule3d {
        joint: 2,
        tail: Vec3Fx::ZERO,
        hertz: fx("2"),
        damping: fx("0.6"),
        gravity: Fx::ZERO,
        drag: fx("0.25"),
        parent_drag: fx("0.25"),
        max_angle: degrees(20),
        max_twist: Angle::ZERO,
    };
    let finger = SpringRule3d {
        joint: 3,
        tail: dir("0", "0.03", "0"),
        hertz: fx("8.5"),
        damping: fx("0.4"),
        parent_drag: fx("0.1"),
        max_angle: degrees(25),
        ..hand
    };
    let wanted = JointRules3d {
        joints: 4,
        limits: limits.collect(),
        springs: vec![hand, finger],
    };
    assert_eq!(rules, wanted);
    rules.encode().unwrap();
}

#[test]
fn what_is_left_out_has_the_value_of_the_page() {
    let nodes = json!([
        joint(
            "a",
            json!({"spring": {}, "limit": {"kind": "cone", "axis": [2, 0, 0], "swing": 180}})
        ),
        joint("b", json!({"limit": null})),
        joint("c", json!({})),
    ]);
    let rules = JointRules3d::from_glb(&file(&nodes, "-Z")).unwrap();
    let axis = dir("2", "0", "0");
    let kind = LimitKind3d::Cone {
        axis,
        center: axis,
        swing: Angle::HALF_TURN,
        side: None,
        twist_min: Angle::HALF_TURN,
        twist_max: Angle::HALF_TURN,
    };
    let from = RuleFrom3d::Rest;
    assert_eq!(
        rules.limits,
        [LimitRule3d {
            joint: 0,
            from,
            kind
        }]
    );
    let spring = SpringRule3d {
        joint: 0,
        tail: Vec3Fx::ZERO,
        hertz: Fx::from_int(3),
        damping: Fx::ratio(1, 2),
        gravity: Fx::ZERO,
        drag: Fx::ratio(1, 4),
        parent_drag: Fx::ONE,
        max_angle: degrees(60),
        max_twist: Angle::ZERO,
    };
    assert_eq!(rules.springs, [spring]);
    // Without any there are none, whatever else the file has.
    let none = file(
        &json!([{"name": "a"}, joint("b", json!({"collider": "aabb"}))]),
        "-Z",
    );
    assert_eq!(
        JointRules3d::from_glb(&none).unwrap(),
        JointRules3d::default()
    );
    let no_skin = glb(r#"{"asset":{"version":"2.0"},"nodes":[{}]}"#);
    assert_eq!(
        JointRules3d::from_glb(&no_skin).unwrap(),
        JointRules3d::default()
    );
}

#[test]
fn rules_turn_with_a_model_that_faces_another_way() {
    let nodes = |rotation: &str| {
        let from: Value = serde_json::from_str(rotation).unwrap();
        let mut limit = json!({"kind": "hinge", "axis": [1, 2, 3], "min": -30.5, "max": 0.25});
        let straight = {
            let mut l = limit.clone();
            l["straight"] = json!([1, 2, 3]);
            l
        };
        limit["from"] = from.clone();
        let mut a = joint("a", json!({"limit": limit, "spring": {"tail": [1, 2, 3]}}));
        a["rotation"] = from;
        json!([a, joint("b", json!({"limit": straight}))])
    };
    for forward in ["+Z", "-Z", "+X", "-X"] {
        let bytes = file(&nodes("[0.6, 0, 0, 0.8]"), forward);
        let model = ModelAsset3d::from_glb_bytes(&bytes).unwrap().0;
        let rules = JointRules3d::from_glb(&bytes).unwrap();
        // A joint that counts from its own rotation counts from its rest.
        let rest = model.skins[0].joints[0].rest_rot;
        assert_eq!(
            rules.limits[0].from,
            RuleFrom3d::Rotation(rest),
            "{forward}"
        );
        let turned = model.sim.authored_forward.rotate_vec3(dir("1", "2", "3"));
        assert_eq!(rules.springs[0].tail, turned, "{forward}");
        assert_eq!(rules.limits[1].from, RuleFrom3d::Straight(turned));
        let LimitKind3d::Hinge { axis, min, max } = rules.limits[0].kind else {
            panic!("{rules:?}");
        };
        assert_eq!(axis, turned);
        // Parts of a degree, exactly to the nearest unit.
        assert_eq!(max, Angle(2_982_616));
        assert_eq!(min, Angle(0u32.wrapping_sub(363_879_174)));
    }
}

#[test]
fn a_broken_rule_names_its_joint_and_leaves_the_model_readable() {
    let hinge = |more: &str| {
        format!(r#"{{"limit": {{"kind": "hinge", "axis": [1, 0, 0], "min": 0, "max": 9{more}}}}}"#)
    };
    let cone = |more: &str| {
        format!(r#"{{"limit": {{"kind": "cone", "axis": [1, 0, 0], "swing": 9{more}}}}}"#)
    };
    let spring = |inside: &str| format!(r#"{{"spring": {{{inside}}}}}"#);
    let cases = [
        (r#"{"limit": 5}"#.to_owned(), "invalid type"),
        (
            r#"{"limit": {"axis": [1, 0, 0]}}"#.to_owned(),
            "missing field `kind`",
        ),
        (
            r#"{"limit": {"kind": "ball", "axis": [1, 0, 0]}}"#.to_owned(),
            "kind",
        ),
        (
            r#"{"limit": {"kind": "hinge", "axis": [1, 0, 0], "max": 9}}"#.to_owned(),
            "min",
        ),
        (
            r#"{"limit": {"kind": "hinge", "axis": [0, 0, 0], "min": 0, "max": 9}}"#.to_owned(),
            "length 0",
        ),
        (
            r#"{"limit": {"kind": "hinge", "axis": [1, 0, 0], "min": 9, "max": 8}}"#.to_owned(),
            "above",
        ),
        (
            r#"{"limit": {"kind": "cone", "axis": [1, 0, 0]}}"#.to_owned(),
            "swing",
        ),
        (hinge(r#", "swing": 5"#), "swing"),
        (hinge(r#", "maximum": 5"#), "unknown field `maximum`"),
        (hinge(r#", "max": 5"#), "duplicate field `max`"),
        (hinge(r#", "from": [0, 0, 0, 0.5]"#), "from"),
        (
            hinge(r#", "from": [0, 0, 0, 1], "straight": [0, 1, 0]"#),
            "straight",
        ),
        (cone(r#", "min": 5"#), "min"),
        (cone(r#", "side": [0, 1, 0]"#), "side_swing"),
        (cone(r#", "side_swing": 4"#), "side"),
        (cone(r#", "side": [1, 0, 0], "side_swing": 4"#), "side"),
        (cone(r#", "twist": [5, 4]"#), "above"),
        (cone(r#", "twist": [-181, 4]"#), "twist"),
        (cone(r#", "twist": [0, 1e40]"#), "twist"),
        (cone(r#", "center": ["a", 0, 0]"#), "number"),
        (cone(r#", "center": [40000, 0, 0]"#), "center"),
        (
            r#"{"limit": {"kind": "cone", "axis": [1, 0, 0], "swing": -1}}"#.to_owned(),
            "swing",
        ),
        (spring(r#""hertz": 0"#), "hertz"),
        (spring(r#""hertz": 1e99"#), "hertz"),
        (spring(r#""damping": 5"#), "damping"),
        (spring(r#""parent_drag": 1.5"#), "parent_drag"),
        (spring(r#""max_angle": 200"#), "max_angle"),
        (spring(r#""max_twist": -1"#), "max_twist"),
        (spring(r#""stiffness": 1"#), "unknown field `stiffness`"),
    ];
    for (rules, why) in cases {
        let bytes = glb(&format!(
            r#"{{"asset": {{"version": "2.0"}}, "scenes": [{{"nodes": [0]}}], "skins": [{{"joints": [0, 1]}}],
            "nodes": [{{"name": "a", "children": [1]}}, {{"name": "elbow", "extras": {{"linterna": {rules}}}}}]}}"#
        ));
        match JointRules3d::from_glb(&bytes) {
            Err(Asset3dError::BadJointRule { joint, problem }) => {
                assert_eq!(joint, "elbow", "{rules}");
                assert!(problem.contains(why), "{rules}: {problem}");
            }
            other => panic!("{rules}: {other:?}"),
        }
        assert_eq!(
            ModelAsset3d::from_glb_bytes(&bytes).unwrap().0.skins[0]
                .joints
                .len(),
            2
        );
    }
}

#[test]
fn a_rule_of_a_node_that_is_no_joint_is_refused() {
    let nodes = r#""nodes": [{"children": [1, 2]}, {"name": "hat", "extras": {"linterna": {"spring": {}}}}, {}]"#;
    for skins in [
        "",
        r#""skins": [{"joints": [0, 2]}],"#,
        r#""skins": [{"joints": [0]}, {"joints": [1]}],"#,
    ] {
        let bytes = glb(&format!(
            r#"{{"asset": {{"version": "2.0"}}, {skins} {nodes}}}"#
        ));
        match JointRules3d::from_glb(&bytes) {
            Err(Asset3dError::BadJointRule { joint, problem }) => {
                assert_eq!(joint, "hat");
                assert!(problem.contains("first skin"), "{problem}");
            }
            other => panic!("{skins}: {other:?}"),
        }
    }
    let unnamed =
        r#"{"asset": {"version": "2.0"}, "nodes": [{}, {"extras": {"linterna": {"limit": {}}}}]}"#;
    match JointRules3d::from_glb(&glb(unnamed)) {
        Err(Asset3dError::BadJointRule { joint, .. }) => assert_eq!(joint, "node 1"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_rotation_is_that_of_the_page() {
    let half = json!([joint(
        "a",
        json!({"limit": {
            "kind": "hinge", "axis": [0, 0, 1], "min": 0, "max": 9, "from": [0, 0, 0.5, 0.8660254]
        }})
    )]);
    let rules = JointRules3d::from_glb(&file(&half, "-Z")).unwrap();
    let RuleFrom3d::Rotation(q) = rules.limits[0].from else {
        panic!("{rules:?}");
    };
    let off = q.angle_between(QuatFx::from_axis_angle(Vec3Fx::Z, degrees(60)));
    assert!(off.to_degrees_fx() < Fx::ratio(1, 1000), "{off:?}");
}
