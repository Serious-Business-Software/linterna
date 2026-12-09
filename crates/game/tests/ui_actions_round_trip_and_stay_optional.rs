//! UI conformance test 1: every `UiAction` form reads and writes its fixed JSON, `ui` is omitted when `None`, and
//! files recorded before the field existed read and write byte for byte as before.

use game::replay::{GameReplay, load_game_replay};
use game::{Inputs, PlayerInput, SaveSlot, UiAction, UiText, WidgetId};
use serde_json::json;

const PONG_REPLAY: &str = include_str!("../../../fixtures/input-contract/pong-replay.json");
const LANTERN_REPLAY: &str = include_str!("../../../fixtures/input-contract/lantern-replay.json");
const PONG_SHORT: &str = include_str!("../../../fixtures/input-contract/pong-short-replay.json");
const PONG_SHELL: &str = include_str!("../../../fixtures/input-contract/pong-shell.json");
const LANTERN_SHELL: &str = include_str!("../../../fixtures/input-contract/lantern-shell.json");
const SHIFT_RUN: &str = include_str!("../../lantern/tests/data/shift_run.json");

fn text(s: &str) -> UiText {
    UiText::new(s).unwrap()
}

fn forms() -> Vec<(UiAction, &'static str)> {
    let (a, b) = (WidgetId(7), WidgetId(9));
    vec![
        (UiAction::Focus(a), r#"{"focus":7}"#),
        (UiAction::Activate(a), r#"{"activate":7}"#),
        (UiAction::Alternate(a), r#"{"alternate":7}"#),
        (UiAction::Set(a, 30), r#"{"set":[7,30]}"#),
        (UiAction::Set(a, -65536), r#"{"set":[7,-65536]}"#),
        (
            UiAction::Move {
                from: WidgetId(3),
                to: b,
            },
            r#"{"move":[3,9]}"#,
        ),
        (
            UiAction::Text {
                field: a,
                chunk: text("chunk"),
                last: true,
            },
            r#"{"text":[7,"chunk",true]}"#,
        ),
        (
            UiAction::Text {
                field: a,
                chunk: text(""),
                last: false,
            },
            r#"{"text":[7,"",false]}"#,
        ),
        (UiAction::Back, r#""back""#),
    ]
}

#[test]
fn every_action_form_reads_and_writes_its_json() {
    for (action, wire) in forms() {
        assert_eq!(serde_json::to_string(&action).unwrap(), wire);
        assert_eq!(
            serde_json::from_str::<UiAction>(wire).unwrap(),
            action,
            "{wire}"
        );
    }
    for bad in [
        r#"{"move":[3,9,1]}"#,
        r#"{"set":[7]}"#,
        r#"{"focus":-1}"#,
        r#"{"press":7}"#,
        r#"{"focus":7,"activate":7}"#,
        r#""forward""#,
        r#"{"text":[7,"chunk"]}"#,
    ] {
        assert!(serde_json::from_str::<UiAction>(bad).is_err(), "{bad}");
    }
}

#[test]
fn ui_is_omitted_when_none_and_written_last_when_some() {
    let mut inputs = Inputs::default();
    let idle = json!({"axis": [0, 0], "buttons": 0});
    assert_eq!(
        serde_json::to_value(inputs).unwrap(),
        json!({"players": [idle, idle, idle, idle]})
    );
    inputs.ui = Some(UiAction::Activate(WidgetId(7)));
    let written = serde_json::to_string(&inputs).unwrap();
    assert!(written.ends_with(r#""ui":{"activate":7}}"#), "{written}");
    assert_eq!(serde_json::from_str::<Inputs>(&written).unwrap(), inputs);
    let read: Inputs = serde_json::from_value(json!({"players": [{}], "ui": "back"})).unwrap();
    assert_eq!(read.ui, Some(UiAction::Back));
    let unknown = json!({"players": [{}], "ui": "back", "uis": 1});
    assert!(serde_json::from_value::<Inputs>(unknown).is_err());
    assert_eq!(inputs.clamped().ui, inputs.ui);
}

#[test]
fn inputs_stay_copy() {
    fn copy<T: Copy>(t: T) -> (T, T) {
        (t, t)
    }
    let inputs = Inputs {
        ui: Some(UiAction::Text {
            field: WidgetId(1),
            chunk: text("abc"),
            last: true,
        }),
        ..Inputs::default()
    };
    let (a, b) = copy(inputs);
    assert_eq!(a, b);
}

fn assert_no_ui(replay: &GameReplay) {
    assert!(replay.inputs.iter().all(|i| i.ui.is_none()));
}

#[test]
fn frozen_replays_and_saves_read_and_write_byte_for_byte() {
    for bytes in [PONG_REPLAY, LANTERN_REPLAY] {
        let replay = load_game_replay(bytes).unwrap();
        assert_no_ui(&replay);
        assert_eq!(serde_json::to_string(&replay).unwrap(), bytes.trim_end());
    }
    let short = load_game_replay(PONG_SHORT).unwrap();
    assert_eq!(short, load_game_replay(PONG_REPLAY).unwrap());
    for bytes in [PONG_SHELL, LANTERN_SHELL] {
        let slot = SaveSlot::from_json(bytes).unwrap();
        assert_eq!(slot.to_json().unwrap(), bytes.trim_end());
        assert!(!slot.to_json().unwrap().contains("\"ui\""));
    }
    let pretty = load_game_replay(SHIFT_RUN).unwrap();
    assert_no_ui(&pretty);
    let value: serde_json::Value = serde_json::from_str(SHIFT_RUN).unwrap();
    assert_eq!(serde_json::to_value(&pretty).unwrap(), value);
}

#[test]
fn agent_inputs_read_as_before() {
    let sent = [
        (json!({"players": [{"axis": [1, 0]}]}), [1, 0], 0),
        (json!({"players": [{"buttons": 3}, {}]}), [0, 0], 3),
        (json!({"players": [{}], "aim": [[5, 6]]}), [0, 0], 0),
    ];
    for (value, axis, buttons) in sent.iter().take(2) {
        let read: Inputs = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(
            read.players[0],
            PlayerInput {
                axis: *axis,
                buttons: *buttons
            }
        );
        assert_eq!(read.ui, None);
        assert!(!serde_json::to_string(&read).unwrap().contains("\"ui\""));
    }
    assert!(serde_json::from_value::<Inputs>(sent[2].0.clone()).is_err());
    let with_ui = json!({"players": [{}], "ui": {"set": [7, 30]}});
    let read: Inputs = serde_json::from_value(with_ui).unwrap();
    assert_eq!(read.ui, Some(UiAction::Set(WidgetId(7), 30)));
}

#[test]
fn chunks_split_only_between_characters() {
    let joined = |s: &str| {
        UiText::chunks(s)
            .map(|c| c.as_str().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(joined(""), [""]);
    assert_eq!(joined("abc"), ["abc"]);
    let a23 = "a".repeat(23);
    assert_eq!(joined(&a23), [a23.as_str()]);
    let a24 = "a".repeat(24);
    assert_eq!(joined(&a24), [a23.as_str(), "a"]);
    let e12 = "\u{e9}".repeat(12);
    assert_eq!(joined(&e12), ["\u{e9}".repeat(11), "\u{e9}".to_string()]);
    let euro8 = "\u{20ac}".repeat(8);
    assert_eq!(
        joined(&euro8),
        ["\u{20ac}".repeat(7), "\u{20ac}".to_string()]
    );
    let wide = format!("ab{}", "\u{1f600}".repeat(6));
    let parts = joined(&wide);
    assert_eq!(
        parts,
        [
            format!("ab{}", "\u{1f600}".repeat(5)),
            "\u{1f600}".to_string()
        ]
    );
    let long = "x\u{e9}\u{20ac}\u{1f600}".repeat(13);
    let parts = joined(&long);
    assert!(
        parts
            .iter()
            .all(|p| p.len() <= UiText::CAPACITY && !p.is_empty())
    );
    assert_eq!(parts.concat(), long);
    assert_eq!(UiText::chunks(&"b".repeat(128)).count(), 6);
}

#[test]
fn text_chunks_refuse_long_or_bad_bytes() {
    assert!(UiText::new(&"a".repeat(24)).is_none());
    assert_eq!(UiText::new(&"a".repeat(23)).unwrap().as_str().len(), 23);
    let long = format!(r#"{{"text":[7,"{}",true]}}"#, "a".repeat(24));
    assert!(serde_json::from_str::<UiAction>(&long).is_err());
    let bad: &[u8] = b"{\"text\":[7,\"\xff\",true]}";
    assert!(serde_json::from_slice::<UiAction>(bad).is_err());
    let surrogate = r#"{"text":[7,"\ud800",true]}"#;
    assert!(serde_json::from_str::<UiAction>(surrogate).is_err());
    let escaped = r#"{"text":[7,"é",true]}"#;
    let read: UiAction = serde_json::from_str(escaped).unwrap();
    assert_eq!(
        read,
        UiAction::Text {
            field: WidgetId(7),
            chunk: text("\u{e9}"),
            last: true
        }
    );
}
