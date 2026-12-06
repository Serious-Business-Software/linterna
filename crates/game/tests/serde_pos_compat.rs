//! Verifies `game::serde_pos` preserves backwards-compatible JSON parsing while `MouseInput` keeps strict field checks.

use fixed::{Fx, WorldPos};
use game::Inputs;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct WrappedPos(#[serde(with = "game::serde_pos")] WorldPos);

#[test]
fn serde_pos_ignores_unknown_fields_while_mouse_input_rejects_them() {
    let wrapped: WrappedPos = serde_json::from_value(json!({
        "chunk": [1, -2],
        "local": [65536, 0],
        "extra_field": "ignored"
    }))
    .expect("WorldPos JSON with extra fields must continue to parse");
    assert_eq!(wrapped.0.chunk, [1, -2]);
    assert_eq!(wrapped.0.local, [Fx::from_int(1), Fx::ZERO]);

    let err = serde_json::from_value::<Inputs>(json!({
        "players": [{}],
        "mouse": {
            "pos": {"chunk": [0, 0], "local": [0, 0]},
            "extra_mouse_field": 1
        }
    }))
    .unwrap_err();
    assert!(err.to_string().contains("extra_mouse_field"), "{err}");
}
