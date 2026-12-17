//! The DragonBones reader's bones and slots (skeletal animation contract, rules 3 and 31; test 28's setup cases):
//! y-down positions and clockwise skews of a hand-written 5.5 export become Linterna's y-up, counterclockwise parts
//! exactly; the inherit flags map onto inherit modes; slot colour multipliers become bytes; and every unsupported
//! bone or slot feature is refused by name, together, or dropped with a warning when ignored.

use devtools::skel_import::dragonbones::import;
use serde_json::{Value, json};
use skel::{Inherit, SkeletonData};

const SETUP: &str = include_str!("data/dragonbones/setup_ske.json");

/// Every image is 20 by 10 pixels, except `parts/body`, which is 16 by 40.
fn size(path: &str) -> Option<(u32, u32)> {
    Some(if path == "parts/body" {
        (16, 40)
    } else {
        (20, 10)
    })
}

fn read(text: &str) -> SkeletonData {
    let imported = import(text, "hero", "0.5", &[], &size).expect("imports");
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

const ONE: i32 = 65536;

#[test]
fn y_down_parts_become_y_up_parts() {
    let data = read(SETUP);
    assert_eq!(data.source.as_deref(), Some("dragonbones 5.5"));
    let bone = |name: &str| data.bones[data.bone(name).expect(name).index()].clone();
    // y is negated and scaled: -50 * 0.5 down is 25 up; skY -90 (counterclockwise on a y-down screen) is +90.
    let hip = bone("hip");
    assert_eq!(
        (
            hip.setup.y.raw(),
            hip.setup.rotation.raw(),
            hip.length.raw()
        ),
        (25 * ONE, 90 * ONE, 10 * ONE)
    );
    // rotation = -skY, shear_y = skY - skX, shear_x = 0; factors are not scaled.
    let s = bone("torso").setup;
    assert_eq!(
        (
            s.x.raw(),
            s.rotation.raw(),
            s.shear_x.raw(),
            s.shear_y.raw(),
            s.scale_x.raw(),
            s.scale_y.raw()
        ),
        (
            ONE * 5 / 8,
            -5 * ONE / 2,
            0,
            -10 * ONE,
            3 * ONE / 2,
            3 * ONE / 4
        )
    );
    assert_eq!(bone("torso").length.raw(), 61 * ONE / 4);
    assert_eq!(bone("head").setup.y.raw(), ONE / 4);
    assert_eq!(bone("foot_target").setup.y.raw(), 2 * ONE);
    let inherits: Vec<Inherit> = ["head", "hat", "badge", "shin"]
        .iter()
        .map(|b| bone(b).inherit)
        .collect();
    assert_eq!(
        inherits,
        [
            Inherit::NoRotation,
            Inherit::NoScale,
            Inherit::OnlyTranslation,
            Inherit::Normal
        ]
    );
}

#[test]
fn slot_colour_multipliers_become_bytes() {
    let data = read(SETUP);
    let slot = |name: &str| {
        data.slots
            .iter()
            .find(|s| s.name == name)
            .expect(name)
            .clone()
    };
    // Multipliers in percent become bytes, rounded half up: 50% is 127.5, so 128; absent is 100%.
    let body = slot("body").color;
    assert_eq!((body.r, body.g, body.b, body.a), (128, 255, 0, 204));
    let leg = slot("leg").color;
    assert_eq!((leg.r, leg.g, leg.b, leg.a), (255, 255, 255, 255));
    assert_eq!(
        slot("leg").bone,
        data.bone("thigh").expect("thigh").index() as u16
    );
}

fn with(edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(SETUP).expect("json");
    edit(&mut v);
    v.to_string()
}

const FEATURES: [&str; 4] = [
    "inheritReflection false",
    "inheritTranslation false",
    "blend modes",
    "colour offsets",
];

#[test]
fn unsupported_bone_and_slot_features_are_refused_together_or_ignored() {
    let text = with(|v| {
        let arm = &mut v["armature"][0];
        arm["bone"][1]["inheritReflection"] = json!(false);
        arm["bone"][2]["inheritTranslation"] = json!("false");
        arm["slot"][0]["blendMode"] = json!("add");
        arm["slot"][1]["color"]["rO"] = json!(10);
    });
    let err = import(&text, "hero", "0.5", &[], &size)
        .expect_err("refused")
        .to_string();
    for feature in FEATURES {
        assert!(
            err.contains(&format!("unsupported: {feature} (")),
            "{feature}: {err}"
        );
    }
    let ignore: Vec<String> = FEATURES.map(String::from).to_vec();
    let imported = import(&text, "hero", "0.5", &ignore, &size).expect("ignored");
    assert_eq!(imported.warnings.len(), 4, "{:?}", imported.warnings);
    // A normal blend mode and zero offsets are not features.
    let plain = with(|v| {
        v["armature"][0]["slot"][0]["blendMode"] = json!("normal");
        v["armature"][0]["slot"][1]["color"]["aO"] = json!(0.0);
    });
    read(&plain);
}

#[test]
fn malformed_exports_are_errors_that_say_why() {
    let cases: Vec<(String, &str)> = vec![
        (with(|v| v["version"] = json!("4.5")), "only 5.5"),
        (
            with(|v| v["textures"] = json!([])),
            "unknown key \"textures\"",
        ),
        (
            with(|v| v["armature"][0]["type"] = json!("MovieClip")),
            "MovieClip",
        ),
        (
            with(|v| v["armature"][0]["bone"][1]["parent"] = json!("nobody")),
            "unknown bone \"nobody\"",
        ),
        (
            with(|v| v["armature"][0]["slot"][1]["color"]["rM"] = json!(101)),
            "0 to 100",
        ),
        (
            with(|v| v["armature"][0]["slot"][1]["displayIndex"] = json!(-2)),
            "display index -2",
        ),
        (
            with(|v| v["armature"][0]["bone"][3]["inheritScale"] = json!("no")),
            "not true or false",
        ),
        (
            with(|v| v["armature"][0]["bone"][2]["transform"]["skY"] = json!(1e12)),
            "out of range",
        ),
    ];
    for (text, why) in &cases {
        let err = import(text, "hero", "0.5", &[], &size)
            .expect_err(why)
            .to_string();
        assert!(err.contains(why), "{why}: {err}");
    }
    let two = with(|_| {}).replacen(
        "\"armature\":[",
        "\"armature\":[{\"type\":\"Armature\",\"name\":\"other\"},",
        1,
    );
    read(&two);
    let err = import(&two, "villain", "0.5", &[], &size)
        .expect_err("no armature named villain")
        .to_string();
    assert!(
        err.contains("\"hero\"") && err.contains("\"other\""),
        "{err}"
    );
}
