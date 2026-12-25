//! The on-demand tool's panel as widgets and draw items (contract rules 22 and 24a, conformance test 8).

mod tool_panel_rig;

use game::draw::{FillShape, Rgba};
use game::{DrawItem, DrawList, Fx, View, WorldPos};
use runtime::tool_panel::{DRAW_ID, LAYER, OpenError, control, option, stepper};
use serde_json::json;
use tool_panel_rig::{Files, GHOST, JUMPS, Live, MODE, Panel, SPEED, live, tool};
use ui::UiWarning;

const VIEW: View = View {
    center: WorldPos {
        chunk: [0; 2],
        local: [Fx::ZERO; 2],
    },
    half_height: Fx::ONE,
};

fn prefs(files: &Files, side: &str, width: u32, scale: u32, style: &str) {
    let json = json!({"side": side, "width": width, "text_scale": scale, "number_style": style});
    files.write("tools/prefs.json", &json.to_string());
}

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

/// Every width, text size and side of rule 24a.
#[test]
fn it_fits_at_every_width_and_text_size() {
    let live: Live<true> = live();
    for scale in [100, 125, 150, 200] {
        for width in [240, 300, 360, 500, 640] {
            for (side, style) in [("left", "slider"), ("right", "stepper")] {
                let files = Files::new();
                prefs(&files, side, width, scale, style);
                let panel = files.open(&live);
                let (layout, warnings) = panel.host().layout(panel.tree(), &VIEW);
                // Text snaps to the sizes the font is packed at, which only says so.
                let fits = |w: &&UiWarning| !matches!(w, UiWarning::FontSize { .. });
                let bad: Vec<&UiWarning> = warnings.iter().filter(fits).collect();
                assert!(bad.is_empty(), "{side} {width} at {scale}: {bad:?}");
                let rect = layout.rect(runtime::tool_panel::SCROLL).unwrap();
                assert!(rect.w >= Fx::from_int(width as i32 - 24), "{rect:?}");
                assert!(rect.h >= Fx::from_int(300), "room for the blocks: {rect:?}");
            }
        }
    }
}

/// The slider needs 256 pixels, so the narrowest panels step it instead.
#[test]
fn a_slider_that_does_not_fit_is_a_stepper() {
    let (files, live) = (Files::new(), live::<true>());
    for (width, fits) in [(240, false), (279, false), (280, true)] {
        prefs(&files, "right", width, 100, "slider");
        let panel = files.open(&live);
        assert_eq!(panel.tree().get(stepper(SPEED)[0]).is_none(), fits);
    }
}

#[test]
fn it_draws_after_everything_and_changes_no_item_of_the_game() {
    let (files, live) = (Files::new(), live::<true>());
    let mut panel = files.open(&live);
    let mut game = DrawList::default();
    for id in [1, 7, 0xF000_0000] {
        let item = DrawItem::Fill {
            center: WorldPos::default(),
            half: fixed::Vec2Fx {
                x: Fx::ONE,
                y: Fx::ONE,
            },
            shape: FillShape::Rect,
            color: Rgba::new(9, 9, 9, 255),
            layer: LAYER,
        };
        game.push(id, false, item);
    }
    let mut both = game.clone();
    panel.draw(&mut both);
    let count = game.items().len();
    assert_eq!(&both.items()[..count], game.items());
    let own = &both.items()[count..];
    assert!(own.len() > 20);
    assert!(both.duplicate_ids().is_empty());
    for (i, (id, _, item)) in own.iter().enumerate() {
        assert_eq!(*id, DRAW_ID + i as u32);
        let (DrawItem::Fill { layer, .. } | DrawItem::Text { layer, .. }) = item else {
            panic!("{item:?}");
        };
        assert_eq!(*layer, LAYER);
    }
    assert!((count..both.items().len()).any(|i| both.clip(i).is_some()));
}

#[test]
fn preferences_that_are_wrong_are_named_and_a_theme_is_read() {
    let (files, live) = (Files::new(), live::<true>());
    files.write("tools/prefs.json", r#"{"width": 9000}"#);
    let panel = files.open(&live);
    assert!(panel.tree().describe().contains("prefs.json: width"));

    files.write("tools/prefs.json", r#"{"theme": "look.json"}"#);
    let panel = files.open(&live);
    assert!(panel.tree().describe().contains("look.json"), "missing");

    files.write("look.json", "{}");
    let plain = files.open(&live).tree().describe();
    assert!(!plain.contains("look.json"), "{plain}");
}
