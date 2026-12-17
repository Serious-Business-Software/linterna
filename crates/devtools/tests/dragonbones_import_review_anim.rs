//! More fixes from the DragonBones reader's review (skeletal animation contract, rules 3, 10 and 31): a last frame
//! that tweens back to the first is a feature, frames of no duration before the last or starting after the
//! animation ends are refused by name, a colour key brighter than its setup is a feature held at the setup colour
//! when ignored, and a vertex with more than four bones is a feature that keeps the four heaviest when ignored.

use devtools::skel_import::dragonbones::import;
use fixed::Fx;
use serde_json::{Value, json};
use skel::{Attachment, ColorChannel, MeshVertices, SkeletonData, Timeline};

const SETUP: &str = include_str!("data/dragonbones/setup_ske.json");
const SLOTS: &str = include_str!("data/dragonbones/anim_slots_ske.json");
const MESH: &str = include_str!("data/dragonbones/mesh_ske.json");

fn size(path: &str) -> Option<(u32, u32)> {
    Some(if path == "parts/body" {
        (16, 40)
    } else {
        (20, 10)
    })
}

fn with(text: &str, edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(text).expect("json");
    edit(&mut v);
    v.to_string()
}

fn moving(frames: Value) -> String {
    with(SETUP, |v| {
        v["armature"][0]["animation"] = json!([{"name": "m", "duration": 10, "bone": [{"name": "hip", "translateFrame": frames}]}]);
    })
}

fn error(text: &str) -> String {
    import(text, "hero", "0.5", &[], &size)
        .expect_err("refused")
        .to_string()
}

fn read(text: &str, name: &str, ignore: &str) -> SkeletonData {
    let imported = import(text, name, "0.5", &[ignore.to_string()], &size).expect("imports");
    assert_eq!(imported.warnings.len(), 1, "{:?}", imported.warnings);
    SkeletonData::from_json(&imported.json, &|_| true).expect("valid")
}

#[test]
fn a_last_frame_that_tweens_is_a_feature() {
    let text = moving(json!([
        {"duration": 5, "tweenEasing": 0, "x": 0},
        {"duration": 5, "tweenEasing": 0, "x": 10}
    ]));
    let err = error(&text);
    assert!(
        err.contains("unsupported: tweens from the last frame to the first ("),
        "{err}"
    );
    let data = read(&text, "hero", "tweens from the last frame to the first");
    let keys = data.animations[0].timelines.iter().find_map(|t| match t {
        Timeline::Bone { keys, .. } => Some(
            keys.iter()
                .map(|k| (k.time_us, k.value))
                .collect::<Vec<_>>(),
        ),
        _ => None,
    });
    // Held at 10 (5 px at half scale) from the last frame to the end.
    assert_eq!(keys.expect("keys"), [(0, 0), (166_667, 5 * 65536)]);
    let ends = moving(json!([
        {"duration": 5, "tweenEasing": 0, "x": 0},
        {"duration": 5, "x": 10},
        {"duration": 0, "tweenEasing": 0, "x": 0}
    ]));
    import(&ends, "hero", "0.5", &[], &size).expect("a stepped or closing last frame is plain");
}

#[test]
fn frames_of_no_duration_or_after_the_end_are_refused_by_name() {
    let early = moving(json!([{"duration": 0, "x": 1}, {"duration": 10, "x": 2}]));
    let err = error(&early);
    assert!(
        err.contains("animation \"m\" bone \"hip\"")
            && err.contains("a frame of no duration before the last"),
        "{err}"
    );
    let late = moving(json!([{"duration": 8}, {"duration": 8}, {"duration": 0}]));
    let err = error(&late);
    assert!(
        err.contains("animation \"m\" bone \"hip\"")
            && err.contains("starts after the animation ends"),
        "{err}"
    );
}

#[test]
fn a_colour_key_brighter_than_its_setup_is_a_feature() {
    let text = with(SLOTS, |v| {
        v["armature"][0]["animation"][0]["slot"][1]["colorFrame"][1]["value"]["rM"] = json!(100)
    });
    let err = import(&text, "lamp", "0.5", &[], &|_| Some((8, 8)))
        .expect_err("refused")
        .to_string();
    assert!(
        err.contains("unsupported: colour keys brighter than the setup colour ("),
        "{err}"
    );
    let imported = import(
        &text,
        "lamp",
        "0.5",
        &["colour keys brighter than the setup colour".to_string()],
        &|_| Some((8, 8)),
    )
    .expect("ignored");
    let data = SkeletonData::from_json(&imported.json, &|_| true).expect("valid");
    let red = data.animations[0].timelines.iter().find_map(|t| match t {
        Timeline::Color {
            slot: 1,
            channel: ColorChannel::R,
            keys,
        } => Some(keys.iter().map(|k| k.value).collect::<Vec<_>>()),
        _ => None,
    });
    assert_eq!(red.expect("red"), [255, 255]);
}

#[test]
fn a_vertex_of_more_than_four_bones_keeps_the_four_heaviest() {
    let text = with(MESH, |v| {
        v["armature"][0]["skin"][0]["slot"][0]["display"][0]["weights"] = json!([
            5, 1, 0.1, 2, 0.4, 1, 0.2, 2, 0.2, 1, 0.1, 1, 1, 1, 2, 1, 0.3, 2, 0.6, 1, 2, 1
        ]);
    });
    let err = import(&text, "worm", "0.5", &[], &|_| Some((8, 8)))
        .expect_err("refused")
        .to_string();
    assert!(
        err.contains("unsupported: vertices with more than four bones ("),
        "{err}"
    );
    let data = read(&text, "worm", "vertices with more than four bones");
    let mesh = data.skins[0].attachments.values().find_map(|a| match a {
        Attachment::Mesh {
            vertices: MeshVertices::Weighted(w),
            ..
        } => Some(w[0].clone()),
        _ => None,
    });
    let first = mesh.expect("a weighted mesh");
    let bones: Vec<u16> = first.iter().map(|i| i.0).collect();
    assert_eq!(bones, [2, 1, 2, 1]);
    assert_eq!(
        first.iter().map(|i| i64::from(i.2.raw())).sum::<i64>(),
        i64::from(Fx::ONE.raw())
    );
    assert!(first[0].2 > first[1].2 && first[1].2 == first[2].2 && first[2].2 > first[3].2);
}
