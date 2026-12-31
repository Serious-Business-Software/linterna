//! One row of cloth comes from the extras of a glTF file's joints, as the cloth contract has them (CLO-29).

use assets3d::{
    Asset3dError, BodyRules3d, ClothFeelRule3d, ClothRowRule3d, ClothRules3d, ClothSheetRule3d,
};
use fixed::{Angle, Fx, Vec3Fx};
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

/// A row of three joints under a root, `a`, `b` and `c`, whose nodes have these cloths, in a model that faces `forward`. The
/// joints of the skin are listed from the end up: `c` is 0, `b` 1, `a` 2 and the root 3.
fn file(cloth: [&str; 3], forward: &str) -> Vec<u8> {
    let node = |name: &str, child: &str, cloth: &str| {
        format!(
            r#"{{"name": "{name}", {child} "translation": [0, -1, 0], "extras": {{"linterna": {{"cloth": {cloth}}}}}}}"#
        )
    };
    let [a, b, c] = cloth;
    let nodes = [
        node("a", r#""children": [1],"#, a),
        node("b", r#""children": [2],"#, b),
        node("c", "", c),
    ];
    glb(&format!(
        r#"{{"asset": {{"version": "2.0", "extras": {{"renderForward": "{forward}"}}}}, "scenes": [{{"nodes": [3]}}],
        "skins": [{{"joints": [2, 1, 0, 3]}}],
        "nodes": [{}, {{"name": "root", "children": [0]}}, {{"name": "lamp"}}]}}"#,
        nodes.join(",")
    ))
}

const REST: &str = r#"{"sheet": "s", "row": 0}"#;

fn first(settings: &Value) -> String {
    json!({"sheet": "s", "row": 0, "out": [0, 0, 2], "settings": settings}).to_string()
}

fn read(cloth: [&str; 3]) -> ClothRules3d {
    ClothRules3d::from_glb(&file(cloth, "-Z")).unwrap()
}

fn feel(settings: &Value) -> ClothFeelRule3d {
    read([&first(settings), REST, REST]).sheets[0].feel
}

fn fx(text: &str) -> Fx {
    Fx::from_decimal(text).unwrap()
}

#[test]
fn every_field_is_read() {
    let settings = json!({
        "closed": false, "radius": 0.03, "back": [0.07, 0.09], "hertz": [3, 1.5], "damping": 4, "gravity": -5.5,
        "drag": 0.3, "wind": 2, "groups": [1, 31, 1], "bend": 45, "swing": 180, "fold": 0.25, "give": 1.5, "shear": 2,
    });
    let tail = r#"{"sheet": "s", "row": 0, "tail": [0.5, -2, 1]}"#;
    let rules = read([&first(&settings), REST, tail]);
    let feel = ClothFeelRule3d {
        hertz: [Fx::from_int(3), fx("1.5")],
        damping: Fx::from_int(4),
        gravity: fx("-5.5"),
        drag: fx("0.3"),
        wind: Fx::from_int(2),
        radius: fx("0.03"),
        groups: 1 << 31 | 0b10,
        back: [fx("0.07"), fx("0.09")],
        bend: Angle::from_degrees(45),
        swing: Angle::HALF_TURN,
        fold: fx("0.25"),
        give: fx("1.5"),
        shear: Fx::from_int(2),
    };
    let row = ClothRowRule3d {
        first: 2,
        last: 0,
        tail: Vec3Fx::new(fx("0.5"), Fx::from_int(-2), Fx::ONE),
        out: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(2)),
    };
    let sheet = ClothSheetRule3d {
        rows: vec![row],
        closed: false,
        feel,
    };
    let sheets = vec![sheet];
    assert_eq!(rules, ClothRules3d { joints: 4, sheets });
}

