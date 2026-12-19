//! The DragonBones fixtures' pose goldens and the fuzz half of rule 32 (skeletal animation contract, tests 27 and 29
//! for DragonBones): every imported fixture runs SK-12b's golden script and matches the hashes committed beside it
//! in `data/dragonbones/goldens.json`, and truncated or mutated exports never panic the reader or the validator.

use devtools::skel_import::dragonbones::import;
use proptest::prelude::*;
use skel::conformance::goldens::run;
use skel::{SkeletonData, SkeletonId};
use std::collections::BTreeMap;

/// Each fixture with the skeleton name its armature has.
const FIXTURES: [(&str, &str, &str); 5] = [
    (
        "setup",
        "hero",
        include_str!("data/dragonbones/setup_ske.json"),
    ),
    (
        "mesh",
        "worm",
        include_str!("data/dragonbones/mesh_ske.json"),
    ),
    (
        "anim",
        "arm",
        include_str!("data/dragonbones/anim_ske.json"),
    ),
    (
        "anim_events",
        "arm",
        include_str!("data/dragonbones/anim_events_ske.json"),
    ),
    (
        "anim_slots",
        "lamp",
        include_str!("data/dragonbones/anim_slots_ske.json"),
    ),
];

/// The image sizes the fixtures' tests use.
fn size(path: &str) -> Option<(u32, u32)> {
    Some(match path {
        "parts/body" => (16, 40),
        "leg" | "head" | "head_hurt" | "hat" | "head_red" | "head_red_hurt" => (20, 10),
        _ => (8, 8),
    })
}

#[test]
fn imported_fixtures_match_their_pose_goldens() {
    let mut actual = BTreeMap::new();
    for (fixture, name, text) in FIXTURES {
        let json = import(text, name, "0.5", &[], &size).expect("imports").json;
        let data = SkeletonData::from_json(&json, &|_| true).expect("valid");
        actual.insert(fixture.to_string(), run(SkeletonId::leak(data)));
    }
    let expected: BTreeMap<String, Vec<String>> =
        serde_json::from_str(include_str!("data/dragonbones/goldens.json")).expect("goldens");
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
    if let Ok(imported) = import(text, "hero", "1.5", &[], &size) {
        let _ = SkeletonData::from_json(&imported.json, &|_| true);
    }
}

proptest! {
    #[test]
    fn truncated_exports_never_panic(fixture in 0..FIXTURES.len(), cut in 0.0f64..1.0) {
        let text = FIXTURES[fixture].2;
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
        let mut chars: Vec<char> = FIXTURES[fixture].2.chars().collect();
        for (at, c) in edits {
            let i = ((chars.len() as f64) * at) as usize;
            let last = chars.len() - 1;
            chars[i.min(last)] = c;
        }
        survives(&chars.into_iter().collect::<String>());
    }

    #[test]
    fn huge_and_odd_numbers_never_panic(fixture in 0..FIXTURES.len(), pick in 0usize..400, value in prop::sample::select(vec!["1e300", "-1e300", "4294967296", "-2147483649", "0.00000000001", "-0", "1e-300", "99999999999999999999"])) {
        let text = FIXTURES[fixture].2;
        let numbers: Vec<(usize, usize)> = text
            .char_indices()
            .filter(|(i, c)| c.is_ascii_digit() && !text[..*i].ends_with(|p: char| p.is_ascii_digit() || p == '.'))
            .map(|(i, _)| (i, text[i..].find(|c: char| !(c.is_ascii_digit() || c == '.')).map_or(text.len(), |n| i + n)))
            .collect();
        let (start, end) = numbers[pick % numbers.len()];
        survives(&format!("{}{value}{}", &text[..start], &text[end..]));
    }
}
