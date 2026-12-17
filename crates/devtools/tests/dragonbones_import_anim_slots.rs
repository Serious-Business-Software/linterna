//! The DragonBones reader's slot, deform and draw-order timelines (skeletal animation contract, rules 10 and 31;
//! test 27's DragonBones animation half and test 28's animation cases): a hand-written 5.5 export imports to its
//! committed `.skel.json` byte for byte; display frames become attachment names through the default skin; colour
//! frames become factors of the setup colour; deform frames become offsets per vertex, turned by the display's
//! transform; `zOrder` frames become whole draw orders; and bad timelines are errors that say why.

use devtools::skel_import::dragonbones::import;
use fixed::{Fx, Vec2Fx};
use serde_json::{Value, json};
use skel::{ColorChannel, Curve, SkeletonData, Timeline};

const ANIM: &str = include_str!("data/dragonbones/anim_slots_ske.json");
const ANIM_SKEL: &str = include_str!("data/dragonbones/anim_slots.skel.json");
const MESH: &str = include_str!("data/dragonbones/mesh_ske.json");
const ONE: i32 = 65536;

fn size(_: &str) -> Option<(u32, u32)> {
    Some((8, 8))
}

fn read(text: &str) -> SkeletonData {
    let imported = import(text, "lamp", "0.5", &[], &size).expect("imports");
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

fn timelines(data: &SkeletonData) -> Vec<Timeline> {
    data.animations[0].timelines.clone()
}

#[test]
fn the_export_imports_to_its_skel_json() {
    let imported = import(ANIM, "lamp", "0.5", &[], &size).expect("imports");
    assert_eq!(imported.json, ANIM_SKEL.trim_end());
}

#[test]
fn display_and_colour_frames_become_slot_keys() {
    let data = read(ANIM);
    let all = timelines(&data);
    let shown = all.iter().find_map(|t| match t {
        Timeline::Attachment { slot: 0, keys } => Some(keys.clone()),
        _ => None,
    });
    let expected = [
        (0, Some("a2".to_string())),
        (500_000, None),
        (1_000_000, Some("a1".to_string())),
    ];
    assert_eq!(shown.expect("attachment keys"), expected);
    // Setup red is 50%, so 128. A key of 50% is the whole setup (255); 25% is 64, half of it (127.5, to even 128).
    // Alpha 50% of a 255 setup is 128.
    let channel = |c: ColorChannel| {
        let keys = all.iter().find_map(|t| match t {
            Timeline::Color {
                slot: 1,
                channel,
                keys,
            } if *channel == c => Some(keys.clone()),
            _ => None,
        });
        keys.expect("colour keys")
            .iter()
            .map(|k| (k.time_us, k.value, k.curve.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        channel(ColorChannel::R),
        [(0, 255, Curve::Linear), (500_000, 128, Curve::Linear)]
    );
    assert_eq!(
        channel(ColorChannel::A),
        [(0, 128, Curve::Linear), (500_000, 255, Curve::Linear)]
    );
    assert_eq!(
        channel(ColorChannel::G),
        [(0, 255, Curve::Linear), (500_000, 255, Curve::Linear)]
    );
}

#[test]
fn deform_and_draw_order_frames_become_keys() {
    let data = read(ANIM);
    let all = timelines(&data);
    let Some(Timeline::Deform {
        slot,
        skin,
        attachment,
        keys,
    }) = all.iter().find(|t| matches!(t, Timeline::Deform { .. }))
    else {
        panic!("no deform");
    };
    assert_eq!((*slot, *skin, attachment.as_str()), (3, 0, "flag"));
    // Vertex 1 moves 2 along the display's x; the display is turned 90 degrees clockwise on the y-down screen,
    // so in y-up half-units that is 1 down.
    let zero = Vec2Fx::new(Fx(0), Fx(0));
    assert_eq!(keys[0].offsets, [zero, Vec2Fx::new(Fx(0), Fx(-ONE)), zero]);
    assert_eq!(keys[1].offsets, [zero, zero, zero]);
    assert_eq!(keys[1].time_us, 500_000);
    // A deform curve runs over the fraction 0 to 65536.
    let Curve::Bezier(b) = &keys[0].curve else {
        panic!("not a Bezier");
    };
    assert_eq!(b.control, [(250_000, 0), (250_000, 65536)]);
    let order = all.iter().find_map(|t| match t {
        Timeline::DrawOrder { keys } => Some(keys.clone()),
        _ => None,
    });
    assert_eq!(
        order.expect("draw order"),
        [(0, Some(vec![2, 0, 1, 3])), (500_000, None)]
    );
}

fn with(text: &str, edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(text).expect("json");
    edit(&mut v);
    v.to_string()
}

#[test]
fn bad_slot_timelines_are_errors_that_say_why() {
    let anim = |edit: fn(&mut Value)| with(ANIM, |v| edit(&mut v["armature"][0]["animation"][0]));
    let cases = [
        (
            anim(|a| a["slot"][1]["colorFrame"][0]["value"]["rM"] = json!(60)),
            "brighter than the setup colour",
        ),
        (
            anim(|a| a["slot"][0]["name"] = json!("z")),
            "unknown slot \"z\"",
        ),
        (
            anim(|a| a["slot"][0]["frame"] = json!([])),
            "unknown key \"frame\"",
        ),
        (
            anim(|a| a["ffd"][0]["skin"] = json!("gold")),
            "unknown skin \"gold\"",
        ),
        (
            anim(|a| a["ffd"][0]["name"] = json!("cape")),
            "no such display",
        ),
        (
            anim(|a| a["ffd"][0]["frame"][0]["offset"] = json!(5)),
            "past the last vertex",
        ),
        (
            anim(|a| a["zOrder"]["frame"][0]["zOrder"] = json!([2])),
            "a bad zOrder",
        ),
        (
            anim(|a| a["zOrder"]["frame"][0]["zOrder"] = json!([2, 5])),
            "a bad zOrder",
        ),
        (
            anim(|a| a["zOrder"]["frame"][0]["zOrder"] = json!([-1, 1])),
            "a bad zOrder",
        ),
        (
            anim(|a| {
                a["ffd"][0]["slot"] = json!("a");
                a["ffd"][0]["name"] = json!("a1");
            }),
            "not a mesh",
        ),
    ];
    for (text, why) in &cases {
        let err = import(text, "lamp", "0.5", &[], &size)
            .expect_err(why)
            .to_string();
        assert!(err.contains(why), "{why}: {err}");
    }
}

#[test]
fn weighted_deforms_actions_and_colour_offsets_are_features() {
    let weighted = with(MESH, |v| {
        let frame = json!([{"duration": 2, "vertices": [1, 1]}, {"duration": 0}]);
        v["armature"][0]["animation"] = json!([{"name": "wiggle", "duration": 2, "ffd": [{"name": "skin", "slot": "skin", "frame": frame}]}]);
    });
    let err = import(&weighted, "worm", "0.5", &[], &size)
        .expect_err("refused")
        .to_string();
    assert!(
        err.contains("unsupported: deforms of weighted meshes ("),
        "{err}"
    );
    let ignore = ["deforms of weighted meshes".to_string()];
    let data = import(&weighted, "worm", "0.5", &ignore, &size).expect("ignored");
    assert!(!data.json.contains("\"deform\""), "{}", data.json);
    let text = with(ANIM, |v| {
        let a = &mut v["armature"][0]["animation"][0];
        a["slot"][0]["displayFrame"][0]["actions"] = json!([{"type": 0, "name": "swap"}]);
        a["slot"][1]["colorFrame"][1]["value"]["rO"] = json!(20);
    });
    let err = import(&text, "lamp", "0.5", &[], &size)
        .expect_err("refused")
        .to_string();
    assert!(
        err.contains("unsupported: actions (") && err.contains("unsupported: colour offsets ("),
        "{err}"
    );
}
