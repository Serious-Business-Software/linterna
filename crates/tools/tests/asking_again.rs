//! What an agent hears when it asked for the wrong thing, and which window it closes a tool in (contract rules 18 and 19).

mod shelf_rig;

use serde_json::json;
use shelf_rig::{Dir, tool};
use std::time::Duration;
use tools::{Caller, History, Prefs, Report, Shelf, Status, Tool, ToolsError, Want, Window};

fn at(ms: u64) -> Duration {
    Duration::from_secs(1_000) + Duration::from_millis(ms)
}

#[test]
fn an_unknown_field_lists_the_ones_there_are() {
    let bad = json!({"title": "T", "game": "g", "blocks": [{"toggle": "/on", "max": 1}]});
    let error = Tool::from_value(bad).unwrap_err();
    assert_eq!(error.valid, ["toggle", "label"]);
    let error = Tool::from_value(json!({"title": "T", "game": "g", "blocks": [{"knob": "/on"}]}));
    assert_eq!(
        error.unwrap_err().valid,
        ["slider", "number", "toggle", "choice"]
    );
    let error = Prefs::parse(r#"{"colour": 1}"#).unwrap_err();
    assert_eq!(error.valid.len(), 6);
    assert!(error.valid.contains(&"text_scale".to_string()));
    assert!(
        Prefs::parse(r#"{"width": 1}"#)
            .unwrap_err()
            .valid
            .is_empty()
    );
}

#[test]
fn the_errors_say_what_to_do_next() {
    let error = |e: ToolsError| e.to_string();
    assert!(error(ToolsError::NoTool("x".into())).contains("\"tool\""));
    assert!(error(ToolsError::NoResult("x".into())).contains("Open it first"));
    assert!(error(ToolsError::NotLive("w".into())).contains("Leave \"window\" out"));
}

#[test]
fn the_live_windows_are_named_by_game() {
    let dir = Dir::new();
    let caller = Caller::new(&dir.0);
    assert!(caller.windows(None, at(0)).unwrap().is_empty());
    let pong = Window::start(&dir.0, "pong", at(0)).unwrap();
    let other = Window::start(&dir.0, "other", at(0)).unwrap();
    assert_eq!(caller.windows(Some("pong"), at(1)).unwrap(), [pong.name()]);
    assert_eq!(
        caller.windows(None, at(1)).unwrap(),
        [other.name(), pong.name()]
    );
    assert!(caller.windows(None, at(6_000)).unwrap().is_empty());
}

/// Two windows of one game, the tool `speed` open in the second and never saved.
#[test]
fn a_tool_is_closed_where_it_is_open() {
    let dir = Dir::new();
    let mut a = Window::start(&dir.0, "pong", at(0)).unwrap();
    let mut b = Window::start(&dir.0, "pong", at(0)).unwrap();
    let caller = Caller::new(&dir.0);
    let speed = tool("Speed", "pong");
    caller
        .open("speed", Some(&speed), Some(b.name()), at(10))
        .unwrap();
    let asked = b.turn(at(30)).unwrap().unwrap();
    assert!(matches!(asked.want, Want::Open(_)));
    let config = json!({"on": true});
    let history = History::new(&speed, &config, &config);
    b.answer(Some(Report::of("speed", Status::Open, &history.unwrap())))
        .unwrap();
    // A saved tool that no longer reads can still be closed.
    dir.write("tools/speed.tool.json", "{");
    let answer = caller.close("speed", None, at(35)).unwrap();
    assert_eq!(answer.window.as_deref(), Some(b.name()));
    assert_eq!(b.turn(at(40)).unwrap().unwrap().want, Want::Close);
    b.answer(Some(Report::refused("speed", "stays"))).unwrap();
    assert!(a.turn(at(50)).unwrap().is_none());

    // It is not open now, so with two windows the caller has to say which.
    Shelf::new(&dir.0)
        .save("speed", &tool("Speed", "pong"))
        .unwrap();
    let error = caller.close("speed", None, at(60));
    assert!(matches!(error, Err(ToolsError::Windows(_))), "{error:?}");
    Shelf::new(&dir.0).delete("speed").unwrap();
    let error = caller.close("speed", None, at(70));
    assert_eq!(error, Err(ToolsError::NoTool("speed".into())));
}
