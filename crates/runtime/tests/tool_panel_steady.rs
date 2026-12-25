//! A control keeps its place and size while it is dragged, whatever else the panel begins to show.

mod tool_panel_rig;

use game::{Screen, ScreenSetup};
use runtime::tool_panel::{SCROLL, control};
use serde_json::json;
use tool_panel_rig::{Files, SPEED, VIEW, VIEWPORT, frame_time, live};

/// The taller screen shows all of the tool, and the other needs a scroll bar.
#[test]
fn controls_are_as_wide_with_a_scroll_bar_as_without() {
    for width in [240, 280, 360, 640] {
        let widths = [4000, 500].map(|height| {
            let (files, mut live) = (Files::new(), live::<true>());
            let prefs = json!({"width": width}).to_string();
            files.write("tools/prefs.json", &prefs);
            let mut panel = files.open(&live);
            panel.set_screen(ScreenSetup {
                screen: Screen::new(1280, height),
                ..Default::default()
            });
            panel.frame(&mut live, &[], VIEWPORT, || frame_time(1));
            let (layout, warnings) = panel.host().layout(panel.tree(), &VIEW);
            assert_eq!(warnings, [], "a panel {width} wide");
            let content = layout.content_size(SCROLL).unwrap()[1];
            let room = layout.rect(SCROLL).unwrap().h;
            assert_eq!(content > room, height == 500, "{content:?} in {room:?}");
            layout.rect(control(SPEED)).unwrap().to_px()[2]
        });
        assert_eq!(widths[0], widths[1], "a panel {width} wide");
    }
}
