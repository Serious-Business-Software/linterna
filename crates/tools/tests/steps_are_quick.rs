//! A tool opens within a frame, so numbering a slider's steps tries each only where two could store the same value (on-demand
//! tools contract, rules 4 and 20).

use std::time::{Duration, Instant};
use tools::Tool;

/// A tool of `count` sliders on `form` from -`max` to `max`.
fn tool(count: usize, form: &str, max: &str, step: &str) -> String {
    let slider = |i| {
        format!(
            r#"{{"slider": "/v{i}", "as": "{form}", "min": "-{max}", "max": "{max}", "step": "{step}"}}"#
        )
    };
    let blocks: Vec<String> = (0..count).map(slider).collect();
    let blocks = blocks.join(", ");
    format!(r#"{{"title": "T", "game": "g", "blocks": [{blocks}]}}"#)
}

/// The quickest of a few, so that another program's work does not count.
fn time(text: &str) -> Duration {
    let run = |_| {
        let began = Instant::now();
        Tool::parse(text).unwrap();
        began.elapsed()
    };
    (0..5).map(run).min().unwrap()
}

#[test]
fn a_tool_full_of_long_sliders_is_as_quick_as_one_that_tries_its_steps() {
    // Each step is one 65,536th, so each is tried.
    let tried = time(&tool(1, "fx_raw", "0.0762939453125", "0.0000152587890625"));
    for form in ["fx_raw", "fx_text", "float", "int"] {
        let (max, step) = match form {
            "int" => ("15000", "3"),
            _ => ("5", "0.001"),
        };
        let long = time(&tool(32, form, max, step));
        assert!(long < tried * 4, "{form}: {long:?} against {tried:?}");
    }
}

#[test]
fn steps_that_might_store_the_same_are_still_tried() {
    // Rounded toward zero, -1/131072 and 1/131072 are both 0.
    let near_zero = tool(1, "fx_text", "0.00000762939453125", "0.0000152587890625");
    assert!(Tool::parse(&near_zero).is_err());
    // A `float` this large has no room for the ninth decimal.
    let large = r#"{"title": "T", "game": "g", "blocks": [{"slider": "/v", "as": "float", "min": "900000000",
        "max": "900000000.00003", "step": "0.00000001"}]}"#;
    assert!(Tool::parse(large).is_err());
}
