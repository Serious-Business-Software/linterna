//! The DragonBones reader's IK and event timelines (skeletal animation contract, rules 10, 16 and 31; test 27's
//! DragonBones animation half and test 28's animation cases): a hand-written 5.5 export with IK and event frames
//! imports to its committed `.skel.json` byte for byte; IK frames become mix and bend timelines; event names become
//! the skeleton's events in the order met, with a key's first int and string as its values; two events at one time
//! take two timelines; and sound events, animation actions and extra event values are refused by name, together,
//! or ignored.

use devtools::skel_import::dragonbones::import;
use serde_json::{Value, json};
use skel::{Curve, Key, SkeletonData, Timeline};

const ANIM: &str = include_str!("data/dragonbones/anim_events_ske.json");
const ANIM_SKEL: &str = include_str!("data/dragonbones/anim_events.skel.json");
const ONE: i64 = 65536;

fn read(text: &str) -> SkeletonData {
    let imported = import(text, "arm", "0.5", &[], &|_| None).expect("imports");
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

fn key(time_us: u32, value: i64, curve: Curve) -> Key {
    Key {
        time_us,
        value,
        curve,
    }
}

#[test]
fn the_export_imports_to_its_skel_json() {
    let imported = import(ANIM, "arm", "0.5", &[], &|_| None).expect("imports");
    assert_eq!(imported.json, ANIM_SKEL.trim_end());
}

#[test]
fn ik_and_event_frames_become_keys() {
    let data = read(ANIM);
    let walk = &data.animations[1];
    let mix = walk.timelines.iter().find_map(|t| match t {
        Timeline::IkMix {
            constraint: 0,
            keys,
        } => Some(keys.clone()),
        _ => None,
    });
    assert_eq!(
        mix.expect("mix"),
        [key(0, ONE, Curve::Linear), key(500_000, 0, Curve::Linear)]
    );
    // A bend is inverted like the setup's.
    assert!(walk.timelines.contains(&Timeline::IkBend {
        constraint: 0,
        keys: vec![(0, false), (500_000, true)]
    }));
    let names: Vec<&str> = data.events.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["step", "breath"]);
    // The last frame's two events need two timelines, since a timeline's keys have distinct times.
    let lines: Vec<&Vec<(u32, u16, skel::EventValues)>> = walk
        .timelines
        .iter()
        .filter_map(|t| match t {
            Timeline::Event { keys } => Some(keys),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 2);
    let got: Vec<(u32, u16, i32, Option<&str>)> = lines
        .iter()
        .flat_map(|l| l.iter())
        .map(|(t, e, v)| (*t, *e, v.int, v.string.as_deref()))
        .collect();
    assert_eq!(
        got,
        [
            (333_333, 0, 3, Some("left")),
            (1_000_000, 0, 0, None),
            (1_000_000, 1, 0, None)
        ]
    );
}

fn with(edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(ANIM).expect("json");
    edit(&mut v);
    v.to_string()
}

const FEATURES: [&str; 4] = [
    "sound events",
    "animation actions",
    "actions",
    "event values beyond one int and one string",
];

#[test]
fn unsupported_event_features_are_refused_together_or_ignored() {
    let text = with(|v| {
        let walk = &mut v["armature"][0]["animation"][0];
        walk["frame"][0]["sound"] = json!("ding");
        walk["frame"][0]["action"] = json!("idle");
        walk["frame"][1]["actions"] = json!([{"type": 0, "name": "idle"}]);
        walk["frame"][1]["events"][0]["floats"] = json!([1.5]);
        walk["frame"][2]["events"][0]["ints"] = json!([1, 2]);
    });
    let err = import(&text, "arm", "0.5", &[], &|_| None)
        .expect_err("refused")
        .to_string();
    for feature in FEATURES {
        assert!(
            err.contains(&format!("unsupported: {feature} (")),
            "{feature}: {err}"
        );
    }
    let ignore: Vec<String> = FEATURES.map(String::from).to_vec();
    let imported = import(&text, "arm", "0.5", &ignore, &|_| None).expect("ignored");
    assert_eq!(imported.warnings.len(), 5, "{:?}", imported.warnings);
}

#[test]
fn bad_ik_and_event_frames_are_errors_that_say_why() {
    let cases = [
        (
            with(|v| v["armature"][0]["animation"][0]["ik"][0]["name"] = json!("grab")),
            "unknown IK constraint",
        ),
        (
            with(|v| v["armature"][0]["animation"][0]["ik"][0]["weight"] = json!(1)),
            "unknown key \"weight\"",
        ),
        (
            with(|v| v["armature"][0]["animation"][0]["frame"][0]["duration"] = json!(-1)),
            "negative duration",
        ),
        (
            with(|v| {
                v["armature"][0]["animation"][0]["frame"][1]["events"][0]["ints"] = json!(["3"])
            }),
            "ints",
        ),
        (
            with(|v| {
                v["armature"][0]["animation"][0]["ik"][0]["frame"][1]["bendPositive"] = json!(0)
            }),
            "not true or false",
        ),
    ];
    for (text, why) in &cases {
        let err = import(text, "arm", "0.5", &[], &|_| None)
            .expect_err(why)
            .to_string();
        assert!(err.contains(why), "{why}: {err}");
    }
}
