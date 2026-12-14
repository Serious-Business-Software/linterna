//! Rollback netcode conformance tests 1 to 3: `Inputs::net` is absent locally, round-trips and clamps
//! canonically, and `connected`, `pointer` and `ui_player` read local and online inputs.

use std::path::Path;

use fixed::{Fx, WorldPos};
use game::{Inputs, MouseInput, NetInputs, UiAction, WidgetId};
use serde_json::{Value, json};

const REPLAY_AND_SHELL_FILES: [&str; 10] = [
    "fixtures/input-contract/lantern-replay.json",
    "fixtures/input-contract/lantern-short-replay.json",
    "fixtures/input-contract/pong-replay.json",
    "fixtures/input-contract/pong-short-replay.json",
    "fixtures/input-contract/lantern-shell.json",
    "fixtures/input-contract/pong-shell.json",
    "crates/app/tests/data/physics-baseline-lantern.json",
    "crates/app/tests/data/physics-baseline-pong.json",
    "crates/lantern/tests/data/shift_run.json",
    "crates/teatime/replays/tour.json",
];

const LIST_FILES: [&str; 7] = [
    "fixtures/input-contract/catch-up.json",
    "fixtures/input-contract/named-bindings.json",
    "fixtures/input-contract/pad-slots.json",
    "fixtures/input-contract/quantization.json",
    "fixtures/input-contract/recording-aim.json",
    "fixtures/input-contract/same-batches.json",
    "fixtures/input-contract/tap.json",
];

fn contains_net_key(value: &Value) -> bool {
    match value {
        Value::Object(map) => map.contains_key("net") || map.values().any(contains_net_key),
        Value::Array(items) => items.iter().any(contains_net_key),
        _ => false,
    }
}

fn check_local_inputs(label: &str, inputs: &[Inputs]) {
    assert!(!inputs.is_empty(), "{label}: expected at least one input");
    assert!(
        inputs.iter().all(|i| i.net.is_none()),
        "{label}: local inputs must have net == None"
    );
    let json_text = serde_json::to_string(inputs).unwrap();
    let value: Value = serde_json::from_str(&json_text).unwrap();
    assert!(
        !contains_net_key(&value),
        "{label}: re-serialized JSON must not contain a net key"
    );
    let reparsed: Vec<Inputs> = serde_json::from_str(&json_text).unwrap();
    assert_eq!(reparsed, inputs, "{label}: round-trip mismatch");
}

#[test]
fn net_inputs_are_absent_locally() {
    assert_eq!(Inputs::default().net, None);

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

    for rel in REPLAY_AND_SHELL_FILES {
        let path = root.join(rel);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("missing or unreadable fixture {rel}: {e}"));
        let value: Value =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("invalid JSON in {rel}: {e}"));
        let raw_inputs = value
            .get("inputs")
            .unwrap_or_else(|| panic!("{rel}: missing inputs array"))
            .clone();
        let inputs: Vec<Inputs> = serde_json::from_value(raw_inputs)
            .unwrap_or_else(|e| panic!("{rel}: failed to parse inputs: {e}"));
        check_local_inputs(rel, &inputs);
    }

    for rel in LIST_FILES {
        let path = root.join(rel);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("missing or unreadable fixture {rel}: {e}"));
        let inputs: Vec<Inputs> = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("{rel}: failed to parse inputs list: {e}"));
        check_local_inputs(rel, &inputs);
    }
}

