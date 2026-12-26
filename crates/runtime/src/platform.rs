//! The runner's side of `game::platform` (F-157): which input the player used last, the safe area from the
//! window's insets, and where a game keeps its saves.

use std::path::PathBuf;

use fixed::WorldPos;
use game::SCREEN_SIZE;
use game::platform::{InputKind, SafeArea, SafeView};
use render::frame::letterbox;
use render::present::Camera;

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

/// The window's insets (top, bottom, left, right), as the runner reads them, in the order left, top, right, bottom
/// that `ScreenSetup` takes (E5 rule 9).
pub fn screen_insets(insets_tblr: [u32; 4]) -> [u32; 4] {
    let [top, bottom, left, right] = insets_tblr;
    [left, top, right, bottom]
}

/// A UIKit window's safe area insets (top, bottom, left, right, in points) put right for a window of `size` points.
/// winit makes its window before there is a scene, and UIKit can go on giving a phone's upright insets after the
/// window has become wide: a notch at the top and nothing at the sides. That notch belongs to the two ends, and the
/// home indicator is lower. Only for a phone in a window wider than tall: an iPad's controls, and the camera of an
/// open iPhone Duo held upright, really are at the top.
pub fn settle_insets(insets: [f64; 4], size: [f64; 2], phone: bool) -> [f64; 4] {
    let [top, bottom, left, right] = insets;
    let upright = top >= 40.0 && left == 0.0 && right == 0.0;
    if phone && size[0] > size[1] && upright {
        return [0.0, bottom.min(21.0), top, top];
    }
    insets
}

/// A fold's strip in drawable pixels (left, top, right, bottom), as [`game::ScreenSetup::window`] takes it, from its
/// frame in points (left, top, width, height) and the pixels to a point. It is never narrower than the frame. `None`
/// for a frame with no width or height, or one that is no number.
pub fn fold_strip(frame: [f64; 4], scale: f64) -> Option<[i32; 4]> {
    let [x, y, w, h] = frame;
    let px = [x * scale, y * scale, (x + w) * scale, (y + h) * scale];
    let real = px.iter().all(|v| v.is_finite()) && px[0] < px[2] && px[1] < px[3];
    let [l, t, r, b] = px;
    // `as` keeps a number that is too large at the largest there is.
    real.then(|| {
        [
            l.floor() as i32,
            t.floor() as i32,
            r.ceil() as i32,
            b.ceil() as i32,
        ]
    })
}

/// The size a desktop window opens at for `screen`, in logical pixels: its size scaled down to fit 1280 by 720,
/// never up, each side rounded half away from zero (E5 rule 11). 1280 by 720 for the landscape screen, 405 by 720
/// for the portrait one.
pub fn window_size(screen: game::Screen) -> [u32; 2] {
    let [fw, fh] = screen.size.map(f64::from);
    let scale = (1280.0 / fw).min(720.0 / fh).min(1.0);
    [fw, fh].map(|v| (v * scale).round() as u32)
}

/// The least inner size of a desktop window for `screen`, in logical pixels: its `min_points` (E5 rule 3).
pub fn window_min_size(screen: game::Screen) -> [u32; 2] {
    screen.min_points.map(u32::from)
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

/// The safe part of the world view (M-30): how far from `view_center` the `camera`'s view reaches on each side once
/// the screen's covered fractions `safe` (left, top, right, bottom, as [`safe_fractions`] gives them) are taken
/// off, in whole world units rounded towards the centre. Fractions that are not finite or not in `0..0.45` count as
/// zero, as `render::draw_list::camera_for_view_in` counts them.
pub fn safe_view(camera: &Camera, view_center: WorldPos, safe: [f32; 4]) -> SafeView {
    let [l, t, r, b] = safe.map(|f| {
        if f.is_finite() && (0.0..0.45).contains(&f) {
            f64::from(f)
        } else {
            0.0
        }
    });
    let off = view_center.delta_to(camera.center);
    let units = |v: fixed::Fx| f64::from(v.raw()) / 65536.0;
    let (ox, oy) = (units(off.x), units(off.y));
    let [hx, hy] = camera.half_extent_units.map(f64::from);
    let whole = |v: f64| v.floor() as i32;
    SafeView {
        left: whole(hx * (1.0 - 2.0 * l) - ox),
        top: whole(hy * (1.0 - 2.0 * t) + oy),
        right: whole(hx * (1.0 - 2.0 * r) + ox),
        bottom: whole(hy * (1.0 - 2.0 * b) - oy),
    }
}

/// Where `app` keeps its saves on the running platform; `None` on the web, whose saves go through the browser.
pub fn data_dir(app: &str) -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    if let Some(dir) = android_native::app::internal_data_dir() {
        return Some(dir.join(app));
    }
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

/// UIKit's own feedback for a haptic.
#[cfg(target_os = "ios")]
pub(crate) fn feedback(haptic: game::haptics::Haptic) -> ios_native::haptics::Feedback {
    use game::haptics::Haptic;
    use ios_native::haptics::Feedback;
    match haptic {
        Haptic::Select => Feedback::Selection,
        Haptic::Light => Feedback::Light,
        Haptic::Medium => Feedback::Medium,
        Haptic::Heavy => Feedback::Heavy,
        Haptic::Soft => Feedback::Soft,
        Haptic::Rigid => Feedback::Rigid,
        Haptic::Success => Feedback::Success,
        Haptic::Warning => Feedback::Warning,
        Haptic::Failure => Feedback::Error,
    }
}
