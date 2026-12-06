//! Data-driven key, mouse, and gamepad action bindings.

use app::bindings::{Action, ActionMap, BindingsError, InputSource, MouseButton, PadButton};
use winit::keyboard::KeyCode;

#[test]
fn default_bindings_match_pong_controls() {
    let map = ActionMap::default();
    assert!(
        map.sources(0, Action::MoveUp)
            .contains(&InputSource::Key(KeyCode::KeyW))
    );
    assert!(
        map.sources(0, Action::MoveDown)
            .contains(&InputSource::Key(KeyCode::KeyS))
    );
    assert!(
        map.sources(0, Action::Start)
            .contains(&InputSource::Key(KeyCode::Space))
    );

    assert!(
        map.sources(1, Action::MoveUp)
            .contains(&InputSource::Key(KeyCode::ArrowUp))
    );
    assert!(
        map.sources(1, Action::MoveDown)
            .contains(&InputSource::Key(KeyCode::ArrowDown))
    );
    assert!(
        map.sources(1, Action::Start)
            .contains(&InputSource::Key(KeyCode::Enter))
    );
    assert!(
        map.sources(1, Action::Start)
            .contains(&InputSource::Key(KeyCode::NumpadEnter))
    );
}

#[test]
fn config_json_round_trips_and_overrides_bindings() {
    let json = r#"{
        "deadzone": 0.3,
        "players": [
            {
                "move_up": ["key:KeyI"],
                "move_down": ["key:KeyK"],
                "action": ["mouse:Left", "pad:South"]
            }
        ]
    }"#;
    let map = ActionMap::from_json(json).unwrap();
    assert!((map.deadzone() - 0.3).abs() < 1e-6);
    assert_eq!(
        map.sources(0, Action::MoveUp),
        &[InputSource::Key(KeyCode::KeyI)]
    );
    assert_eq!(
        map.sources(0, Action::MoveDown),
        &[InputSource::Key(KeyCode::KeyK)]
    );
    assert!(
        map.sources(0, Action::Action)
            .contains(&InputSource::Mouse(MouseButton::Left))
    );
    assert!(
        map.sources(0, Action::Action)
            .contains(&InputSource::Pad(PadButton::South))
    );

    let round_trip = ActionMap::from_json(&map.to_json().unwrap()).unwrap();
    assert_eq!(round_trip, map);
}

#[test]
fn rebind_replaces_action_sources_and_rejects_out_of_range_player() {
    let mut map = ActionMap::default();
    map.rebind(0, Action::MoveUp, vec![InputSource::Key(KeyCode::KeyU)])
        .unwrap();
    assert_eq!(
        map.sources(0, Action::MoveUp),
        &[InputSource::Key(KeyCode::KeyU)]
    );

    let err = map.rebind(4, Action::MoveUp, vec![]).unwrap_err();
    assert!(
        matches!(err, BindingsError::InvalidPlayer { player: 4 }),
        "{err:?}"
    );
}

#[test]
fn malformed_tokens_unknown_fields_and_bad_deadzone_error() {
    let bad_token =
        ActionMap::from_json(r#"{"players":[{"move_up":["key:NotAKey"]}]}"#).unwrap_err();
    assert!(bad_token.to_string().contains("NotAKey"), "{bad_token}");

    let extra_field = ActionMap::from_json(r#"{"extra":1,"players":[{}]}"#).unwrap_err();
    assert!(extra_field.to_string().contains("extra"), "{extra_field}");

    let zero_players = ActionMap::from_json(r#"{"players":[]}"#).unwrap_err();
    assert!(
        zero_players.to_string().contains("1 to 4"),
        "{zero_players}"
    );

    let five_players = ActionMap::from_json(r#"{"players":[{},{},{},{},{}]}"#).unwrap_err();
    assert!(
        five_players.to_string().contains("1 to 4"),
        "{five_players}"
    );

    let high_dz = ActionMap::from_json(r#"{"deadzone":1.5,"players":[{}]}"#).unwrap_err();
    assert!(
        matches!(high_dz, BindingsError::InvalidDeadzone(_)),
        "{high_dz:?}"
    );

    let neg_dz = ActionMap::from_json(r#"{"deadzone":-0.1,"players":[{}]}"#).unwrap_err();
    assert!(
        matches!(neg_dz, BindingsError::InvalidDeadzone(_)),
        "{neg_dz:?}"
    );
}
