//! Recorded mouse inputs: serialization compatibility, rebasing, replay verification, and unknown-field rejection.

mod toy;

use fixed::{Fx, WorldPos};
use game::replay::{load_game_replay, verify};
use game::session::Session;
use game::{Inputs, MouseInput, mouse_buttons};
use serde_json::json;
use toy::{Toy, ToyConfig};

#[test]
fn mouse_round_trips_and_defaults_omit_field() {
    let default_val = serde_json::to_value(Inputs::default()).unwrap();
    assert!(default_val.get("mouse").is_none(), "{default_val}");

    let mouse = MouseInput {
        pos: WorldPos::from_units(Fx::from_int(3), Fx::from_int(-2)),
        buttons: mouse_buttons::LEFT | mouse_buttons::RIGHT,
        wheel: -3,
    };
    let with_mouse = Inputs {
        mouse: Some(mouse),
        ..Inputs::default()
    };
    let serialized = serde_json::to_value(with_mouse).unwrap();
    assert!(serialized.get("mouse").is_some(), "{serialized}");
    let back: Inputs = serde_json::from_value(serialized).unwrap();
    assert_eq!(back, with_mouse);

    let partial: Inputs =
        serde_json::from_value(json!({"players": [{}], "mouse": {"buttons": 1}})).unwrap();
    assert_eq!(
        partial.mouse,
        Some(MouseInput {
            pos: WorldPos::default(),
            buttons: 1,
            wheel: 0,
        })
    );

    let unbased = Inputs {
        mouse: Some(MouseInput {
            pos: WorldPos {
                chunk: [0, 0],
                local: [Fx::from_int(1025), Fx::from_int(-1)],
            },
            buttons: mouse_buttons::MIDDLE,
            wheel: 1,
        }),
        ..Inputs::default()
    };
    let clamped = unbased.clamped();
    let m = clamped.mouse.unwrap();
    assert_eq!(m.pos.chunk, [1, -1]);
    assert_eq!(m.pos.local, [Fx::from_int(1), Fx::from_int(1023)]);

    let legacy_json = json!({"players": [{"axis": [0, 1]}]});
    let legacy: Inputs = serde_json::from_value(legacy_json).unwrap();
    assert_eq!(legacy.mouse, None);
    let legacy_out = serde_json::to_value(legacy).unwrap();
    assert!(legacy_out.get("mouse").is_none(), "{legacy_out}");
}

#[test]
fn session_records_and_verifies_mouse_inputs() {
    let mut session = Session::<Toy>::new(ToyConfig { start: 0 }, 42, 10).unwrap();
    let mut expected = Vec::new();
    for t in 0..5i32 {
        let mouse = MouseInput {
            pos: WorldPos {
                chunk: [t, -t],
                local: [Fx::from_int(1025 + t), Fx::from_int(-1 - t)],
            },
            buttons: (t as u8) & 7,
            wheel: (t - 2) as i16,
        };
        let input = Inputs {
            mouse: Some(mouse),
            ..Inputs::default()
        };
        session.step(&input);
        expected.push(mouse.clamped());
    }

    let json = serde_json::to_string(&session.record()).unwrap();
    let replay = load_game_replay(&json).unwrap();
    assert_eq!(replay.inputs.len(), 5);
    for (t, exp) in expected.iter().enumerate() {
        assert_eq!(replay.inputs[t].mouse, Some(*exp));
    }
    assert_eq!(verify::<Toy>(&replay).unwrap(), None);
}

#[test]
fn unknown_mouse_field_is_rejected() {
    let err = serde_json::from_value::<Inputs>(json!({"players": [{}], "mouse": {"bttons": 1}}))
        .unwrap_err();
    assert!(err.to_string().contains("bttons"), "{err}");
}
