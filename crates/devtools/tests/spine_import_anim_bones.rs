//! The Spine reader's bone timelines and events (skeletal animation contract, rules 8, 10 and 31; part of test
//! 27's Spine half): combined timelines split into one channel each with their own Bezier control points, stepped
//! and linear keys, a last key's curve dropped, durations from the last key, and event keys taking their values or
//! the definition's.

use devtools::skel_import::spine::import;
use serde_json::{Value, json};
use skel::{Bezier, BoneChannel, Curve, SkeletonData, Timeline};

const ANIM: &str = include_str!("data/spine/anim_bones.json");
const ANIM_SKEL: &str = include_str!("data/spine/anim_bones.skel.json");
const U: i64 = 65536;

fn data() -> SkeletonData {
    let imported = import(ANIM, "anim_bones", "2", &[]).expect("imports");
    assert_eq!(imported.json, ANIM_SKEL.trim_end());
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

fn bone_keys(
    data: &SkeletonData,
    anim: &str,
    bone: &str,
    channel: BoneChannel,
) -> Vec<(u32, i64, Curve)> {
    let (a, b) = (
        data.animation(anim).expect("anim"),
        data.bone(bone).expect("bone"),
    );
    let found = data.animations[a.index()]
        .timelines
        .iter()
        .find_map(|t| match t {
            Timeline::Bone {
                bone,
                channel: c,
                keys,
            } if *bone as usize == b.index() && *c == channel => Some(keys),
            _ => None,
        });
    let keys = found.expect("a timeline");
    keys.iter()
        .map(|k| (k.time_us, k.value, control(&k.curve)))
        .collect()
}

/// The curve with its baked points cleared, so it compares by what the file says.
fn control(c: &Curve) -> Curve {
    match c {
        Curve::Bezier(b) => Curve::Bezier(Box::new(Bezier {
            control: b.control,
            baked: [(0, 0); 15],
        })),
        other => other.clone(),
    }
}

fn bezier(a: (u32, i64), b: (u32, i64)) -> Curve {
    Curve::Bezier(Box::new(Bezier {
        control: [a, b],
        baked: [(0, 0); 15],
    }))
}

#[test]
fn bone_timelines_import_channel_by_channel() {
    let data = data();
    let walk = &data.animations[data.animation("walk").expect("walk").index()];
    assert_eq!(walk.duration_us, 1_000_000);
    assert_eq!(
        data.animations[data.animation("idle").expect("idle").index()].duration_us,
        2_000_000
    );
    assert_eq!(
        bone_keys(&data, "walk", "thigh", BoneChannel::Rotate),
        [
            (0, 20 * U, bezier((100_000, 20 * U), (200_000, -10 * U))),
            (333_300, -20 * U, Curve::Stepped),
            (666_700, 5 * U, Curve::Linear),
            (1_000_000, 20 * U, Curve::Linear),
        ]
    );
    // Translations take the asset scale (2), in key values and in curve values; each axis has its own curve.
    assert_eq!(
        bone_keys(&data, "walk", "thigh", BoneChannel::X),
        [
            (0, 3 * U, bezier((250_000, 3 * U), (375_000, 6 * U))),
            (500_000, 6 * U, Curve::Linear)
        ]
    );
    assert_eq!(
        bone_keys(&data, "walk", "thigh", BoneChannel::Y),
        [
            (0, 0, bezier((125_000, 0), (375_000, -9 * U / 2))),
            (500_000, -5 * U, Curve::Linear)
        ]
    );
    assert_eq!(
        bone_keys(&data, "walk", "shin", BoneChannel::X),
        [(250_000, -3 * U / 2, Curve::Linear)]
    );
    // Scales default to one per axis.
    assert_eq!(
        bone_keys(&data, "walk", "shin", BoneChannel::ScaleY),
        [
            (0, 5 * U / 4, Curve::Linear),
            (500_000, U, Curve::Stepped),
            (750_000, U, Curve::Linear)
        ]
    );
    assert_eq!(
        bone_keys(&data, "walk", "shin", BoneChannel::ScaleX)[1],
        (500_000, U / 2, Curve::Stepped)
    );
    assert_eq!(
        bone_keys(&data, "walk", "shin", BoneChannel::ShearX),
        [(0, 25 * U / 2, Curve::Linear)]
    );
    let events = walk.timelines.iter().find_map(|t| match t {
        Timeline::Event { keys } => Some(keys),
        _ => None,
    });
    let events: Vec<_> = events
        .expect("events")
        .iter()
        .map(|(t, e, v)| (*t, *e, v.int, v.string.clone()))
        .collect();
    assert_eq!(
        events,
        [
            (250_000, 0, 7, Some("dust".to_string())),
            (750_000, 0, 2, Some("splash".to_string())),
            (1_000_000, 1, 0, None),
        ]
    );
}

fn edited(edit: impl Fn(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(ANIM).expect("json");
    edit(&mut v);
    v.to_string()
}

#[test]
fn unsupported_and_broken_bone_timelines_are_refused() {
    let inherit = edited(|v| {
        v["animations"]["walk"]["bones"]["hip"] = json!({"inherit": [{"inherit": "noScale"}]})
    });
    let e = import(&inherit, "a", "2", &[])
        .expect_err("inherit")
        .to_string();
    assert!(e.contains("inherit timelines"), "{e}");
    assert_eq!(
        import(&inherit, "a", "2", &["inherit timelines".to_string()])
            .expect("ignored")
            .warnings
            .len(),
        1
    );
    for kind in ["transform", "path", "physics"] {
        let text = edited(|v| v["animations"]["walk"][kind] = json!({"c": [{"mixRotate": 0.5}]}));
        let e = import(&text, "a", "2", &[]).expect_err(kind).to_string();
        assert!(e.contains(&format!("{kind} constraints")), "{e}");
    }
    let cases = [
        (
            edited(|v| v["animations"]["walk"]["bones"]["nobody"] = json!({"rotate": []})),
            "nobody",
        ),
        (
            edited(|v| v["animations"]["walk"]["bones"]["hip"] = json!({"wiggle": []})),
            "wiggle",
        ),
        (
            edited(|v| v["animations"]["walk"]["bones"]["hip"] = json!({"rotate": [{"time": -1}]})),
            "negative",
        ),
        (
            edited(|v| {
                v["animations"]["walk"]["bones"]["hip"] =
                    json!({"rotate": [{"curve": [0.1, 2]}, {"time": 1}]})
            }),
            "curve",
        ),
        (
            edited(|v| v["animations"]["walk"]["events"] = json!([{"name": "sneeze"}])),
            "sneeze",
        ),
        (
            edited(|v| {
                v["animations"]["walk"]["bones"]["hip"] =
                    json!({"rotate": [{"time": 1}, {"time": 0.5}]})
            }),
            "increasing",
        ),
    ];
    for (text, problem) in cases {
        let e = import(&text, "a", "2", &[]).expect_err(problem).to_string();
        assert!(e.contains(problem), "{problem}: {e}");
    }
}
