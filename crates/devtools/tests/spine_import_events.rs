//! Spine events that share a time (skeletal animation contract, rules 16 and 31): a timeline's keys need distinct
//! times, so the reader puts an export's second event at one time in a second event timeline, in the order the
//! export lists them, and the result validates.

use devtools::skel_import::spine::import;
use serde_json::{Value, json};
use skel::{SkeletonData, Timeline};

const ANIM: &str = include_str!("data/spine/anim_bones.json");

#[test]
fn events_at_one_time_go_in_separate_timelines() {
    let mut v: Value = serde_json::from_str(ANIM).expect("json");
    v["animations"]["walk"]["events"] = json!([
        {"time": 0.25, "name": "step"},
        {"time": 0.25, "name": "land"},
        {"time": 0.5, "name": "step", "int": 3},
        {"time": 0.5, "name": "step", "int": 4},
        {"time": 0.5, "name": "land"},
    ]);
    let imported = import(&v.to_string(), "anim_bones", "2", &[]).expect("imports");
    let data = SkeletonData::from_json(&imported.json, &|_| true).expect("valid");
    let walk = data
        .animations
        .iter()
        .find(|a| a.name == "walk")
        .expect("walk");
    let lines: Vec<Vec<(u32, u16, i32)>> = walk
        .timelines
        .iter()
        .filter_map(|t| match t {
            Timeline::Event { keys } => Some(keys.iter().map(|k| (k.0, k.1, k.2.int)).collect()),
            _ => None,
        })
        .collect();
    let index = |name: &str| {
        data.events
            .iter()
            .position(|e| e.name == name)
            .expect("an event") as u16
    };
    let (step, land) = (index("step"), index("land"));
    assert_eq!(
        lines,
        [
            vec![(250_000, step, 7), (500_000, step, 3)],
            vec![(250_000, land, 0), (500_000, step, 4)],
            vec![(500_000, land, 0)],
        ]
    );
}
