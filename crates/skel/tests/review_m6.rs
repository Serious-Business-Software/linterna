//! Fixes from the M6 review (rules 4 and 26): data edited after reading gets its own fingerprint when leaked, so
//! it hashes and registers apart from the original; a save's entries take the same clamps as `TrackPlay`; a slot
//! overridden twice is refused.

use fixed::Fx;
use game::{HashState, StateHasher};
use skel::conformance::chain;
use skel::{Skeleton, SkeletonId, register};

fn hash(sk: &Skeleton) -> String {
    let mut h = StateHasher::new();
    sk.hash(&mut h);
    h.finish().to_hex()
}

#[test]
fn edited_data_gets_its_own_fingerprint() {
    let mut data = chain();
    data.name = "review-m6-edited".to_string();
    let first = SkeletonId::leak(data.clone());
    data.bones[1].setup.x = Fx(7 * 65536);
    let second = SkeletonId::leak(data);
    assert_ne!(first.data().fingerprint, second.data().fingerprint);
    assert_ne!(first, second);
    assert_ne!(
        hash(&Skeleton::new(first, 0, 60, 0)),
        hash(&Skeleton::new(second, 0, 60, 0))
    );
    register(first);
    register(second);
    for id in [first, second] {
        let json = serde_json::to_value(Skeleton::new(id, 0, 60, 0)).expect("serializes");
        let back: Skeleton = serde_json::from_value(json).expect("loads its own");
        assert_eq!(back.pose(), Skeleton::new(id, 0, 60, 0).pose());
    }
}

#[test]
fn saves_are_clamped_and_overrides_unique() {
    let mut data = skel::conformance::layered();
    data.name = "review-m6-saves".to_string();
    let id = SkeletonId::leak(data);
    register(id);
    let mut sk = Skeleton::new(id, 0, 60, 0);
    sk.set(
        0,
        id.data().animation("walk").expect("walk"),
        skel::TrackPlay::default(),
    );
    let mut json = serde_json::to_value(&sk).expect("serializes");
    json["tracks"][0]["current"]["weight"] = (10 * 65536).into();
    json["tracks"][0]["current"]["speed"] = (-65536).into();
    let back: Skeleton = serde_json::from_value(json.clone()).expect("loads");
    let again = serde_json::to_value(&back).expect("serializes");
    assert_eq!(again["tracks"][0]["current"]["weight"], 65536);
    assert_eq!(again["tracks"][0]["current"]["speed"], 0);
    json["overrides"] = serde_json::json!([["head", "head_hurt"], ["head", null]]);
    let e = serde_json::from_value::<Skeleton>(json)
        .expect_err("twice")
        .to_string();
    assert!(e.contains("head") && e.contains("twice"), "{e}");
}
