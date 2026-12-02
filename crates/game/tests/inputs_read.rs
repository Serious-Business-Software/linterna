//! `Inputs` is read with one to four players and optional fields, and always written whole.

use game::{Inputs, PlayerInput};
use serde_json::json;

fn read(v: serde_json::Value) -> Result<Inputs, serde_json::Error> {
    serde_json::from_value(v)
}

#[test]
fn one_to_four_players_with_optional_fields() {
    let one = read(json!({"players": [{"axis": [0, 1]}]})).unwrap();
    let mut expected = Inputs::default();
    expected.players[0].axis = [0, 1];
    assert_eq!(one, expected);
    let two = read(json!({"players": [{}, {"buttons": 2}]})).unwrap();
    assert_eq!(two.players[0], PlayerInput::default());
    assert_eq!(
        two.players[1],
        PlayerInput {
            axis: [0, 0],
            buttons: 2
        }
    );
    let four = read(json!({"players": [{}, {}, {}, {"axis": [-1, 0], "buttons": 1}]})).unwrap();
    assert_eq!(
        four.players[3],
        PlayerInput {
            axis: [-1, 0],
            buttons: 1
        }
    );
}

#[test]
fn zero_or_five_players_are_errors() {
    let e = read(json!({"players": []})).unwrap_err();
    assert!(e.to_string().contains("1 to 4"), "{e}");
    let e = read(json!({"players": [{}, {}, {}, {}, {}]})).unwrap_err();
    assert!(e.to_string().contains("1 to 4"), "{e}");
    assert!(read(json!({"players": [{"axis": [0]}]})).is_err());
    assert!(read(json!({"players": 7})).is_err());
}

#[test]
fn writing_is_unchanged() {
    let mut i = Inputs::default();
    i.players[0].axis = [0, 1];
    let idle = json!({"axis": [0, 0], "buttons": 0});
    assert_eq!(
        serde_json::to_value(i).unwrap(),
        json!({"players": [{"axis": [0, 1], "buttons": 0}, idle, idle, idle]})
    );
}

#[test]
fn the_schema_allows_one_to_four_players_with_optional_fields() {
    let schema = serde_json::to_value(schemars::schema_for!(Inputs)).unwrap();
    let players = &schema["properties"]["players"];
    assert_eq!(players["type"], "array", "{schema}");
    assert_eq!(
        (players["minItems"].as_u64(), players["maxItems"].as_u64()),
        (Some(1), Some(4))
    );
    let player = &schema["$defs"]["PlayerInput"];
    let required = player
        .get("required")
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default();
    assert!(required.is_empty(), "{player}");
}
