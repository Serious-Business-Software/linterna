//! Skeletal animation contract test 6 (rule 5), animations: one case per refusal, each naming its item, and random
//! edits of a fixture's JSON never panic.

use proptest::prelude::*;
use skel::conformance::{ik_arm, layered, weighted};
use skel::{Key, SkelError, SkeletonData, Timeline};

fn any(_: &str) -> bool {
    true
}

fn refused(data: &SkeletonData, item: &str, reason: &str) {
    match SkeletonData::from_json(&data.to_json(), &any) {
        Err(SkelError::Invalid { item: i, reason: r }) => {
            assert!(
                i.contains(item) && r.contains(reason),
                "expected {item:?} / {reason:?}, got {i:?}: {r:?}"
            );
        }
        other => panic!("expected {item:?} / {reason:?} to be refused, got {other:?}"),
    }
}

fn timeline<'a>(data: &'a mut SkeletonData, anim: &str, i: usize) -> &'a mut Timeline {
    let a = data
        .animations
        .iter_mut()
        .find(|a| a.name == anim)
        .expect("animation");
    &mut a.timelines[i]
}

#[test]
fn animations() {
    let mut d = layered();
    if let Timeline::Bone { keys, .. } = timeline(&mut d, "walk", 0) {
        keys[1].time_us = 0;
    }
    refused(&d, "animation walk timeline 0", "strictly increasing");
    let mut d = layered();
    if let Timeline::Bone { keys, .. } = timeline(&mut d, "walk", 0) {
        keys[2].time_us = 1_000_001;
    }
    refused(
        &d,
        "animation walk timeline 0",
        "past the animation's duration",
    );
    let mut d = layered();
    d.animations[0].duration_us = 3_600_000_001;
    refused(&d, "animation aim", "longer than an hour");
    let mut d = layered();
    let key = Key {
        time_us: 0,
        value: 0,
        curve: skel::Curve::Linear,
    };
    let many: Vec<Key> = (0..1025)
        .map(|t| Key {
            time_us: t,
            ..key.clone()
        })
        .collect();
    d.animations[0].duration_us = 2000;
    d.animations[0].timelines[0] = Timeline::Bone {
        bone: 1,
        channel: skel::BoneChannel::X,
        keys: many,
    };
    refused(&d, "animation aim timeline 0", "more than 1024");
    let mut d = layered();
    let one = d.animations[0].timelines[0].clone();
    d.animations[0].timelines = vec![one; 1025];
    refused(&d, "animation aim", "more than 1024");
    let mut d = layered();
    if let Timeline::Bone { bone, .. } = timeline(&mut d, "walk", 0) {
        *bone = 9;
    }
    refused(&d, "animation walk timeline 0", "bone 9");
    let mut d = layered();
    if let Timeline::Color { keys, .. } = timeline(&mut d, "hurt", 1) {
        keys[0].value = 256;
    }
    refused(&d, "animation hurt timeline 1", "outside 0..=255");
    let mut d = layered();
    if let Timeline::DrawOrder { keys } = timeline(&mut d, "hurt", 3) {
        keys[0].1 = Some(vec![0, 4, 1, 2, 3, 3]);
    }
    refused(&d, "animation hurt timeline 3", "every slot exactly once");
    let mut d = layered();
    if let Timeline::Event { keys } = timeline(&mut d, "hurt", 4) {
        keys[0].1 = 2;
    }
    refused(&d, "animation hurt timeline 4", "event 2");
    let mut d = layered();
    if let Timeline::Attachment { slot, .. } = timeline(&mut d, "hurt", 0) {
        *slot = 6;
    }
    refused(&d, "animation hurt timeline 0", "slot 6");
}

#[test]
fn deforms_and_ik_keys() {
    let mut d = ik_arm();
    if let Timeline::IkMix { constraint, .. } = timeline(&mut d, "relax", 0) {
        *constraint = 2;
    }
    refused(&d, "animation relax timeline 0", "ik constraint 2");
    let mut d = weighted();
    if let Timeline::Deform { keys, .. } = timeline(&mut d, "bend", 1) {
        keys[1].offsets.pop();
    }
    refused(&d, "animation bend timeline 1", "2 offsets for 3 vertices");
    let mut d = weighted();
    if let Timeline::Deform { attachment, .. } = timeline(&mut d, "bend", 1) {
        *attachment = "hat".into();
    }
    refused(&d, "animation bend timeline 1", "no mesh \"hat\"");
    let mut d = weighted();
    if let Timeline::Deform { skin, .. } = timeline(&mut d, "bend", 1) {
        *skin = 1;
    }
    refused(&d, "animation bend timeline 1", "skin 1");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn random_edits_never_panic(at in 0usize..8000, byte in 0u8..128, cut in 0usize..12000) {
        let mut text = layered().to_json().into_bytes();
        let i = at % text.len();
        text[i] = byte;
        let text = String::from_utf8_lossy(&text).to_string();
        let _ = SkeletonData::from_json(&text, &any);
        let end = cut.min(text.len());
        let _ = SkeletonData::from_json(&text[..text.floor_char_boundary(end)], &any);
    }
}