#[test]
fn net_inputs_round_trip_and_clamp() {
    let pointer_a = MouseInput {
        pos: WorldPos::from_units(Fx::from_int(12), Fx::from_int(-4)),
        buttons: 1,
        wheel: 2,
    };
    let pointer_b = MouseInput {
        pos: WorldPos::from_units(Fx::from_int(-30), Fx::from_int(8)),
        buttons: 4,
        wheel: -1,
    };
    let inputs = Inputs {
        ui: Some(UiAction::Activate(WidgetId(7))),
        net: Some(NetInputs {
            present: 0b0101,
            ui_player: 2,
            pointers: [Some(pointer_a), None, Some(pointer_b), None],
        }),
        ..Inputs::default()
    };

    let text = serde_json::to_string(&inputs).unwrap();
    let reparsed: Inputs = serde_json::from_str(&text).unwrap();
    assert_eq!(reparsed, inputs);

    // Pointers are omitted from JSON when every entry is None.
    let no_ptr = Inputs {
        net: Some(NetInputs {
            present: 0b0011,
            ui_player: 0,
            pointers: [None; 4],
        }),
        ..Inputs::default()
    };
    let no_ptr_value = serde_json::to_value(no_ptr).unwrap();
    assert!(
        no_ptr_value["net"].get("pointers").is_none(),
        "empty pointers should be skipped: {no_ptr_value}"
    );
    assert_eq!(
        serde_json::from_value::<Inputs>(no_ptr_value).unwrap(),
        no_ptr
    );

    // Clamping masks present, rebases pointers, and canonicalizes ui_player.
    let unbased = MouseInput {
        pos: WorldPos {
            chunk: [0, 0],
            local: [Fx::from_int(1025), Fx::from_int(-1)],
        },
        buttons: 3,
        wheel: 5,
    };
    let rebased = unbased.clamped();
    assert_ne!(unbased.pos, rebased.pos);

    let with_ui_valid = Inputs {
        ui: Some(UiAction::Back),
        net: Some(NetInputs {
            present: 0b1111_0101,
            ui_player: 3,
            pointers: [Some(unbased), None, None, Some(unbased)],
        }),
        ..Inputs::default()
    }
    .clamped();
    assert_eq!(
        with_ui_valid.net,
        Some(NetInputs {
            present: 0b0101,
            ui_player: 3,
            pointers: [Some(rebased), None, None, Some(rebased)],
        })
    );

    let out_of_range = Inputs {
        ui: Some(UiAction::Back),
        net: Some(NetInputs {
            present: 0xFF,
            ui_player: 4,
            pointers: [None; 4],
        }),
        ..Inputs::default()
    }
    .clamped();
    assert_eq!(out_of_range.net.unwrap().present, 0b1111);
    assert_eq!(out_of_range.net.unwrap().ui_player, 0);

    let without_ui = Inputs {
        ui: None,
        net: Some(NetInputs {
            present: 0b0011,
            ui_player: 2,
            pointers: [None; 4],
        }),
        ..Inputs::default()
    }
    .clamped();
    assert_eq!(without_ui.net.unwrap().ui_player, 0);

    // Unknown fields inside net are rejected.
    let bad = json!({
        "players": [{}],
        "net": {"present": 1, "extra": true}
    });
    assert!(serde_json::from_value::<Inputs>(bad).is_err());

    assert_eq!(
        game::input::canonical_aim(Some([-32768, 5])),
        Some([-32767, 5])
    );
    assert_eq!(game::input::canonical_aim(Some([0, 0])), None);
}

#[test]
fn connected_pointer_and_ui_player_read_local_and_online() {
    let local_mouse = MouseInput {
        pos: WorldPos::from_units(Fx::from_int(5), Fx::from_int(6)),
        buttons: 1,
        wheel: 0,
    };
    let local = Inputs {
        mouse: Some(local_mouse),
        ui: Some(UiAction::Back),
        ..Inputs::default()
    };
    for slot in 0..4 {
        assert!(
            local.connected(slot),
            "slot {slot} should be connected locally"
        );
    }
    assert!(local.connected(4), "local connected is true for every slot");
    assert_eq!(local.pointer(0), Some(local_mouse));
    for slot in 1..6 {
        assert_eq!(local.pointer(slot), None);
    }
    assert_eq!(local.ui_player(), 0);

    let p0 = MouseInput {
        pos: WorldPos::from_units(Fx::from_int(1), Fx::from_int(2)),
        buttons: 1,
        wheel: 0,
    };
    let p2 = MouseInput {
        pos: WorldPos::from_units(Fx::from_int(3), Fx::from_int(4)),
        buttons: 2,
        wheel: -1,
    };
    let online = Inputs {
        mouse: Some(local_mouse),
        ui: Some(UiAction::Back),
        net: Some(NetInputs {
            present: 0b0101,
            ui_player: 2,
            pointers: [Some(p0), None, Some(p2), None],
        }),
        ..Inputs::default()
    };
    assert!(online.connected(0));
    assert!(!online.connected(1));
    assert!(online.connected(2));
    assert!(!online.connected(3));
    assert!(!online.connected(4));
    assert!(!online.connected(99));
    assert_eq!(online.pointer(0), Some(p0));
    assert_eq!(online.pointer(1), None);
    assert_eq!(online.pointer(2), Some(p2));
    assert_eq!(online.pointer(3), None);
    assert_eq!(online.pointer(4), None);
    assert_eq!(online.ui_player(), 2);
}
