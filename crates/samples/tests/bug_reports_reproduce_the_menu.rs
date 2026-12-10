//! Conformance test 39 of the UI toolkit contract: an F9 bug report taken with the tactics sample's bag open (a
//! modal) and an item picked up reproduces the `UiState` and the hash when its replay is loaded and re-run.

use linterna::game::replay::{load_game_replay, verify};
use linterna::prelude::*;
use samples::tactics::*;
use std::path::PathBuf;

fn act(s: &mut Session<Tactics>, action: UiAction) {
    s.step(&Inputs {
        ui: Some(action),
        ..Inputs::default()
    });
    assert_eq!(s.ui_rejection(), None, "{action:?}");
}

#[test]
fn bug_reports_reproduce_the_menu() {
    let mut s = Session::new(TacticsConfig::default(), 3, 30).unwrap();
    act(&mut s, UiAction::Activate(pick(1)));
    act(&mut s, UiAction::Activate(ITEMS));
    act(&mut s, UiAction::Focus(bag_slot(1)));
    act(&mut s, UiAction::Activate(bag_slot(1)));
    // Idle ticks after the last action, as a player looks at the screen before pressing F9.
    for _ in 0..5 {
        s.step(&Inputs::default());
    }
    let tree = UiTree::of::<Tactics>(s.state());
    assert!(s.state().bag_open);
    assert_eq!(tree.held(), Some(bag_slot(1)));
    assert_eq!(tree.focus(), Some(bag_slot(1)));

    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bug_reports_reproduce_the_menu");
    let _ = std::fs::remove_dir_all(&dir);
    let folder = linterna::runtime::bug_report::write(&s, &dir, None).unwrap();
    let text = std::fs::read_to_string(folder.join("replay.json")).unwrap();
    let replay = load_game_replay(&text).unwrap();
    assert_eq!(verify::<Tactics>(&replay).unwrap(), None);

    let mut again = Session::<Tactics>::from_json(replay.config.clone(), replay.seed, 30).unwrap();
    for inputs in &replay.inputs {
        again.step(inputs);
    }
    assert_eq!(again.tick_index(), s.tick_index());
    assert_eq!(again.state().ui, s.state().ui);
    assert_eq!(again.hash(), s.hash());
    let state = std::fs::read_to_string(folder.join("state.json")).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&state).unwrap();
    assert_eq!(saved, again.state_json().unwrap());
    assert_eq!(saved["ui"]["held"], bag_slot(1).0);
}
