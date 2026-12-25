//! The on-screen touch controls follow the player's layout (TC-3), and one that changes nothing presses exactly what
//! the fixed controls pressed.

use game::touch_controls::{TouchChange, TouchControl, TouchLayout};
use game::{Screen, ScreenSetup};
use runtime::input::{DeviceEvent, KeyCode, TouchPad, TouchPhase};

fn drained(pad: &mut TouchPad) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    pad.drain(&mut out);
    out
}

/// The keys a finger that lands at `at` and lets go presses.
fn tap(pad: &mut TouchPad, at: [f32; 2]) -> Vec<KeyCode> {
    pad.contact(9, TouchPhase::Start, at);
    let mut out = Vec::new();
    for event in drained(pad) {
        if let DeviceEvent::Key(code, true) = event {
            out.push(code);
        }
    }
    pad.contact(9, TouchPhase::End, at);
    drained(pad);
    out
}

fn sized(size: u16) -> TouchChange {
    TouchChange {
        size,
        ..TouchChange::default()
    }
}

fn swapped() -> TouchLayout {
    let mut layout = TouchLayout::default();
    layout.swapped = true;
    layout
}

fn setup(size: [u16; 2]) -> ScreenSetup {
    ScreenSetup {
        screen: Screen {
            size,
            ..Screen::LANDSCAPE
        },
        ..ScreenSetup::default()
    }
}

/// The button of each pad's fixed zones, as they were before a player could change them, on a screen that
/// shows as far as `right`; `None` is the stick.
fn fixed(pad: &str, at: [f32; 2], [w, _]: [f32; 2], right: f32) -> Option<KeyCode> {
    let [x, y] = at;
    let near = |to: [f32; 2], radius: f32| (x - to[0]).hypot(y - to[1]) <= radius;
    let left = x < w / 2.;
    match pad {
        "controls" if (x - w / 2.).abs() < 90. && y < 110. => Some(KeyCode::Space),
        "controls" => (!left).then_some(KeyCode::KeyJ),
        "dual" if near([right - 88., 124.], 82.) => Some(KeyCode::KeyP),
        "dual" if (x - w / 2.).abs() < 140. && y < 76. => Some(KeyCode::KeyP),
        "dual" if left => None,
        "dual" if near([right - 88., 446.], 82.) => Some(KeyCode::KeyK),
        "dual" => Some(KeyCode::KeyJ),
        _ if near([668., 146.], 50.) => Some(KeyCode::KeyP),
        _ if near([646., 1212.], 56.) => Some(KeyCode::Space),
        _ if (x - 324.).abs() <= 60. && (y - 1238.).abs() <= 42. => Some(KeyCode::KeyW),
        _ if left => Some(KeyCode::KeyJ),
        _ => Some(KeyCode::KeyK),
    }
}

#[test]
fn a_layout_that_changes_nothing_is_the_fixed_one_on_every_screen() {
    for name in ["controls", "dual", "pinball"] {
        for size in [[1280, 720], [720, 1280], [321, 240], [161, 144]] {
            // Bars of 90 pixels, on the sides of one screen and above and below the other.
            let bars = match size[0] > size[1] {
                true => [90, 0],
                false => [0, 90],
            };
            let viewport = [0, 1].map(|i| u32::from(size[i]) + 2 * bars[i]);
            let mut pad = match name {
                "controls" => TouchPad::new(viewport),
                "dual" => TouchPad::dual(viewport),
                _ => TouchPad::pinball(viewport),
            };
            pad.set_screen(setup(size));
            pad.adjust(TouchLayout::default());
            let bars = bars.map(|bar| bar as f32);
            let [w, h] = size.map(f32::from);
            for x in (0..size[0] + 2 * bars[0] as u16).step_by(9) {
                for y in (0..size[1] + 2 * bars[1] as u16).step_by(9) {
                    let px = [f32::from(x) + 0.5, f32::from(y) + 0.5];
                    let at = [px[0] - bars[0], px[1] - bars[1]];
                    let want = fixed(name, at, [w, h], w + bars[0]);
                    let got = tap(&mut pad, px);
                    // An arrow under the finger is the stick's.
                    let arrows = [KeyCode::KeyA, KeyCode::KeyD, KeyCode::KeyW, KeyCode::KeyS];
                    match want {
                        Some(key) => assert_eq!(got, [key], "{name} {size:?} {at:?}"),
                        None => assert!(got.iter().all(|k| arrows.contains(k)), "{name} {at:?}"),
                    }
                }
            }
        }
    }
}

#[test]
fn swapped_controls_put_the_stick_under_the_right_thumb() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.adjust(swapped());
    assert_eq!(tap(&mut pad, [300., 500.]), [KeyCode::KeyJ]);
    pad.contact(1, TouchPhase::Start, [1000., 500.]);
    pad.contact(1, TouchPhase::Move, [1100., 500.]);
    assert_eq!(
        drained(&mut pad),
        [DeviceEvent::Key(KeyCode::KeyD, true)],
        "right is still right"
    );
}

#[test]
fn a_swapped_d_pad_answers_at_its_new_place() {
    let mut pad = TouchPad::dual([1280, 720]);
    pad.adjust(swapped());
    assert_eq!(tap(&mut pad, [1190., 460.]), [KeyCode::KeyW]);
    assert_eq!(tap(&mut pad, [88., 446.]), [KeyCode::KeyK]);
    assert_eq!(tap(&mut pad, [88., 124.]), [KeyCode::KeyP]);
}

#[test]
fn a_moved_button_works_on_the_sticks_side() {
    let mut pad = TouchPad::new([1280, 720]);
    let mut layout = TouchLayout::default();
    let change = TouchChange {
        shift: [-860, -300],
        size: 100,
    };
    layout.set_change(TouchControl::Action, change);
    pad.adjust(layout);
    assert_eq!(tap(&mut pad, [300., 300.]), [KeyCode::KeyJ]);
    assert_eq!(tap(&mut pad, [300., 500.]), [], "the stick is around it");
}

#[test]
fn a_bigger_button_takes_more_of_the_screen() {
    let mut pad = TouchPad::pinball([720, 1280]);
    pad.set_screen(setup([720, 1280]));
    let beside = [580., 146.];
    assert_eq!(tap(&mut pad, beside), [KeyCode::KeyK]);
    let mut layout = TouchLayout::default();
    layout.set_change(TouchControl::Pause, sized(200));
    pad.adjust(layout);
    assert_eq!(tap(&mut pad, beside), [KeyCode::KeyP]);
}
