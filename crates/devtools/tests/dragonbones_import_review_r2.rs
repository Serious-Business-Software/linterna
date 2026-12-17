//! Fixes from the second review round of the DragonBones reader (skeletal animation contract, rules 10 and 31): a
//! display dropped by an ignored feature is not also refused for its keys, a last frame that starts at the end does
//! not tween, an animation's event frames may stack at one time, and negative IK chains and weights are refused.

use devtools::skel_import::dragonbones::import;
use serde_json::{Value, json};
use skel::{SkeletonData, Timeline};

const SETUP: &str = include_str!("data/dragonbones/setup_ske.json");
const EVENTS: &str = include_str!("data/dragonbones/anim_events_ske.json");
const MESH: &str = include_str!("data/dragonbones/mesh_ske.json");

fn size(_: &str) -> Option<(u32, u32)> {
    Some((20, 10))
}

fn with(text: &str, edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(text).expect("json");
    edit(&mut v);
    v.to_string()
}

#[test]
fn an_ignored_display_is_not_refused_for_its_keys() {
    let text = with(SETUP, |v| {
        let path = json!({"type": "path", "name": "rope", "closed": false, "constantSpeed": true, "lengths": [1], "vertexCount": 2});
        v["armature"][0]["skin"][0]["slot"][3]["display"]
            .as_array_mut()
            .expect("hat")
            .push(path);
    });
    let imported =
        import(&text, "hero", "0.5", &["path displays".to_string()], &size).expect("ignored");
    assert_eq!(imported.warnings.len(), 1, "{:?}", imported.warnings);
}

#[test]
fn a_last_frame_at_the_end_does_not_tween() {
    let text = with(SETUP, |v| {
        let frames = json!([{"duration": 2, "tweenEasing": 0, "x": 0}, {"duration": 1, "tweenEasing": 0, "x": 4}]);
        v["armature"][0]["animation"] = json!([{"name": "m", "duration": 2, "bone": [{"name": "hip", "translateFrame": frames}]}]);
    });
    let imported = import(&text, "hero", "0.5", &[], &size).expect("imports");
    assert!(imported.warnings.is_empty());
}

#[test]
fn event_frames_may_stack_at_one_time() {
    let text = with(EVENTS, |v| {
        v["armature"][0]["animation"][0]["frame"] = json!([
            {"duration": 0, "event": "a"},
            {"duration": 0, "events": [{"name": "b"}]},
            {"duration": 30, "event": "c"}
        ]);
    });
    let imported = import(&text, "arm", "0.5", &[], &|_| None).expect("imports");
    let data = SkeletonData::from_json(&imported.json, &|_| true).expect("valid");
    let walk = data
        .animations
        .iter()
        .find(|a| a.name == "walk")
        .expect("walk");
    let lines: Vec<Vec<(u32, u16)>> = walk
        .timelines
        .iter()
        .filter_map(|t| match t {
            Timeline::Event { keys } => Some(keys.iter().map(|k| (k.0, k.1)).collect()),
            _ => None,
        })
        .collect();
    assert_eq!(lines, [vec![(0, 0)], vec![(0, 1)], vec![(0, 2)]]);
}

#[test]
fn negative_chains_and_weights_are_refused() {
    let chain = with(EVENTS, |v| v["armature"][0]["ik"][0]["chain"] = json!(-1));
    let err = import(&chain, "arm", "0.5", &[], &|_| None)
        .expect_err("refused")
        .to_string();
    assert!(err.contains("a chain of -1"), "{err}");
    let weight = with(MESH, |v| {
        v["armature"][0]["skin"][0]["slot"][0]["display"][0]["weights"] =
            json!([1, 1, 1, 1, 1, 1, 2, 1, -0.3, 2, 1.3, 1, 2, 1]);
    });
    let err = import(&weight, "worm", "0.5", &[], &|_| Some((8, 8)))
        .expect_err("refused")
        .to_string();
    assert!(err.contains("a negative weight"), "{err}");
}
