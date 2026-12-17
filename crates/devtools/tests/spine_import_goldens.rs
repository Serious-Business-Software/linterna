//! The Spine fixtures' pose goldens and the fuzz half of rule 32 (skeletal animation contract, tests 27 and 29 for
//! Spine): every imported fixture runs SK-12b's golden script and matches the hashes committed beside it in
//! `data/spine/goldens.json`, and truncated or mutated exports never panic the reader or the validator.

use devtools::skel_import::spine::import;
use proptest::prelude::*;
use skel::conformance::goldens::run;
use skel::{SkeletonData, SkeletonId};
use std::collections::BTreeMap;

/// Each fixture with its name and asset scale.
const FIXTURES: [(&str, &str, &str); 6] = [
    ("setup", include_str!("data/spine/setup.json"), "0.5"),
    ("skins", include_str!("data/spine/skins.json"), "2"),
    ("mesh", include_str!("data/spine/mesh.json"), "1"),
    (
        "anim_bones",
        include_str!("data/spine/anim_bones.json"),
        "2",
    ),
    (
        "anim_slots",
        include_str!("data/spine/anim_slots.json"),
        "1",
    ),
    (
        "anim_order",
        include_str!("data/spine/anim_order.json"),
        "1",
    ),
];

#[test]
fn imported_fixtures_match_their_pose_goldens() {
    let mut actual = BTreeMap::new();
    for (name, text, scale) in FIXTURES {
        let json = import(text, name, scale, &[]).expect("imports").json;
        let data = SkeletonData::from_json(&json, &|_| true).expect("valid");
        actual.insert(name.to_string(), run(SkeletonId::leak(data)));
    }
    let expected: BTreeMap<String, Vec<String>> =
        serde_json::from_str(include_str!("data/spine/goldens.json")).expect("goldens");
    assert_eq!(
        serde_json::to_string(&actual).expect("json"),
        serde_json::to_string(&expected).expect("json")
    );
    for hashes in expected.values() {
        assert!(hashes.len() >= 9, "every fixture runs at least 80 ticks");
    }
}

/// Imports `text` and, when that succeeds, validates the result; neither may panic.
fn survives(text: &str) {
    if let Ok(imported) = import(text, "fuzz", "1.5", &[]) {
        let _ = SkeletonData::from_json(&imported.json, &|_| true);
    }
}

proptest! {
    #[test]
    fn truncated_exports_never_panic(fixture in 0..FIXTURES.len(), cut in 0.0f64..1.0) {
        let text = FIXTURES[fixture].1;
        let mut at = (text.len() as f64 * cut) as usize;
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        survives(&text[..at]);
    }

    #[test]
    fn mutated_exports_never_panic(
        fixture in 0..FIXTURES.len(),
        edits in prop::collection::vec((0.0f64..1.0, prop::sample::select(vec!['0', '9', '-', '.', 'e', '"', ',', '[', ']', '{', '}', ' ', 'n', '1'])), 1..6),
    ) {
        let mut bytes: Vec<char> = FIXTURES[fixture].1.chars().collect();
        for (at, c) in edits {
            let i = ((bytes.len() as f64) * at) as usize;
            let last = bytes.len() - 1;
            bytes[i.min(last)] = c;
        }
        survives(&bytes.into_iter().collect::<String>());
    }
}
