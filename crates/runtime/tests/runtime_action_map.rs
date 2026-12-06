//! The action map reached through the runtime crate.

use runtime::bindings::{Action, ActionMap, BindingsError, InputSource};
use winit::keyboard::KeyCode;

#[test]
fn the_default_map_binds_left_shift_to_player_ones_action_and_run() {
    let map = ActionMap::default();
    let shift = InputSource::Key(KeyCode::ShiftLeft);
    assert!(map.sources(0, Action::Action).contains(&shift));
    assert!(map.sources(0, Action::Run).contains(&shift));
}

#[test]
fn a_deadzone_outside_zero_to_one_is_rejected() {
    assert!(matches!(
        ActionMap::from_json(r#"{"deadzone":1.5,"players":[{}]}"#),
        Err(BindingsError::InvalidDeadzone(_))
    ));
}

#[test]
fn the_default_map_survives_a_json_round_trip() {
    let map = ActionMap::default();
    assert_eq!(ActionMap::from_json(&map.to_json().unwrap()).unwrap(), map);
}