#[test]
fn what_is_left_out_is_that_of_a_cloak() {
    let short = json!({"radius": 0.5, "back": [0, 1]});
    let cloak = ClothFeelRule3d {
        hertz: [Fx::ratio(9, 10), Fx::ratio(2, 5)],
        damping: Fx::ratio(5, 2),
        gravity: Fx::ratio(49, 5),
        drag: Fx::ratio(4, 5),
        wind: Fx::ONE,
        radius: Fx::ratio(1, 2),
        groups: 0,
        back: [Fx::ZERO, Fx::ONE],
        bend: Angle::from_degrees(25),
        swing: Angle::from_degrees(90),
        fold: Fx::ratio(1, 2),
        give: Fx::ratio(21, 20),
        shear: Fx::ratio(11, 10),
    };
    assert_eq!(feel(&short), cloak);
    let rules = read([&first(&short), REST, REST]);
    assert!(!rules.sheets[0].closed);
    // The end of the last bone is left to the skeleton.
    assert_eq!(rules.sheets[0].rows[0].tail, Vec3Fx::ZERO);
}

#[test]
fn a_file_without_cloth_has_none() {
    assert!(read(["null", "null", "null"]).is_empty());
    assert!(ClothRules3d::from_glb(&glb("{}")).unwrap().is_empty());
    // And cloth is no limit, spring or collider.
    let cloth = file(
        [&first(&json!({"radius": 0, "back": [0, 0]})), REST, REST],
        "-Z",
    );
    assert!(BodyRules3d::from_glb(&cloth).unwrap().is_empty());
}

#[test]
fn directions_turn_with_a_model_that_faces_another_way() {
    let top =
        r#"{"sheet": "s", "row": 0, "out": [1, 2, 3], "settings": {"radius": 0, "back": [0, 0]}}"#;
    let end = r#"{"sheet": "s", "row": 0, "tail": [4, 5, 6]}"#;
    let v = |x, y, z| Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z));
    for (forward, out, tail) in [
        ("-Z", v(1, 2, 3), v(4, 5, 6)),
        ("+Z", v(-1, 2, -3), v(-4, 5, -6)),
        ("+X", v(3, 2, -1), v(6, 5, -4)),
        ("-X", v(-3, 2, 1), v(-6, 5, 4)),
    ] {
        let rules = ClothRules3d::from_glb(&file([top, REST, end], forward)).unwrap();
        let row = rules.sheets[0].rows[0];
        assert_eq!((row.out, row.tail), (out, tail), "{forward}");
    }
}

