//! The runner's side of `game::platform` (F-157): which input the player used last, the safe area from the
//! window's insets, and where a game keeps its saves.

use std::path::PathBuf;

use game::SCREEN_SIZE;
use game::platform::{InputKind, SafeArea};
use render::frame::letterbox;

use crate::input::DeviceEvent;

/// A stick or trigger counts as use past this far.
const PAD_USE: f32 = 0.5;

/// The kind of input an event shows the player using, or `None` for events that show nothing (releases,
/// connections, a pointer drifting, a stick at rest).
pub fn input_kind(event: &DeviceEvent) -> Option<InputKind> {
    match event {
        DeviceEvent::Touch { .. } => Some(InputKind::Touch),
        DeviceEvent::Key(_, true)
        | DeviceEvent::MouseButton(_, true)
        | DeviceEvent::WheelLines(_)
        | DeviceEvent::WheelPixels(_) => Some(InputKind::KeyboardMouse),
        DeviceEvent::PadButton(_, _, true) => Some(InputKind::Controller),
        DeviceEvent::PadAxis(_, _, v) if v.abs() > PAD_USE => Some(InputKind::Controller),
        _ => None,
    }
}

/// The safe area in virtual screen pixels, from a drawable of `size` pixels and the window's insets in pixels
/// (top, bottom, left, right). Only the part of an inset inside the letterboxed 16:9 screen counts, rounded up.
pub fn safe_area(size: [u32; 2], insets: [u32; 4]) -> SafeArea {
    let [x, y, w, h] = letterbox(size).map(u64::from);
    let [top, bottom, left, right] = insets.map(u64::from);
    let [vw, vh] = SCREEN_SIZE.map(|v| u64::try_from(v).unwrap_or(0));
    let virtual_px = |covered: u64, from: u64, box_len: u64, virtual_len: u64| -> u16 {
        let inside = covered.saturating_sub(from).min(box_len);
        u16::try_from((inside * virtual_len).div_ceil(box_len.max(1))).unwrap_or(u16::MAX)
    };
    let (size_w, size_h) = (u64::from(size[0]), u64::from(size[1]));
    SafeArea {
        top: virtual_px(top, y, h, vh),
        bottom: virtual_px(bottom, size_h.saturating_sub(y + h), h, vh),
        left: virtual_px(left, x, w, vw),
        right: virtual_px(right, size_w.saturating_sub(x + w), w, vw),
    }
}

/// The insets (top, bottom, left, right, in pixels) as fractions of a drawable of `size` pixels, in the order
/// left, top, right, bottom that `render::draw_list::camera_for_view_in` takes.
pub fn safe_fractions(size: [u32; 2], insets: [u32; 4]) -> [f32; 4] {
    let [w, h] = size.map(|v| v as f32);
    if w <= 0.0 || h <= 0.0 {
        return [0.0; 4];
    }
    let [top, bottom, left, right] = insets.map(|v| v as f32);
    [left / w, top / h, right / w, bottom / h]
}

/// Where `app` keeps its saves on the running platform; `None` on the web, whose saves go through the browser.
pub fn data_dir(app: &str) -> Option<PathBuf> {
    data_dir_for(std::env::consts::OS, app, |key| std::env::var(key).ok())
}

/// `data_dir` for the platform named like `std::env::consts::OS`, reading the environment through `env`: Application
/// Support on macOS and iOS (inside the app's sandbox home on iOS, kept and backed up but not shown in Files),
/// `$XDG_DATA_HOME` or `~/.local/share` on Linux, and `%APPDATA%` on Windows.
pub fn data_dir_for(os: &str, app: &str, env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let base = match os {
        "macos" | "ios" => PathBuf::from(env("HOME")?).join("Library/Application Support"),
        "windows" => PathBuf::from(env("APPDATA")?),
        "linux" | "freebsd" | "openbsd" | "netbsd" | "android" => match env("XDG_DATA_HOME") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(env("HOME")?).join(".local/share"),
        },
        _ => return None,
    };
    Some(base.join(app))
}
