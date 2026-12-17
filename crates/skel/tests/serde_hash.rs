//! The round-trip and refusal half of skeletal animation contract test 21 (rule 26), on fixtures without a
//! game. The registry is process-wide and tests run in parallel, so every test registers
//! skeletons under names of its own.

use fixed::Fx;
use skel::conformance::{ik_arm, layered};
use skel::{Skeleton, SkeletonData, SkeletonId, TrackPlay, register};

fn named(mut data: SkeletonData, name: &str) -> SkeletonData {
    data.name = name.to_string();
    data
}

/// A skeleton mid-mix with owed events, a queue, a skin, an override, an IK target and a flip.
fn busy(id: SkeletonId) -> Skeleton {
    let data = id.data();
    let anim = |name: &str| data.animation(name).expect(name);
    let mut sk = Skeleton::new(id, 7, 60, 0);
    sk.set(
        0,
        anim("walk"),
        TrackPlay {
            looping: true,
            ..TrackPlay::default()
        },
    );
    sk.advance(20, &mut Vec::new());
    sk.set(
        0,
        anim("idle"),
        TrackPlay {
            mix_ticks: 10,
            ..TrackPlay::default()
        },
    );
    sk.queue(
        0,
        anim("hurt"),
        TrackPlay {
            delay: 30,
            ..TrackPlay::default()
        },
    );
    sk.set(
        1,
        anim("aim"),
        TrackPlay {
            blend: skel::Blend::Add,
            weight: Fx(32768),
            ..TrackPlay::default()
        },
    );
    sk.set_skins(&[data.skin("armor").expect("armor")]);
    sk.set_attachment(data.slot("head").expect("head"), Some("head_hurt"));
    sk.set_flip(true, false);
    sk
}

#[test]
fn a_skeleton_round_trips_through_json() {
    let id = SkeletonId::leak(named(layered(), "serde-round-trip"));
    register(id);
    let sk = busy(id);
    let json = serde_json::to_value(&sk).expect("serializes");
    let bones = json["bones"].as_object().expect("bones");
    assert_eq!(bones.len(), id.data().bones.len());
    let pose = sk.pose();
    let arm = id.data().bone("arm").expect("arm");
    assert_eq!(json["bones"]["arm"]["x"], pose.bones[arm.index()].tx.raw());
    assert_eq!(json["tracks"][0]["previous"]["animation"], "walk");
    assert_eq!(json["tracks"][0]["current"]["start_events_owed"], true);
    let back: Skeleton = serde_json::from_value(json.clone()).expect("reads back");
    assert_eq!(back, sk);
    assert_eq!(serde_json::to_value(&back).expect("again"), json);
    // Registering again changes nothing.
    register(id);
    register(SkeletonId::leak(named(layered(), "serde-round-trip")));
    assert_eq!(
        serde_json::from_value::<Skeleton>(json).expect("still one"),
        sk
    );
}

#[test]
fn unknown_names_are_refused() {
    let id = SkeletonId::leak(named(layered(), "serde-refusals"));
    register(id);
    let json = serde_json::to_value(busy(id)).expect("serializes");
    let refused = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut j = json.clone();
        edit(&mut j);
        serde_json::from_value::<Skeleton>(j)
            .expect_err("refused")
            .to_string()
    };
    let e = refused(&|j| j["skeleton"] = "serde-never-registered".into());
    assert!(e.contains("serde-never-registered"), "{e}");
    let e = refused(&|j| j["skins"][0] = "cape".into());
    assert!(e.contains("cape"), "{e}");
    let e = refused(&|j| j["tracks"][0]["current"]["animation"] = "dance".into());
    assert!(e.contains("dance"), "{e}");
    let e = refused(&|j| j["overrides"][0][0] = "tail".into());
    assert!(e.contains("tail"), "{e}");
    let e = refused(&|j| j["ik_targets"] = serde_json::json!([null]));
    assert!(e.contains("IK"), "{e}");
    refused(&|j| j["extra"] = 1.into());
}

#[test]
fn fingerprints_choose_among_registered_skeletons() {
    let one = SkeletonId::leak(named(layered(), "serde-fingerprint"));
    register(one);
    let mut json = serde_json::to_value(Skeleton::new(one, 0, 60, 0)).expect("serializes");
    json["fingerprint"] = 12345.into();
    let loaded: Skeleton =
        serde_json::from_value(json.clone()).expect("the one of that name loads");
    assert_eq!(loaded.data(), one);
    // A second, different skeleton of the same name: the exact fingerprint still loads, a stranger is refused.
    let mut other = named(layered(), "serde-fingerprint");
    other.bones[1].setup.x = Fx(65536);
    other.fingerprint ^= 1;
    let two = SkeletonId::leak(other);
    register(two);
    let e = serde_json::from_value::<Skeleton>(json)
        .expect_err("ambiguous")
        .to_string();
    assert!(e.contains("serde-fingerprint"), "{e}");
    let exact = serde_json::to_value(Skeleton::new(two, 0, 60, 0)).expect("serializes");
    assert_eq!(
        serde_json::from_value::<Skeleton>(exact)
            .expect("exact")
            .data(),
        two
    );
}

#[test]
fn bound_and_unbound_register_apart() {
    let unbound = named(ik_arm(), "serde-binding");
    let mut bound = unbound.clone();
    static ATLAS: game::Atlas = game::Atlas {
        pages: &[],
        rects: &[game::AtlasRect::new(0, 0, 0, 1, 1)],
        sprites: &[game::AtlasSprite::new("arm", 0, 1)],
    };
    bound.bind(&|_| ATLAS.sprite("arm")).expect("binds");
    assert_ne!(bound.fingerprint, unbound.fingerprint);
    let (a, b) = (SkeletonId::leak(unbound), SkeletonId::leak(bound));
    register(a);
    register(b);
    for id in [a, b] {
        let json = serde_json::to_value(Skeleton::new(id, 0, 60, 0)).expect("serializes");
        assert_eq!(
            serde_json::from_value::<Skeleton>(json)
                .expect("exact")
                .data(),
            id
        );
    }
}
