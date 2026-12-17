//! Skeletal animation contract test 5 (rules 2, 4): every fixture round-trips canonically, Bezier curves write
//! only their control points, and the fingerprint follows values, not whitespace, and changes with `bind`.

use game::{Atlas, AtlasRect, AtlasSprite};
use skel::SkeletonData;
use skel::conformance::{chain, ik_arm, layered, weighted};

static RECTS: [AtlasRect; 1] = [AtlasRect {
    page: 0,
    x: 0,
    y: 0,
    w: 4,
    h: 4,
}];
static SPRITES: [AtlasSprite; 7] = [
    AtlasSprite::new("leg", 0, 1),
    AtlasSprite::new("body", 0, 1),
    AtlasSprite::new("head", 0, 1),
    AtlasSprite::new("arm", 0, 1),
    AtlasSprite::new("shadow", 0, 1),
    AtlasSprite::new("armor", 0, 1),
    AtlasSprite::new("patch", 0, 1),
];
static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &RECTS,
    sprites: &SPRITES,
};

fn read(text: &str) -> SkeletonData {
    SkeletonData::from_json(text, &|_| true).expect("reads")
}

#[test]
fn skel_json_round_trips_canonically() {
    for data in [chain(), weighted(), ik_arm(), layered()] {
        let text = data.to_json();
        let back = read(&text);
        assert_eq!(back, data, "{}", data.name);
        assert_eq!(back.to_json(), text, "{} is byte-identical", data.name);
        assert_eq!(back.fingerprint, data.fingerprint);
    }
    let names: Vec<String> = layered()
        .animations
        .iter()
        .map(|a| a.name.clone())
        .collect();
    assert_eq!(names, ["aim", "hurt", "idle", "walk"]);
}

#[test]
fn bezier_curves_write_only_control_points() {
    let text = layered().to_json();
    assert!(
        text.contains(r#""curve":{"bezier":{"control":[[250000,26214],[400000,6554]]}}"#),
        "{text}"
    );
    assert!(!text.contains("baked"));
}

#[test]
fn fingerprint_changes_with_values_and_binding_only() {
    let data = layered();
    let pretty = include_str!("../src/conformance/data/layered.skel.json");
    assert_ne!(pretty, data.to_json(), "the fixture file is pretty-printed");
    assert_eq!(read(pretty).fingerprint, read(&data.to_json()).fingerprint);
    let fingerprints: Vec<u64> = [chain(), weighted(), ik_arm(), layered()]
        .iter()
        .map(|d| d.fingerprint)
        .collect();
    for (i, a) in fingerprints.iter().enumerate() {
        for b in &fingerprints[i + 1..] {
            assert_ne!(a, b);
        }
    }
    let mut changed = data.clone();
    changed.slots[5].color.a = 95;
    assert_ne!(read(&changed.to_json()).fingerprint, data.fingerprint);
    let mut renamed = data.clone();
    renamed.events[1].name = "ouch!".into();
    assert_ne!(read(&renamed.to_json()).fingerprint, data.fingerprint);
    let mut bound = data.clone();
    bound.bind(&|name| ATLAS.sprite(name)).expect("binds");
    assert_ne!(bound.fingerprint, data.fingerprint);
    assert_eq!(
        bound.to_json(),
        data.to_json(),
        "binding is not part of the text"
    );
}
