//! The DragonBones reader's skins, image displays and IK (skeletal animation contract, rules 3, 9, 17 and 31; test
//! 27's DragonBones setup half and test 28's setup cases): the hand-written 5.5 export imports to its committed
//! `.skel.json` byte for byte; display indices become attachment names through the default skin; images take their
//! size from the caller; an IK chain of 1 solves the parent too and its bend flips with the y axis; and every
//! unsupported display or IK feature is refused by name, together, or dropped with a warning when ignored.

use devtools::skel_import::dragonbones::import;
use serde_json::{Value, json};
use skel::{Attachment, SkeletonData};

const SETUP: &str = include_str!("data/dragonbones/setup_ske.json");
const SETUP_SKEL: &str = include_str!("data/dragonbones/setup.skel.json");
const ONE: i32 = 65536;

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

#[test]
fn the_setup_export_imports_to_its_skel_json() {
    let imported = import(SETUP, "hero", "0.5", &[], &size).expect("imports");
    assert_eq!(imported.json, SETUP_SKEL.trim_end());
}

#[test]
fn display_indices_become_names_through_the_default_skin() {
    let data = read(SETUP);
    let slot = |name: &str| {
        data.slots
            .iter()
            .find(|s| s.name == name)
            .expect(name)
            .clone()
    };
    assert_eq!(slot("head").attachment.as_deref(), Some("head_hurt"));
    assert_eq!(slot("hat").attachment, None);
    assert_eq!(slot("leg").attachment.as_deref(), Some("leg"));
    // A non-default skin's display at index i is keyed by the default skin's name at index i.
    let red = data.skins.iter().find(|s| s.name == "red").expect("red");
    let head = data
        .slots
        .iter()
        .position(|s| s.name == "head")
        .expect("head") as u16;
    let keys: Vec<&str> = red.attachments.keys().map(|(_, k)| k.as_str()).collect();
    assert_eq!(keys, ["head", "head_hurt"]);
    let Some(Attachment::Region {
        sprite,
        half,
        local,
        ..
    }) = red.attachments.get(&(head, "head_hurt".to_string()))
    else {
        panic!("no red head_hurt");
    };
    assert_eq!(sprite.name, "head_red_hurt");
    assert_eq!((half.x.raw(), half.y.raw()), (5 * ONE, 5 * ONE / 2));
    assert_eq!((local.x.raw(), local.y.raw()), (3 * ONE, -ONE / 2));
    let default = &data.skins[0];
    assert_eq!(default.name, "default");
    let body = data
        .slots
        .iter()
        .position(|s| s.name == "body")
        .expect("body") as u16;
    let Some(Attachment::Region {
        sprite,
        half,
        local,
        ..
    }) = default.attachments.get(&(body, "body".to_string()))
    else {
        panic!("no body");
    };
    // The path names the image and its size; the display's own transform converts like a bone's.
    assert_eq!(sprite.name, "parts/body");
    assert_eq!(
        (
            half.x.raw(),
            half.y.raw(),
            local.rotation.raw(),
            local.scale_x.raw()
        ),
        (4 * ONE, 10 * ONE, -90 * ONE, 3 * ONE / 2)
    );
    // The default skin comes first even when the export lists it later.
    let swapped = with(|v| {
        let skins = v["armature"][0]["skin"].as_array_mut().expect("skins");
        skins.reverse();
    });
    let data = read(&swapped);
    assert_eq!(data.skins[0].name, "default");
    assert_eq!(data.slots[2].attachment.as_deref(), Some("head_hurt"));
}

#[test]
fn ik_chains_solve_the_parent_and_bend_the_other_way() {
    let data = read(SETUP);
    let id = |name: &str| data.bone(name).expect(name).index() as u16;
    let leg = &data.ik[0];
    assert_eq!(
        (leg.bones.clone(), leg.target),
        (vec![id("thigh"), id("shin")], id("foot_target"))
    );
    // `"false"` written as text is false; DragonBones bends clockwise on a y-down screen, which is
    // counterclockwise in Linterna's y-up world.
    assert!(leg.bend_positive);
    assert_eq!(leg.mix.raw(), ONE / 2);
    assert!(!data.ik[1].bend_positive);
    assert_eq!(
        (data.ik[1].bones.clone(), data.ik[1].mix.raw()),
        (vec![id("torso")], ONE)
    );
}

fn with(edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(SETUP).expect("json");
    edit(&mut v);
    v.to_string()
}

const FEATURES: [&str; 6] = [
    "armature displays",
    "path displays",
    "linked meshes",
    "rectangle and ellipse bounding boxes",
    "off-centre pivots",
    "IK chains of more than two bones",
];

#[test]
fn unsupported_display_and_ik_features_are_refused_together_or_ignored() {
    let text = with(|v| {
        let arm = &mut v["armature"][0];
        let displays = arm["skin"][0]["slot"][0]["display"]
            .as_array_mut()
            .expect("displays");
        displays.push(json!({"name": "gun", "type": "armature"}));
        displays.push(json!({"name": "trail", "type": "path"}));
        displays.push(json!({"name": "copy", "type": "mesh", "share": "leg"}));
        displays.push(json!({"name": "box", "type": "boundingBox", "subType": "ellipse", "width": 4, "height": 4}));
        arm["skin"][0]["slot"][2]["display"][0]["pivot"] = json!({"x": 0, "y": 0.5});
        arm["ik"][0]["chain"] = json!(2);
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
    assert_eq!(imported.warnings.len(), 6, "{:?}", imported.warnings);
    let data = SkeletonData::from_json(&imported.json, &|_| true).expect("valid");
    assert_eq!(data.ik.len(), 1);
    assert_eq!(data.skins[0].attachments.len(), 5);
}

#[test]
fn bad_displays_and_constraints_are_errors_that_say_why() {
    let cases: Vec<(String, &str)> = vec![
        (
            with(|v| v["armature"][0]["skin"][0]["slot"][0]["name"] = json!("tail")),
            "unknown slot \"tail\"",
        ),
        (
            with(|v| {
                v["armature"][0]["skin"][0]["slot"][0]["display"][0]["type"] = json!("sprite")
            }),
            "\"sprite\"",
        ),
        (
            with(|v| v["armature"][0]["ik"][0]["target"] = json!("moon")),
            "unknown bone \"moon\"",
        ),
        (
            with(|v| {
                v["armature"][0]["ik"][1]["bone"] = json!("root");
                v["armature"][0]["ik"][1]["chain"] = json!(1);
            }),
            "has no parent",
        ),
    ];
    for (text, why) in &cases {
        let err = import(text, "hero", "0.5", &[], &size)
            .expect_err(why)
            .to_string();
        assert!(err.contains(why), "{why}: {err}");
    }
    let err = import(SETUP, "hero", "0.5", &[], &|_| None)
        .expect_err("no sizes")
        .to_string();
    assert!(err.contains("no size for image \"leg\""), "{err}");
}
