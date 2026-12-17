//! Review fixes for the Spine reader (skeletal animation contract, rules 5, 10, 31 and 32): Spine's defaults for
//! alpha and colour keys, sequence and non-mesh deform timelines named as features, event strings set empty on the
//! key, counts and nesting checked before allocation, unknown keys refused, and whole numbers kept whole.

use devtools::skel_import::spine::import;
use serde_json::{Value, json};
use skel::{ColorChannel, SkeletonData, Timeline};

const ANIM: &str = include_str!("data/spine/anim_slots.json");
const BONES: &str = include_str!("data/spine/anim_bones.json");

fn edited(text: &str, edit: impl Fn(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(text).expect("json");
    edit(&mut v);
    v.to_string()
}

fn swish(edit: impl Fn(&mut Value)) -> String {
    edited(ANIM, |v| edit(&mut v["animations"]["swish"]))
}

fn colour_keys(text: &str, slot: u16, channel: ColorChannel) -> Vec<(u32, i64)> {
    let json = import(text, "a", "1", &[]).expect("imports").json;
    let data = SkeletonData::from_json(&json, &|_| true).expect("valid");
    let keys = data.animations[0].timelines.iter().find_map(|t| match t {
        Timeline::Color {
            slot: s,
            channel: c,
            keys,
        } if *s == slot && *c == channel => Some(keys.clone()),
        _ => None,
    });
    keys.expect("a timeline")
        .iter()
        .map(|k| (k.time_us, k.value))
        .collect()
}

#[test]
fn colour_keys_take_spines_defaults() {
    let text = swish(|a| {
        a["slots"]["front"] =
            json!({"alpha": [{"value": 1}, {"time": 0.5}], "rgba": [{"time": 0.25}]})
    });
    assert_eq!(
        colour_keys(&text, 2, ColorChannel::A).first(),
        Some(&(0, 255))
    );
    assert_eq!(
        colour_keys(&text, 2, ColorChannel::A).get(1),
        Some(&(500_000, 0)),
        "a missing alpha is 0"
    );
    assert_eq!(
        colour_keys(&text, 2, ColorChannel::R),
        [(250_000, 255)],
        "a missing colour is white"
    );
}

#[test]
fn attachment_timelines_name_their_features() {
    let attachments = |timelines: Value| {
        swish(move |a| a["attachments"]["default"]["leg"] = json!({ "leg": timelines.clone() }))
    };
    let sequence = attachments(json!({"sequence": [{"mode": "loop", "index": 1}]}));
    let e = import(&sequence, "a", "1", &[])
        .expect_err("sequence")
        .to_string();
    assert!(e.contains("sequences"), "{e}");
    assert!(import(&sequence, "a", "1", &["sequences".to_string()]).is_ok());
    let unknown = attachments(json!({"wobble": []}));
    assert!(
        import(&unknown, "a", "1", &[])
            .expect_err("wobble")
            .to_string()
            .contains("wobble")
    );
    let boxed = edited(
        &swish(|a| a["attachments"]["default"]["back"] = json!({"box": {"deform": [{}]}})),
        |v| {
            v["skins"][0]["attachments"]["back"]["box"] =
                json!({"type": "boundingbox", "vertexCount": 3, "vertices": [0, 0, 1, 0, 0, 1]})
        },
    );
    let e = import(&boxed, "a", "1", &[])
        .expect_err("box deform")
        .to_string();
    assert!(e.contains("bounding box deforms"), "{e}");
    let clipped = edited(
        &swish(|a| a["attachments"]["default"]["back"] = json!({"clip": {"deform": [{}]}})),
        |v| v["skins"][0]["attachments"]["back"]["clip"] = json!({"type": "clipping", "end": "front", "vertexCount": 3, "vertices": [0, 0, 1, 0, 0, 1]}),
    );
    let ignore = ["clipping".to_string()];
    let e = import(&clipped, "a", "1", &ignore)
        .expect_err("deform of a dropped clip")
        .to_string();
    assert!(e.contains("deforms of attachments not imported"), "{e}");
    let both = [
        "clipping".to_string(),
        "deforms of attachments not imported".to_string(),
    ];
    assert!(import(&clipped, "a", "1", &both).is_ok());
}

#[test]
fn an_empty_event_string_on_a_key_is_kept() {
    let text = edited(BONES, |v| {
        v["animations"]["walk"]["events"][0]["string"] = json!("")
    });
    let json = import(&text, "a", "2", &[]).expect("imports").json;
    let data = SkeletonData::from_json(&json, &|_| true).expect("valid");
    let walk = &data.animations[data.animation("walk").expect("walk").index()];
    let Some(Timeline::Event { keys }) = walk
        .timelines
        .iter()
        .find(|t| matches!(t, Timeline::Event { .. }))
    else {
        panic!("events");
    };
    assert_eq!(
        keys[0].2.string, None,
        "the key's empty string replaces the definition's"
    );
}

#[test]
fn counts_nesting_and_keys_are_checked() {
    let many_keys = swish(|a| {
        a["attachments"]["default"]["back"]["cape"]["deform"] = json!(vec![json!({}); 1025])
    });
    let e = import(&many_keys, "a", "1", &[])
        .expect_err("too many keys")
        .to_string();
    assert!(e.contains("more than 1024"), "{e}");
    let many_orders = swish(|a| a["drawOrder"] = json!(vec![json!({}); 1025]));
    assert!(
        import(&many_orders, "a", "1", &[])
            .expect_err("orders")
            .to_string()
            .contains("more than 1024")
    );
    let many_bones = edited(ANIM, |v| {
        let bones: Vec<Value> = (0..1025)
            .map(|i| json!({"name": format!("b{i}")}))
            .collect();
        v["bones"] = json!(bones);
    });
    assert!(
        import(&many_bones, "a", "1", &[])
            .expect_err("bones")
            .to_string()
            .contains("more than 1024")
    );
    let deep = edited(ANIM, |v| {
        v["skeleton"]["extra"] = (0..70).fold(json!(0), |inner, _| json!([inner]))
    });
    assert!(
        import(&deep, "a", "1", &[])
            .expect_err("deep")
            .to_string()
            .contains("nested deeper than 64")
    );
    let top = edited(ANIM, |v| v["slider"] = json!([]));
    assert!(
        import(&top, "a", "1", &[])
            .expect_err("slider")
            .to_string()
            .contains("\"slider\"")
    );
    let in_anim = swish(|a| a["slider"] = json!({}));
    assert!(
        import(&in_anim, "a", "1", &[])
            .expect_err("slider")
            .to_string()
            .contains("\"slider\"")
    );
}

#[test]
fn small_and_fractional_numbers_are_not_rounded_away() {
    let soft = edited(ANIM, |v| v["ik"][0]["softness"] = json!(0.000001));
    assert!(
        import(&soft, "a", "1", &[])
            .expect_err("softness")
            .to_string()
            .contains("ik softness")
    );
    let fraction =
        swish(|a| a["drawOrder"] = json!([{"offsets": [{"slot": "front", "offset": -1.4}]}]));
    let e = import(&fraction, "a", "1", &[])
        .expect_err("a fractional offset")
        .to_string();
    assert!(e.contains("not a whole number"), "{e}");
}
