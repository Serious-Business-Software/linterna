//! Hostile exports against both readers (skeletal animation contract, rules 5 and 32): numbers whose mirror does
//! not fit an `i32` are errors, not panics, and meshes and deform keys are counted before they are allocated, so a
//! small export cannot ask for gigabytes before validation; skin names keep their quotes and backslashes.

use devtools::skel_import::{dragonbones, spine};
use serde_json::{Value, json};

const DB_MESH: &str = include_str!("data/dragonbones/mesh_ske.json");
const DB_SLOTS: &str = include_str!("data/dragonbones/anim_slots_ske.json");
const SPINE_SLOTS: &str = include_str!("data/spine/anim_slots.json");

fn with(text: &str, edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(text).expect("json");
    edit(&mut v);
    v.to_string()
}

fn db(text: &str, name: &str) -> Result<String, String> {
    let imported = dragonbones::import(text, name, "1", &[], &|_| Some((8, 8)));
    imported.map(|i| i.json).map_err(|e| e.to_string())
}

/// A count of numbers, as JSON.
fn numbers(n: usize) -> Value {
    json!(vec![0; n])
}

#[test]
fn mirrored_minimum_numbers_are_errors_not_panics() {
    // -32768 at scale 1 is i32::MIN raw, whose negation does not fit.
    let pose = with(DB_MESH, |v| {
        v["armature"][0]["skin"][0]["slot"][0]["display"][0]["slotPose"][1] = json!(-32768)
    });
    let err = db(&pose, "worm").expect_err("refused");
    assert!(
        err.contains("slotPose") || err.contains("out of range"),
        "{err}"
    );
    let bone = with(DB_MESH, |v| {
        v["armature"][0]["skin"][0]["slot"][0]["display"][0]["bonePose"][3] = json!(-32768)
    });
    db(&bone, "worm").expect_err("refused");
    let deform = with(DB_SLOTS, |v| {
        v["armature"][0]["animation"][0]["ffd"][0]["frame"][0]["vertices"] = json!([0, -32768])
    });
    let err = db(&deform, "lamp").expect_err("refused");
    assert!(err.contains("deform \"flag\""), "{err}");
}

#[test]
fn oversized_meshes_are_refused_before_they_are_built() {
    let big = with(DB_MESH, |v| {
        let flag = &mut v["armature"][0]["skin"][0]["slot"][1]["display"][0];
        flag["vertices"] = numbers(2 * 4097);
        flag["uvs"] = numbers(2 * 4097);
    });
    assert!(db(&big, "worm").expect_err("refused").contains("more than"));
    let triangles = with(DB_MESH, |v| {
        v["armature"][0]["skin"][0]["slot"][1]["display"][0]["triangles"] = numbers(3 * 8193)
    });
    assert!(
        db(&triangles, "worm")
            .expect_err("refused")
            .contains("triangles: more than the most")
    );
    let spine_big = with(SPINE_SLOTS, |v| {
        v["skins"][0]["attachments"]["back"]["cape"]["uvs"] = numbers(2 * 4097)
    });
    let err = spine::import(&spine_big, "cape", "1", &[])
        .expect_err("refused")
        .to_string();
    assert!(err.contains("uvs: more than the most vertices"), "{err}");
}

#[test]
fn deform_keys_are_budgeted_before_they_are_allocated() {
    // Three timelines of 1024 keys on a 2048-vertex mesh ask for 6 million offsets; the budget is about 4 million.
    let frames = json!(vec![json!({"duration": 1}); 1024]);
    let text = with(DB_MESH, |v| {
        let flag = &mut v["armature"][0]["skin"][0]["slot"][1]["display"][0];
        flag["vertices"] = numbers(2 * 2048);
        flag["uvs"] = numbers(2 * 2048);
        let animations: Vec<Value> = (0..3)
            .map(|i| json!({"name": format!("a{i}"), "duration": 1024, "ffd": [{"name": "flag", "slot": "flag", "frame": frames}]}))
            .collect();
        v["armature"][0]["animation"] = json!(animations);
    });
    let err = db(&text, "worm").expect_err("refused");
    assert!(err.contains("deform offsets in the export"), "{err}");
    let keys = json!(vec![json!({}); 1024]);
    let text = with(SPINE_SLOTS, |v| {
        let cape = &mut v["skins"][0]["attachments"]["back"]["cape"];
        cape["vertices"] = numbers(2 * 2048);
        cape["uvs"] = numbers(2 * 2048);
        for i in 0..3 {
            v["animations"][format!("d{i}")] =
                json!({"attachments": {"default": {"back": {"cape": {"deform": keys}}}}});
        }
    });
    let err = spine::import(&text, "cape", "1", &[])
        .expect_err("refused")
        .to_string();
    assert!(err.contains("deform offsets in the export"), "{err}");
}

#[test]
fn skin_names_with_quotes_and_backslashes_survive() {
    let name = "red \"hot\" \\ one";
    let text = with(DB_SLOTS, |v| {
        v["armature"][0]["skin"][1]["name"] = json!(name);
        v["armature"][0]["skin"][1]["slot"] = json!([{"name": "flag", "display": [{
            "type": "mesh", "name": "flag", "vertices": [0, 0, 4, 0, 0, -3], "uvs": [0, 0, 1, 0, 0, 1], "triangles": [0, 1, 2]
        }]}]);
        v["armature"][0]["animation"][0]["ffd"][0]["skin"] = json!(name);
    });
    let json = db(&text, "lamp").expect("imports");
    let data = skel::SkeletonData::from_json(&json, &|_| true).expect("valid");
    assert_eq!(data.skins[1].name, name);
    let deform = data.animations[0].timelines.iter().find_map(|t| match t {
        skel::Timeline::Deform { skin, .. } => Some(*skin),
        _ => None,
    });
    assert_eq!(deform, Some(1));
}
