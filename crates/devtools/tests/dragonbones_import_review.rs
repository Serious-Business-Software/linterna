//! Fixes from the DragonBones reader's review (skeletal animation contract, rules 10, 31 and 32): display indexes
//! no skin fills show nothing, a slot only another skin fills is named from that skin, a name shown at two indexes of
//! a slot is told apart by index, a dropped IK constraint drops its timelines, unread keys are named features, global
//! transforms are refused, and the single-event frame form is read.

use devtools::skel_import::dragonbones::import;
use serde_json::{Value, json};
use skel::{SkeletonData, Timeline};

const SETUP: &str = include_str!("data/dragonbones/setup_ske.json");
const EVENTS: &str = include_str!("data/dragonbones/anim_events_ske.json");

fn size(path: &str) -> Option<(u32, u32)> {
    Some(if path == "parts/body" {
        (16, 40)
    } else {
        (20, 10)
    })
}

fn with(text: &str, edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(text).expect("json");
    edit(&mut v);
    v.to_string()
}

fn read(text: &str, ignore: &[&str]) -> SkeletonData {
    let ignore: Vec<String> = ignore.iter().map(|s| s.to_string()).collect();
    let imported = import(text, "hero", "0.5", &ignore, &size).expect("imports");
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

#[test]
fn unfilled_indexes_show_nothing_and_other_skins_name_their_own() {
    let text = with(SETUP, |v| {
        let a = &mut v["armature"][0];
        a["slot"]
            .as_array_mut()
            .expect("slots")
            .push(json!({"name": "sword", "parent": "hip"}));
        a["slot"][2]["displayIndex"] = json!(5);
        a["skin"][1]["slot"]
            .as_array_mut()
            .expect("red slots")
            .push(json!({"name": "sword", "display": [{"name": "blade"}]}));
        a["animation"] = json!([{"name": "draw", "duration": 2, "slot": [
            {"name": "sword", "displayFrame": [{"duration": 1, "value": 0}, {"duration": 1, "value": 3}]}
        ]}]);
    });
    let data = read(&text, &[]);
    let slot = |name: &str| data.slots.iter().find(|s| s.name == name).expect("a slot");
    assert_eq!(slot("head").attachment, None);
    // The default skin has no sword, so the setup shows nothing; the red skin's display keeps its own name.
    assert_eq!(slot("sword").attachment, None);
    let sword = data
        .slots
        .iter()
        .position(|s| s.name == "sword")
        .expect("sword") as u16;
    let red = data.skins.iter().find(|s| s.name == "red").expect("red");
    assert!(red.attachments.contains_key(&(sword, "blade".to_string())));
    let keys = data.animations[0].timelines.iter().find_map(|t| match t {
        Timeline::Attachment { keys, .. } => Some(keys.clone()),
        _ => None,
    });
    assert_eq!(
        keys.expect("keys"),
        [(0, Some("blade".to_string())), (33_333, None)]
    );
}

#[test]
fn a_name_shown_at_two_indexes_is_told_apart_by_index() {
    let text = with(SETUP, |v| {
        let a = &mut v["armature"][0];
        a["skin"][0]["slot"][2]["display"][1]["name"] = json!("head");
        a["skin"][1]["slot"][0]["display"]
            .as_array_mut()
            .expect("red head")
            .push(json!({"name": "head"}));
    });
    let data = read(&text, &[]);
    let head = data
        .slots
        .iter()
        .position(|s| s.name == "head")
        .expect("head") as u16;
    let names = |skin: usize| -> Vec<String> {
        let keys = data.skins[skin].attachments.keys();
        keys.filter(|k| k.0 == head).map(|k| k.1.clone()).collect()
    };
    assert_eq!(names(0), ["head", "head#1"]);
    assert_eq!(names(1), ["head", "head#1", "head#2"]);
    assert_eq!(
        data.slots[usize::from(head)].attachment.as_deref(),
        Some("head#1")
    );
}

#[test]
fn a_dropped_ik_constraint_drops_its_timelines() {
    let text = with(EVENTS, |v| v["armature"][0]["ik"][0]["chain"] = json!(2));
    let data = read(&text, &["IK chains of more than two bones"]);
    assert!(data.ik.is_empty());
    let ik = data.animations.iter().flat_map(|a| &a.timelines);
    assert!(
        !ik.into_iter()
            .any(|t| matches!(t, Timeline::IkMix { .. } | Timeline::IkBend { .. }))
    );
}

#[test]
fn unread_keys_are_features_and_global_transforms_are_refused() {
    let text = with(SETUP, |v| {
        let a = &mut v["armature"][0];
        a["bone"][1]["type"] = json!("surface");
        a["slot"][0]["actions"] = json!([]);
        a["skin"][0]["slot"][0]["display"][0]["glow"] = json!(1);
    });
    let err = import(&text, "hero", "0.5", &[], &size)
        .expect_err("refused")
        .to_string();
    for feature in [
        "the bone key \"type\"",
        "the slot key \"actions\"",
        "the display key \"glow\"",
    ] {
        assert!(
            err.contains(&format!("unsupported: {feature} (")),
            "{feature}: {err}"
        );
    }
    let ignore = [
        "the bone key \"type\"",
        "the slot key \"actions\"",
        "the display key \"glow\"",
    ];
    read(&text, &ignore);
    let global = with(SETUP, |v| v["isGlobal"] = json!(1));
    let err = import(&global, "hero", "0.5", &[], &size)
        .expect_err("refused")
        .to_string();
    assert!(err.contains("global transforms"), "{err}");
    read(&with(SETUP, |v| v["isGlobal"] = json!(false)), &[]);
}

#[test]
fn the_single_event_form_is_read_before_the_list() {
    let text = with(EVENTS, |v| {
        v["armature"][0]["animation"][0]["frame"][2]["event"] = json!("land")
    });
    let data = read(&text, &[]);
    let names: Vec<&str> = data.events.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["step", "land", "breath"]);
    let walk = data
        .animations
        .iter()
        .find(|a| a.name == "walk")
        .expect("walk");
    let at_end: Vec<u16> = walk
        .timelines
        .iter()
        .filter_map(|t| match t {
            Timeline::Event { keys } => keys.iter().find(|k| k.0 == 1_000_000).map(|k| k.1),
            _ => None,
        })
        .collect();
    assert_eq!(at_end, [1, 0, 2]);
}
