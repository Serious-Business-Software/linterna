//! What typing and stepping a number store (on-demand tools contract, rules 3 to 6): a typed number is exact and inside
//! the block's bounds, and stepping moves along the slider's own steps.

use serde_json::{Value, json};
use tools::{Block, Steps, Tool};

fn block(json: Value) -> Block {
    let tool = json!({"title": "T", "game": "g", "blocks": [json]});
    Tool::parse(&tool.to_string()).unwrap().blocks.remove(0)
}

fn slider() -> (Block, Steps) {
    let json = json!({"slider": "/v", "as": "fx_raw", "min": "0.1", "max": "1", "step": "0.01"});
    let block = block(json);
    let steps = block.steps().unwrap();
    (block, steps)
}

#[test]
fn a_typed_number_is_stored_exactly() {
    let (block, steps) = slider();
    assert_eq!(block.typed("0.48"), Ok(json!(31457)));
    assert_eq!(block.typed(" 0.48 "), Ok(json!(31457)));
    assert_eq!(block.typed(".5"), Ok(json!(32768)));
    assert_eq!(block.typed("1."), Ok(json!(65536)));
    // Between steps is fine: the slider then shows the value itself.
    let between = block.typed("0.485").unwrap();
    assert_eq!(steps.step_of(&between), Ok(None));
}

#[test]
fn a_typed_number_out_of_bounds_or_misspelled_is_refused() {
    let (slider, _) = slider();
    let why = |block: &Block, text| block.typed(text).unwrap_err().to_string();
    assert_eq!(why(&slider, "0.09"), "must be at least 0.1");
    assert_eq!(why(&slider, "1.001"), "must be at most 1");
    assert!(why(&slider, "fast").contains("fast"));
    assert!(slider.typed("").is_err());
    assert!(slider.typed("-").is_err());

    let free = block(json!({"number": "/v", "as": "int"}));
    assert_eq!(free.typed("-7"), Ok(json!(-7)));
    let low = block(json!({"number": "/v", "as": "int", "min": "0"}));
    assert_eq!(why(&low, "-1"), "must be at least 0");
    assert_eq!(low.typed("1000000"), Ok(json!(1_000_000)));

    let toggle = block(json!({"toggle": "/v"}));
    assert!(toggle.typed("1").is_err());
}

#[test]
fn steps_go_from_step_to_step_and_stop_at_the_ends() {
    let (_, steps) = slider();
    let at = |k| steps.value(k);
    assert_eq!(steps.stepped(&at(38), 1), Some(39));
    assert_eq!(steps.stepped(&at(38), -10), Some(28));
    assert_eq!(steps.stepped(&at(88), 10), Some(90));
    assert_eq!(steps.stepped(&at(3), -10), Some(0));
    assert_eq!(steps.stepped(&at(90), 1), None);
    assert_eq!(steps.stepped(&at(0), -1), None);
}

#[test]
fn a_value_off_the_steps_goes_to_its_neighbours() {
    let (_, steps) = slider();
    let between = json!(31457 + 100); // over step 38, 0.48
    assert_eq!(steps.position(&between), 39);
    assert_eq!(steps.stepped(&between, 1), Some(39));
    assert_eq!(steps.stepped(&between, 2), Some(40));
    assert_eq!(steps.stepped(&between, -1), Some(38));

    let (below, above) = (json!(100), json!(70_000));
    assert_eq!((steps.position(&below), steps.position(&above)), (0, 90));
    assert_eq!(steps.stepped(&below, 1), Some(0));
    assert_eq!(steps.stepped(&below, -1), None, "it is already lower");
    assert_eq!(steps.stepped(&above, -1), Some(90));
    assert_eq!(steps.stepped(&above, 1), None, "it is already higher");
}

#[test]
fn a_number_block_steps_by_its_step_inside_its_bounds() {
    let json = json!({"number": "/v", "as": "int", "min": "0", "max": "10", "step": "4"});
    let number = block(json);
    assert_eq!(number.stepped(&json!(3), 1), Some(json!(7)));
    assert_eq!(number.stepped(&json!(7), 1), Some(json!(10)));
    assert_eq!(number.stepped(&json!(10), 1), None);
    assert_eq!(number.stepped(&json!(3), -1), Some(json!(0)));

    let tenth = block(json!({"number": "/v", "as": "fx_text", "step": "0.1"}));
    assert_eq!(tenth.stepped(&json!("0.2"), 1), Some(json!("0.3")));
    // 0.3 is stored a little high; stepping goes by the number shown, so nothing drifts.
    let raw = block(json!({"number": "/v", "as": "fx_raw", "step": "0.1"}));
    let [three, four] = ["0.3", "0.4"].map(|text| raw.typed(text).unwrap());
    assert_eq!(raw.stepped(&three, 1), Some(four));
    let bare = block(json!({"number": "/v", "as": "int"}));
    assert_eq!(bare.stepped(&json!(3), 1), None, "it has no step");
}
