//! The Spine reader's draw-order and IK timelines (skeletal animation contract, rules 10 and 31; part of test 27's
//! Spine half): draw-order offsets become whole orders, a key with no offsets returns to setup, and IK keys become a
//! mix timeline with its curves and a stepped bend timeline, with refusals.

use devtools::skel_import::spine::import;
use serde_json::{Value, json};
use skel::{Curve, SkeletonData, Timeline};

const ANIM: &str = include_str!("data/spine/anim_order.json");
const ANIM_SKEL: &str = include_str!("data/spine/anim_order.skel.json");
const U: i64 = 65536;

fn data() -> SkeletonData {
    let imported = import(ANIM, "anim_order", "1", &[]).expect("imports");
    assert_eq!(imported.json, ANIM_SKEL.trim_end());
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

#[test]
fn draw_order_and_ik_timelines_import() {
    let data = data();
    let t = &data.animations[0].timelines;
    let orders = t.iter().find_map(|t| match t {
        Timeline::DrawOrder { keys } => Some(keys.clone()),
        _ => None,
    });
    // `front` (slot 2) moves two places back, to the start; the others keep their order after it.
    assert_eq!(
        orders,
        Some(vec![(250_000, Some(vec![2, 0, 1])), (750_000, None)])
    );
    let mix = t.iter().find_map(|t| match t {
        Timeline::IkMix {
            constraint: 0,
            keys,
        } => Some(keys.clone()),
        _ => None,
    });
    let mix = mix.expect("a mix timeline");
    // A key without `mix` takes one, Spine's default.
    assert_eq!(
        mix.iter().map(|k| (k.time_us, k.value)).collect::<Vec<_>>(),
        [(0, U / 4), (500_000, U), (600_000, 0)]
    );
    let Curve::Bezier(b) = &mix[0].curve else {
        panic!("a Bezier mix curve");
    };
    assert_eq!(b.control, [(200_000, U / 4), (300_000, U)]);
    assert_eq!(mix[2].curve, Curve::Linear);
    let bends = t.iter().find_map(|t| match t {
        Timeline::IkBend {
            constraint: 0,
            keys,
        } => Some(keys.clone()),
        _ => None,
    });
    assert_eq!(
        bends,
        Some(vec![(0, true), (500_000, false), (600_000, true)])
    );
}

fn edited(edit: impl Fn(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(ANIM).expect("json");
    edit(&mut v);
    v.to_string()
}

#[test]
fn unsupported_and_broken_order_and_ik_timelines_are_refused() {
    let unsupported = [
        (
            edited(|v| v["animations"]["swish"]["ik"]["foot"][1]["stretch"] = json!(true)),
            "ik stretch",
        ),
        (
            edited(|v| v["animations"]["swish"]["ik"]["foot"][1]["compress"] = json!(true)),
            "ik compress",
        ),
        (
            edited(|v| v["animations"]["swish"]["ik"]["foot"][1]["softness"] = json!(2)),
            "ik softness",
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
    let order = |offsets: Value| {
        edited(move |v| v["animations"]["swish"]["drawOrder"][0]["offsets"] = offsets.clone())
    };
    let broken = [
        (
            order(json!([{"slot": "front", "offset": 1}])),
            "a bad offset",
        ),
        (
            order(json!([{"slot": "back", "offset": -1}])),
            "a bad offset",
        ),
        (
            order(json!([{"slot": "back", "offset": 2}, {"slot": "front", "offset": 0}])),
            "a bad offset",
        ),
        (
            order(json!([{"slot": "back", "offset": 1}, {"slot": "back", "offset": 2}])),
            "a bad offset",
        ),
        (order(json!([{"slot": "cloak", "offset": 0}])), "cloak"),
        (
            edited(|v| v["animations"]["swish"]["ik"]["knee"] = json!([])),
            "knee",
        ),
    ];
    for (text, problem) in broken {
        let e = import(&text, "a", "1", &[]).expect_err(problem).to_string();
        assert!(e.contains(problem), "{problem}: {e}");
    }
}
