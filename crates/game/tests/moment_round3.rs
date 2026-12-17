//! Review round 3 (ML-12): a kept run's name tells runs apart, not only final states, and a run's game name is
//! bounded like every other part of it.

use fixed::StateHash;
use game::Inputs;
use game::moment::{
    MAX_GAME_CHARS, MomentError, MomentLink, MomentRun, MomentSource, reference_for,
};
use serde_json::json;

fn run(seed: u32) -> MomentRun {
    MomentRun {
        game: "pong".into(),
        config: json!({}),
        seed,
        launch: None,
        inputs: vec![Inputs::default(); 30],
    }
}

#[test]
fn runs_that_end_alike_get_different_names() {
    let end = StateHash::default();
    let (a, b) = (reference_for(&run(1), end), reference_for(&run(2), end));
    assert_ne!(a, b);
    assert_eq!(a, reference_for(&run(1), end));
    assert!(a.starts_with("pong-0000000000000000-30-"), "{a}");
    let long = MomentRun {
        game: "x".repeat(MAX_GAME_CHARS),
        ..run(1)
    };
    let name = reference_for(&long, end);
    let link = MomentLink {
        tick: 0,
        end,
        source: MomentSource::File(name),
    };
    assert!(link.to_fragment().is_ok());
}

#[test]
fn a_long_game_name_is_refused() {
    let long = "g".repeat(MAX_GAME_CHARS + 1);
    let text = json!({"game": long, "config": {}, "seed": 1, "inputs": []}).to_string();
    assert!(matches!(
        MomentRun::from_json(&text),
        Err(MomentError::TooLarge {
            what: "game name",
            ..
        })
    ));
    let replay = json!({
        "version": 1, "game": long, "config": {}, "seed": 1,
        "inputs": [], "hashes": [], "events": [],
    });
    assert!(matches!(
        MomentRun::from_json(&replay.to_string()),
        Err(MomentError::TooLarge {
            what: "game name",
            ..
        })
    ));
    let inline = MomentLink {
        tick: 0,
        end: StateHash::default(),
        source: MomentSource::Run(MomentRun {
            game: long,
            ..run(1)
        }),
    };
    assert!(matches!(
        inline.to_fragment(),
        Err(MomentError::TooLarge {
            what: "game name",
            ..
        })
    ));
}
