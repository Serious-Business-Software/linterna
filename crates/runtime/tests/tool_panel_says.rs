//! What the panel says while it is open: the replay from before the edits (contract rule 16) and long messages.

mod tool_panel_rig;

use runtime::tool_panel::{Ask, SAVE_BEFORE, SCROLL, control};
use serde_json::{Value, json};
use tool_panel_rig::{Files, GHOST, VIEW, VIEWPORT, click, frame_time, live};

/// The button is below the blocks, which a tall panel with one block shows at once.
#[test]
fn the_replay_from_before_the_edits_can_be_saved() {
    let (files, mut live) = (Files::new(), live::<true>());
    let tool = json!({"title": "T", "game": "bench", "blocks": [{"toggle": "/2"}]});
    let tool = tools::Tool::parse(&tool.to_string()).unwrap();
    let mut panel = files.open_tool(tool, &live).unwrap();
    assert!(panel.tree().get(SAVE_BEFORE).is_none());
    let events = click(&panel, control(0));
    panel.frame(&mut live, &events, VIEWPORT, || frame_time(1));
    let events = click(&panel, SAVE_BEFORE);
    let asks = panel
        .frame(&mut live, &events, VIEWPORT, || frame_time(2))
        .asks;
    assert_eq!(asks, [Ask::SaveBefore]);
    assert!(!live.before_edits().unwrap().is_resumed());
    let again = panel.frame(&mut live, &[], VIEWPORT, || frame_time(3)).asks;
    assert_eq!(again, [], "asked once");
}

/// A long error is cut rather than taking the blocks' room.
#[test]
fn a_long_message_leaves_room_for_the_blocks() {
    let (files, mut live) = (Files::new(), live::<true>());
    let prefs: Value = json!({"width": 240, "text_scale": 200});
    files.write("tools/prefs.json", &prefs.to_string());
    let mut panel = files.open(&live);
    panel.file_changed(&mut live, Err("a very long reason ".repeat(40)));
    let events = click(&panel, control(GHOST));
    panel.frame(&mut live, &events[..1], VIEWPORT, || frame_time(1));
    let (layout, _) = panel.host().layout(panel.tree(), &VIEW);
    let [_, _, _, room] = layout.rect(SCROLL).unwrap().to_px();
    assert!(room >= 300, "{room}");
}