/// The node that the error names, and what it says.
fn mistake(bytes: &[u8]) -> (String, String) {
    match ClothRules3d::from_glb(bytes) {
        Err(Asset3dError::BadJointRule { joint, problem }) => (joint, problem),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_mistake_names_the_joint_and_the_field() {
    let good = first(&json!({"radius": 0, "back": [0, 0]}));
    let out = r#"{"sheet": "s", "row": 0, "out": [0, 0, 1]}"#;
    let tail = r#"{"sheet": "s", "row": 0, "tail": [0, 0, 1]}"#;
    let tail_first = r#"{"sheet": "s", "row": 0, "out": [0, 0, 1], "tail": [0, 1, 0], "settings": {"radius": 0, "back": [0, 0]}}"#;
    let settings = r#"{"sheet": "s", "row": 0, "settings": {"radius": 0, "back": [0, 0]}}"#;
    let flat = r#"{"sheet": "s", "row": 0, "out": [0, 0, 0.000001], "settings": {"radius": 0, "back": [0, 0]}}"#;
    for (cloth, joint, problem) in [
        ([settings, REST, REST], "a", "needs out"),
        (
            [&good, out, REST],
            "b",
            "only the first joint of a row has out",
        ),
        (
            [&good, tail, REST],
            "b",
            "only the last joint of a row has a tail",
        ),
        (
            [tail_first, REST, REST],
            "a",
            "only the last joint of a row has a tail",
        ),
        ([out, REST, REST], "a", "needs settings"),
        (
            [&good, REST, settings],
            "c",
            "only the first joint of row 0 has settings",
        ),
        ([flat, REST, REST], "a", "out has no length"),
        ([&good, r#"{"row": 0}"#, REST], "b", "missing field `sheet`"),
        (
            [&good, r#"{"sheet": "s"}"#, REST],
            "b",
            "missing field `row`",
        ),
        (
            [&good, r#"{"sheet": "s", "row": -1}"#, REST],
            "b",
            "invalid value: integer `-1`",
        ),
        ([&good, r#"{"sheet": "s", "row": 0.5}"#, REST], "b", "0.5"),
        ([&good, r#"{"sheet": 1, "row": 0}"#, REST], "b", "string"),
        (
            [&good, r#"{"sheet": "s", "row": 0, "pin": 1}"#, REST],
            "b",
            "unknown field `pin`",
        ),
        (
            [&good, r#"{"sheet": "s", "row": 0, "tail": [0, 1]}"#, REST],
            "b",
            "length",
        ),
        ([&good, "[]", REST], "b", ""),
        ([&good, "7", REST], "b", ""),
    ] {
        let (named, said) = mistake(&file(cloth, "-Z"));
        assert_eq!(named, joint, "{said}");
        assert!(said.starts_with("cloth: "), "{said}");
        assert!(said.contains(problem), "{said}");
    }
}

#[test]
fn a_mistake_in_the_settings_names_the_field() {
    let good = json!({"radius": 0, "back": [0, 0]});
    for (field, value, problem) in [
        ("radius", json!(null), "expected JSON number"),
        ("radius", json!(-0.1), "radius is not from 0 to 4"),
        ("radius", json!(4.1), "radius is not from 0 to 4"),
        ("radius", json!(99999), "radius: "),
        ("back", json!([0, 33]), "back is not from 0 to 32"),
        ("back", json!([0]), "length"),
        ("hertz", json!([21, 1]), "hertz is not from 0 to 20"),
        ("hertz", json!(2), "invalid type"),
        ("damping", json!(61), "damping is not from 0 to 60"),
        ("gravity", json!(201), "gravity is not from -200 to 200"),
        ("drag", json!(1.1), "drag is not from 0 to 1"),
        ("wind", json!(-1), "wind is not from 0 to 10"),
        ("groups", json!([32]), "groups: 32 is not from 0 to 31"),
        ("bend", json!(181), "bend is not from 0 to 180 degrees"),
        ("swing", json!(-1), "swing is not from 0 to 180 degrees"),
        ("fold", json!(1.1), "fold is not from 0 to 1"),
        ("give", json!(0.9), "give is not from 1 to 4"),
        ("shear", json!(4.1), "shear is not from 1 to 4"),
        ("closed", json!(1), "expected a boolean"),
        ("skip", json!(true), "unknown field `skip`"),
    ] {
        let mut bad = good.clone();
        bad[field] = value;
        let (named, said) = mistake(&file([&first(&bad), REST, REST], "-Z"));
        assert_eq!(named, "a");
        assert!(said.starts_with("cloth: settings: "), "{said}");
        assert!(said.contains(problem), "{field}: {said}");
    }
    // The two lengths have no value that is right for every size.
    for field in ["radius", "back"] {
        let mut bad = good.clone();
        bad.as_object_mut().unwrap().remove(field);
        let (_, said) = mistake(&file([&first(&bad), REST, REST], "-Z"));
        assert!(said.contains(&format!("missing field `{field}`")), "{said}");
    }
}

#[test]
fn a_node_that_is_no_joint_of_the_first_skin_has_no_cloth() {
    let text = json!({
        "asset": {"version": "2.0"}, "scenes": [{"nodes": [0, 1]}],
        "nodes": [{"name": "hip"}, {"extras": {"linterna": {"cloth": {"sheet": "s", "row": 0}}}}],
        "skins": [{"joints": [0]}, {"joints": [1]}],
    });
    let (named, said) = mistake(&glb(&text.to_string()));
    assert_eq!(named, "node 1");
    assert!(said.contains("is not a joint of the file's first skin"));
}
