//! The DragonBones reader's bone timelines (skeletal animation contract, rules 8, 10 and 31; test 27's DragonBones
//! animation half and test 28's animation cases): a hand-written 5.5 export imports to its committed `.skel.json`
//! byte for byte; frames become keys at the armature's frame rate; bone offsets are mirrored to y-up; rotations
//! take the shorter way; `curve` becomes absolute Bezier control points, `tweenEasing` 0 a linear tween and no
//! tween a stepped one; and unsupported timing features are refused by name, together, or ignored.

use devtools::skel_import::dragonbones::import;
use serde_json::{Value, json};
use skel::{Animation, Bezier, BoneChannel, Curve, Key, SkeletonData, Timeline};

const ANIM: &str = include_str!("data/dragonbones/anim_ske.json");
const ANIM_SKEL: &str = include_str!("data/dragonbones/anim.skel.json");
const ONE: i64 = 65536;

fn read(text: &str) -> SkeletonData {
    let imported = import(text, "arm", "0.5", &[], &|_| None).expect("imports");
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

fn bone_keys(anim: &Animation, bone: u16, channel: BoneChannel) -> Vec<Key> {
    let found = anim.timelines.iter().find_map(|t| match t {
        Timeline::Bone {
            bone: b,
            channel: c,
            keys,
        } if *b == bone && *c == channel => Some(keys.clone()),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("no {channel:?} timeline on bone {bone}"))
}

fn key(time_us: u32, value: i64, curve: Curve) -> Key {
    Key {
        time_us,
        value,
        curve,
    }
}

/// The keys with each Bezier's baked points cleared, since `from_json` computes them from the control points.
fn unbaked(mut keys: Vec<Key>) -> Vec<Key> {
    for k in &mut keys {
        if let Curve::Bezier(b) = &mut k.curve {
            b.baked = [(0, 0); 15];
        }
    }
    keys
}

#[test]
fn the_anim_export_imports_to_its_skel_json() {
    let imported = import(ANIM, "arm", "0.5", &[], &|_| None).expect("imports");
    assert_eq!(imported.json, ANIM_SKEL.trim_end());
}

#[test]
fn bone_frames_become_y_up_keys() {
    let data = read(ANIM);
    let names: Vec<&str> = data.animations.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["idle", "walk"]);
    let walk = &data.animations[1];
    // 30 frames at the armature's 30 per second (not the file's 24).
    assert_eq!(walk.duration_us, 1_000_000);
    assert_eq!(data.animations[0].duration_us, 0);
    // y is mirrored and lengths halved; the curve's (0.25, 0) and (0.75, 1) span the segment from 2 to 0.
    let bezier = Curve::Bezier(Box::new(Bezier {
        control: [(625_000, ONE), (875_000, 0)],
        baked: [(0, 0); 15],
    }));
    assert_eq!(
        unbaked(bone_keys(walk, 1, BoneChannel::X)),
        [
            key(0, 0, Curve::Linear),
            key(
                500_000,
                2 * ONE,
                Curve::Bezier(Box::new(Bezier {
                    control: [(625_000, 2 * ONE), (875_000, 0)],
                    baked: [(0, 0); 15]
                }))
            ),
            key(1_000_000, 0, Curve::Linear)
        ]
    );
    assert_eq!(
        unbaked(bone_keys(walk, 1, BoneChannel::Y)),
        [
            key(0, 0, Curve::Linear),
            key(500_000, ONE, bezier),
            key(1_000_000, 0, Curve::Linear)
        ]
    );
    // Rotations are negated and unwrapped: 170 to -170 is 20 degrees, not 340; skew is a shear of the y axis.
    assert_eq!(
        bone_keys(walk, 1, BoneChannel::Rotate),
        [
            key(0, -170 * ONE, Curve::Linear),
            key(333_333, -190 * ONE, Curve::Linear),
            key(1_000_000, -170 * ONE, Curve::Linear)
        ]
    );
    let shear: Vec<i64> = bone_keys(walk, 1, BoneChannel::ShearY)
        .iter()
        .map(|k| k.value)
        .collect();
    assert_eq!(shear, [0, -5 * ONE, 0]);
    assert_eq!(
        bone_keys(walk, 1, BoneChannel::ScaleX),
        [key(0, 2 * ONE, Curve::Linear)]
    );
    assert_eq!(
        bone_keys(walk, 1, BoneChannel::ScaleY),
        [key(0, ONE, Curve::Linear)]
    );
    // No tweenEasing and an explicit null both hold the value until the next frame.
    let upper = bone_keys(walk, 2, BoneChannel::Rotate);
    assert_eq!(
        upper.iter().map(|k| k.curve.clone()).collect::<Vec<_>>(),
        [Curve::Stepped, Curve::Stepped, Curve::Linear]
    );
    assert_eq!(
        upper.iter().map(|k| k.value).collect::<Vec<_>>(),
        [0, -30 * ONE, 30 * ONE]
    );
    assert!(!walk.timelines.iter().any(|t| matches!(
        t,
        Timeline::Bone {
            bone: 2,
            channel: BoneChannel::ShearY,
            ..
        }
    )));
}

fn with(edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(ANIM).expect("json");
    edit(&mut v);
    v.to_string()
}

const FEATURES: [&str; 6] = [
    "rotation turns",
    "eased tweens",
    "curves of more than one Bezier",
    "timeline time scales",
    "timeline offsets",
    "animation time scales",
];

#[test]
fn unsupported_animation_features_are_refused_together_or_ignored() {
    let text = with(|v| {
        let walk = &mut v["armature"][0]["animation"][0];
        walk["bone"][0]["rotateFrame"][0]["clockwise"] = json!(1);
        walk["bone"][0]["translateFrame"][0]["tweenEasing"] = json!(0.5);
        walk["bone"][1]["rotateFrame"][0]["curve"] =
            json!([0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]);
        walk["bone"][1]["scale"] = json!(2);
        walk["bone"][1]["offset"] = json!(0.5);
        walk["scale"] = json!(1.5);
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
    assert_eq!(imported.warnings.len(), 6, "{:?}", imported.warnings);
    // A last frame's clockwise and tween do not matter: nothing follows it.
    read(&with(|v| {
        v["armature"][0]["animation"][0]["bone"][0]["rotateFrame"][2]["clockwise"] = json!(2)
    }));
}

#[test]
fn bad_animations_are_errors_that_say_why() {
    let cases = [
        (
            with(|v| v["armature"][0]["animation"][0]["slotz"] = json!([])),
            "unknown key \"slotz\"",
        ),
        (
            with(|v| v["armature"][0]["animation"][0]["bone"][0]["frame"] = json!([])),
            "unknown key \"frame\"",
        ),
        (
            with(|v| v["armature"][0]["animation"][0]["bone"][0]["name"] = json!("tail")),
            "unknown bone \"tail\"",
        ),
        (
            with(|v| {
                v["armature"][0]["animation"][0]["bone"][0]["scaleFrame"][0]["duration"] = json!(-1)
            }),
            "negative duration",
        ),
        (
            with(|v| v["armature"][0]["frameRate"] = json!(0)),
            "frame rate 0",
        ),
    ];
    for (text, why) in &cases {
        let err = import(text, "arm", "0.5", &[], &|_| None)
            .expect_err(why)
            .to_string();
        assert!(err.contains(why), "{why}: {err}");
    }
}
