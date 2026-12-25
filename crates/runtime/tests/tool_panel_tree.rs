//! The on-demand tool's panel as widgets and draw items (contract rules 22 and 24a, conformance test 8).

mod tool_panel_rig;

use runtime::tool_panel::{OpenError, control, option, stepper};
use serde_json::json;
use tool_panel_rig::{Files, GHOST, JUMPS, MODE, Panel, SPEED, live, tool};

#[test]
fn every_kind_of_block_shows_its_value() {
    let (files, live) = (Files::new(), live::<true>());
    let panel = files.open(&live);
    let text = panel.tree().describe();
    for shown in [
        "Jump",
        "Speed: 0.48 m/s",
        "Jumps",
        "3",
        "Ghost",
        "slow",
        "fast",
    ] {
        assert!(text.contains(shown), "{shown} in {text}");
    }
    assert!(panel.tree().get(control(SPEED)).is_some());
    assert!(panel.tree().get(control(JUMPS)).is_some());
    assert!(panel.tree().get(control(GHOST)).is_some());
    assert!(panel.tree().get(option(MODE, 1)).is_some());
    assert!(panel.tree().get(stepper(JUMPS)[1]).is_some());
    assert!(panel.tree().get(stepper(SPEED)[1]).is_none(), "a slider");
}

#[test]
fn it_opens_only_for_this_game_and_with_a_config_file() {
    let (files, live) = (Files::new(), live::<true>());
    let mut other = tool();
    other.game = "pong".into();
    let error = files.open_tool(other, &live).err();
    assert_eq!(error, Some(OpenError::OtherGame("pong".into())));

    let mut missing = tool();
    missing.blocks.truncate(1);
    let text = json!({"title": "T", "game": "bench", "blocks": [{"toggle": "/9"}]}).to_string();
    let bad = tools::Tool::parse(&text).unwrap();
    assert!(matches!(files.open_tool(bad, &live), Err(OpenError::Tool(e)) if e.block == Some(0)));
    let opened = Panel::open(missing, &live, None, tools::PrefsWatch::new(&files.0));
    assert!(matches!(opened, Err(OpenError::Refused(_))));
}
