//! The Spine reader's slot and deform timelines (skeletal animation contract, rules 10 and 31; part
//! of test 27's Spine half): colour keys made relative to the setup colour, attachment keys and plain-mesh deforms
//! with a start offset, with refusals.

use devtools::skel_import::spine::import;
use fixed::{Fx, Vec2Fx};
use serde_json::{Value, json};
use skel::{ColorChannel, Curve, SkeletonData, Timeline};

const ANIM: &str = include_str!("data/spine/anim_slots.json");
const ANIM_SKEL: &str = include_str!("data/spine/anim_slots.skel.json");
const U: i64 = 65536;

fn data() -> SkeletonData {
    let imported = import(ANIM, "anim_slots", "1", &[]).expect("imports");
    assert_eq!(imported.json, ANIM_SKEL.trim_end());
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

fn timelines(data: &SkeletonData) -> &[Timeline] {
    &data.animations[data.animation("swish").expect("swish").index()].timelines
}

fn bezier(c: &Curve) -> Option<[(u32, i64); 2]> {
    match c {
        Curve::Bezier(b) => Some(b.control),
        _ => None,
    }
}

#[test]
fn slot_timelines_import() {
    let data = data();
    let t = timelines(&data);
    assert_eq!(data.animations[0].duration_us, 1_000_000);
    let colour = |slot: u16, channel: ColorChannel| {
        let keys = t.iter().find_map(|t| match t {
            Timeline::Color {
                slot: s,
                channel: c,
                keys,
            } if *s == slot && *c == channel => Some(keys),
            _ => None,
        });
        keys.expect("a colour timeline")
            .iter()
            .map(|k| (k.time_us, k.value))
            .collect::<Vec<_>>()
    };
    // Setup ff8000c0: keys equal to setup are 255; half of each channel is about 128; green over setup 0 is 255.
    assert_eq!(colour(1, ColorChannel::R), [(0, 255), (750_000, 128)]);
    assert_eq!(colour(1, ColorChannel::G), [(0, 255), (750_000, 128)]);
    assert_eq!(colour(1, ColorChannel::B), [(0, 255), (750_000, 255)]);
    assert_eq!(colour(1, ColorChannel::A), [(0, 255), (750_000, 128)]);
    assert_eq!(colour(2, ColorChannel::A), [(0, 255), (500_000, 128)]);
    assert_eq!(colour(2, ColorChannel::G), [(0, 0)]);
    let red_curve = t.iter().find_map(|t| match t {
        Timeline::Color {
            slot: 1,
            channel: ColorChannel::R,
            keys,
        } => bezier(&keys[0].curve),
        _ => None,
    });
    // Curve values are colour fractions over the setup channel too: 1.0 of ff is 255, 0.5 is 128.
    assert_eq!(red_curve, Some([(250_000, 255), (500_000, 128)]));
    let attachments = t.iter().find_map(|t| match t {
        Timeline::Attachment { slot: 1, keys } => Some(keys.clone()),
        _ => None,
    });
    assert_eq!(
        attachments,
        Some(vec![
            (250_000, Some("leg_bent".to_string())),
            (500_000, None)
        ])
    );
    let Some(Timeline::Deform { keys, .. }) =
        t.iter().find(|t| matches!(t, Timeline::Deform { .. }))
    else {
        panic!("a deform timeline");
    };
    assert_eq!(bezier(&keys[0].curve), Some([(100_000, 0), (400_000, U)]));
    assert_eq!(keys[0].offsets, [Vec2Fx::ZERO; 3]);
    let half = Fx((U / 2) as i32);
    assert_eq!(
        keys[1].offsets,
        [
            Vec2Fx::ZERO,
            Vec2Fx::new(Fx((3 * U / 2) as i32), -half),
            Vec2Fx::new(Fx(2 * U as i32), Fx::ZERO)
        ]
    );
}

fn edited(edit: impl Fn(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(ANIM).expect("json");
    edit(&mut v);
    v.to_string()
}

#[test]
fn unsupported_and_broken_slot_timelines_are_refused() {
    let unsupported = [
        (
            edited(|v| {
                v["animations"]["swish"]["slots"]["leg"] =
                    json!({"rgba2": [{"light": "ffffffff", "dark": "000000"}]})
            }),
            "dark colours",
        ),
        (
            edited(|v| {
                v["animations"]["swish"]["slots"]["leg"] = json!({"sequence": [{"mode": "loop"}]})
            }),
            "sequences",
        ),
    ];
    for (text, feature) in unsupported {
        let e = import(&text, "a", "1", &[]).expect_err(feature).to_string();
        assert!(e.contains(feature), "{feature}: {e}");
        assert!(
            import(&text, "a", "1", &[feature.to_string()]).is_ok(),
            "{feature} ignored"
        );
    }
    let broken = [
        (
            edited(|v| {
                v["animations"]["swish"]["slots"]["leg"]["rgba"][1]["color"] = json!("ff8000ff")
            }),
            "brighter",
        ),
        (
            edited(|v| v["animations"]["swish"]["slots"]["nobody"] = json!({"alpha": []})),
            "nobody",
        ),
        (
            edited(|v| v["animations"]["swish"]["slots"]["leg"] = json!({"glow": []})),
            "glow",
        ),
        (
            edited(|v| {
                v["animations"]["swish"]["attachments"]["default"]["back"]["cape"]["deform"][1]["offset"] =
                    json!(5)
            }),
            "too many offsets",
        ),
        (
            edited(|v| {
                v["animations"]["swish"]["attachments"]["default"]["leg"] =
                    json!({"leg": {"deform": []}})
            }),
            "no such mesh",
        ),
        (
            edited(|v| v["animations"]["swish"]["attachments"]["gold"] = json!({})),
            "gold",
        ),
    ];
    for (text, problem) in broken {
        let e = import(&text, "a", "1", &[]).expect_err(problem).to_string();
        assert!(e.contains(problem), "{problem}: {e}");
    }
}
