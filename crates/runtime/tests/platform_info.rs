//! The runner's side of `game::platform` (F-157): which input the player used last, the safe area from the
//! window's insets, and where a game keeps its saves on each platform.

use game::platform::{InputKind, SafeArea};
use runtime::input::{DeviceEvent, KeyCode, MouseButton, PadAxis, PadButton, TouchPhase};
use runtime::platform::{data_dir_for, input_kind, safe_area, safe_fractions};
use std::path::PathBuf;

#[test]
fn each_device_event_names_its_kind_of_input() {
    let touch = DeviceEvent::Touch {
        id: 1,
        phase: TouchPhase::Start,
        px: [1.0, 2.0],
    };
    assert_eq!(input_kind(&touch), Some(InputKind::Touch));
    assert_eq!(
        input_kind(&DeviceEvent::Key(KeyCode::Space, true)),
        Some(InputKind::KeyboardMouse)
    );
    assert_eq!(
        input_kind(&DeviceEvent::MouseButton(MouseButton::Left, true)),
        Some(InputKind::KeyboardMouse)
    );
    assert_eq!(
        input_kind(&DeviceEvent::PadButton(1, PadButton::South, true)),
        Some(InputKind::Controller)
    );
    assert_eq!(
        input_kind(&DeviceEvent::PadAxis(1, PadAxis::LeftX, 0.8)),
        Some(InputKind::Controller)
    );
    assert_eq!(
        input_kind(&DeviceEvent::PadAxis(1, PadAxis::LeftX, 0.2)),
        None,
        "a resting or drifting stick is not use"
    );
    for quiet in [
        DeviceEvent::Key(KeyCode::Space, false),
        DeviceEvent::PadButton(1, PadButton::South, false),
        DeviceEvent::PadConnected(1),
        DeviceEvent::Pointer([3.0, 4.0]),
    ] {
        assert_eq!(input_kind(&quiet), None, "{quiet:?}");
    }
}

#[test]
fn phone_insets_mostly_fall_in_the_letterbox_bars() {
    // iPhone 17 Pro in landscape at 3x: 186 pixels each side, 63 at the bottom.
    let area = safe_area([2622, 1206], [0, 63, 186, 186]);
    assert_eq!(
        area,
        SafeArea {
            top: 0,
            bottom: 38,
            left: 0,
            right: 0
        },
        "the 16:9 screen is 2144 wide, so the side insets end in the 239 pixel bars"
    );
}

#[test]
fn tablet_insets_reach_into_the_screen() {
    // An iPad at 2x: 2752 by 2064 pixels, 48 at the bottom, a 16:9 box 1548 tall from y 258.
    let area = safe_area([2752, 2064], [0, 48, 0, 0]);
    assert_eq!(area, SafeArea::default(), "the bottom bar is 258 tall");
    let area = safe_area([1600, 900], [30, 45, 80, 0]);
    assert_eq!(
        area,
        SafeArea {
            top: 24,
            bottom: 36,
            left: 64,
            right: 0
        }
    );
}

#[test]
fn insets_as_fractions_of_the_screen() {
    let [l, t, r, b] = safe_fractions([2000, 1000], [100, 50, 200, 0]);
    assert_eq!(
        [l, t, r, b],
        [0.1, 0.1, 0.0, 0.05],
        "left, top, right, bottom"
    );
    assert_eq!(safe_fractions([0, 0], [1, 1, 1, 1]), [0.0; 4]);
}

#[test]
fn saves_live_where_each_platform_keeps_app_data() {
    let env = |key: &str| match key {
        "HOME" => Some("/Users/sam".to_string()),
        "APPDATA" => Some("C:\\Users\\sam\\AppData\\Roaming".to_string()),
        _ => None,
    };
    assert_eq!(
        data_dir_for("macos", "Wickwood", env),
        Some(PathBuf::from(
            "/Users/sam/Library/Application Support/Wickwood"
        ))
    );
    assert_eq!(
        data_dir_for("ios", "Wickwood", env),
        Some(PathBuf::from(
            "/Users/sam/Library/Application Support/Wickwood"
        )),
        "inside the app's own sandbox home"
    );
    assert_eq!(
        data_dir_for("linux", "Wickwood", env),
        Some(PathBuf::from("/Users/sam/.local/share/Wickwood"))
    );
    let xdg = |key: &str| (key == "XDG_DATA_HOME").then(|| "/data".to_string());
    assert_eq!(
        data_dir_for("linux", "Wickwood", xdg),
        Some(PathBuf::from("/data/Wickwood"))
    );
    assert_eq!(
        data_dir_for("windows", "Wickwood", env),
        Some(PathBuf::from("C:\\Users\\sam\\AppData\\Roaming").join("Wickwood"))
    );
    assert_eq!(data_dir_for("macos", "Wickwood", |_| None), None);
    assert_eq!(
        data_dir_for("wasm", "Wickwood", env),
        None,
        "the web saves through the browser's storage"
    );
}
