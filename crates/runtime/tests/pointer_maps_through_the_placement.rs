//! E5 rule 7 through every mapper's `set_screen`: on a portrait phone (393 by 852 with 59 and 34 pixel insets, the
//! frame `[0, 120, 393, 698]`) and a desktop window, drawable pixels map to Q16 virtual pixels through the placed
//! frame; bar pixels land outside the screen; the landscape setup gives byte-identical inputs. Also `window_size`,
//! `window_min_size`, `screen_insets`, rule 8's safe area and `SafeArea::rect_in`.

#[allow(dead_code)]
mod input_resolver;

use fixed::{Fx, Vec2Fx, WorldPos};
use game::platform::SafeArea;
use game::{Screen, ScreenSetup, Space};
use input_resolver::manifest;
use render::present::Camera;
use runtime::input::{
    ActionMap, DefaultResolver, DeviceEvent as D, Gestures, HostEvent as H, KeyCode, LiveInput,
    RunnerInput, TouchPad, TouchPhase,
};
use runtime::platform::{safe_area, screen_insets, window_min_size, window_size};
use runtime::ui_feed::UiFeed;

const PHONE: [u32; 2] = [393, 852];

fn phone() -> ScreenSetup {
    ScreenSetup {
        screen: Screen::PORTRAIT,
        insets: [0, 59, 0, 34],
        phone: true,
    }
}

fn desk() -> ScreenSetup {
    ScreenSetup {
        screen: Screen::PORTRAIT,
        insets: [0; 4],
        phone: false,
    }
}

fn point(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn camera() -> Camera {
    Camera::follow(WorldPos::default(), 10., 16. / 9.)
}

fn map() -> ActionMap {
    ActionMap::from_profile(&manifest(), &Default::default()).unwrap()
}

fn mouse_at(live: &mut LiveInput, px: [f32; 2]) -> Option<WorldPos> {
    live.ingest(&[H::Device(D::Pointer(px))]);
    live.sample(&DefaultResolver, &camera(), Space::Screen)
        .mouse
        .map(|m| m.pos)
}

#[test]
fn the_mouse_maps_through_the_frame() {
    let mut live = LiveInput::new(map(), PHONE);
    live.set_screen(phone());
    assert_eq!(mouse_at(&mut live, [196.5, 469.0]), Some(point(360, 640)));
    assert_eq!(mouse_at(&mut live, [0.0, 120.0]), Some(point(0, 0)));
    assert_eq!(
        mouse_at(&mut live, [196.0, 50.0]),
        Some(point(-1, -1)),
        "the top bar is off the screen"
    );
    assert_eq!(
        mouse_at(&mut live, [196.0, 830.0]),
        Some(point(-1, -1)),
        "below the frame too"
    );
    // A 1280 by 720 desktop window: the frame is [437, 0, 405, 720], 720 virtual per 405 pixels.
    let mut live = LiveInput::new(map(), [1280, 720]);
    live.set_screen(desk());
    assert_eq!(
        mouse_at(&mut live, [437.0 + 202.5, 360.0]),
        Some(point(360, 640))
    );
    assert_eq!(mouse_at(&mut live, [100.0, 360.0]), Some(point(-1, -1)));
    // The runner's input forwards it.
    let mut runner = RunnerInput::new(map(), PHONE);
    runner.set_screen(phone());
}

#[test]
fn the_ui_feed_maps_through_the_frame() {
    let mut feed = UiFeed::new(PHONE);
    feed.set_screen(phone());
    feed.ingest(&[H::Device(D::Pointer([196.5, 469.0]))], false);
    let at = |x: i32, y: i32| Vec2Fx::new(Fx::from_int(x), Fx::from_int(y));
    assert_eq!(feed.take_tick().pointer.pos, Some(at(360, 640)));
    feed.ingest(&[H::Device(D::Pointer([196.5, 20.0]))], false);
    let pos = feed.take_tick().pointer.pos.unwrap();
    assert!(
        pos.y < Fx::ZERO,
        "a bar pixel lands above the screen: {pos:?}"
    );
    feed.ingest(&[H::Device(D::Pointer([196.5, 840.0]))], false);
    let pos = feed.take_tick().pointer.pos.unwrap();
    assert!(pos.y >= Fx::from_int(1280), "below the frame: {pos:?}");
}

#[test]
fn gestures_tap_only_inside_the_frame() {
    let mut gestures = Gestures::new(PHONE);
    gestures.set_screen(phone());
    gestures.contact(1, TouchPhase::Start, [196., 60.]);
    gestures.contact(1, TouchPhase::End, [196., 60.]);
    assert!(!gestures.sample().tap, "the top bar");
    gestures.contact(2, TouchPhase::Start, [196., 700.]);
    gestures.contact(2, TouchPhase::End, [196., 700.]);
    assert!(
        gestures.sample().tap,
        "low in the frame, where the landscape letterbox would be a bar"
    );
}

#[test]
fn the_touch_pad_measures_in_the_screens_pixels() {
    let held = |setup: Option<ScreenSetup>, dx: f32| {
        let mut pad = TouchPad::new(PHONE);
        if let Some(s) = setup {
            pad.set_screen(s);
        }
        pad.contact(1, TouchPhase::Start, [50., 600.]);
        pad.contact(1, TouchPhase::Move, [50. + dx, 600.]);
        let mut out = Vec::new();
        pad.drain(&mut out);
        out
    };
    // 10 pixels are 18 portrait virtual pixels, inside the 24 dead zone; 14 are 25.6.
    assert_eq!(held(Some(phone()), 10.), vec![]);
    assert_eq!(held(Some(phone()), 14.), vec![D::Key(KeyCode::KeyD, true)]);
    assert_eq!(
        held(None, 10.),
        vec![D::Key(KeyCode::KeyD, true)],
        "the landscape letterbox is wider"
    );
}

#[test]
fn the_landscape_setup_changes_nothing() {
    let sizes = [[1280, 720], [1600, 720], [393, 852], [2556, 1179]];
    let pixels = [
        [0.0, 0.0],
        [640.5, 360.25],
        [20.0, 10.0],
        [800.0, 700.0],
        [1500.0, 100.0],
    ];
    for size in sizes {
        let (mut plain, mut set) = (LiveInput::new(map(), size), LiveInput::new(map(), size));
        set.set_screen(ScreenSetup::default());
        let (mut feed, mut feed_set) = (UiFeed::new(size), UiFeed::new(size));
        feed_set.set_screen(ScreenSetup::default());
        for px in pixels {
            assert_eq!(
                mouse_at(&mut plain, px),
                mouse_at(&mut set, px),
                "{size:?} {px:?}"
            );
            feed.ingest(&[H::Device(D::Pointer(px))], false);
            feed_set.ingest(&[H::Device(D::Pointer(px))], false);
            assert_eq!(feed.take_tick(), feed_set.take_tick());
        }
    }
}

#[test]
fn window_sizes_insets_and_safe_areas() {
    assert_eq!(window_size(Screen::LANDSCAPE), [1280, 720]);
    assert_eq!(window_size(Screen::PORTRAIT), [405, 720]);
    assert_eq!(
        window_size(Screen::new(640, 360)),
        [640, 360],
        "never scaled up"
    );
    assert_eq!(window_size(Screen::new(2560, 720)), [1280, 360]);
    assert_eq!(window_min_size(Screen::PORTRAIT), [320, 568]);
    assert_eq!(window_min_size(Screen::LANDSCAPE), [568, 320]);
    assert_eq!(screen_insets([1, 2, 3, 4]), [3, 1, 4, 2]);
    // Rule 8: the Output fit reports today's safe area for the landscape screen; Safe fit reports none.
    let tblr = [40, 30, 90, 90];
    let landscape = ScreenSetup {
        screen: Screen::LANDSCAPE,
        insets: screen_insets(tblr),
        phone: true,
    };
    assert_eq!(
        landscape.place([2556, 1179]).safe,
        safe_area([2556, 1179], tblr)
    );
    assert_eq!(phone().place(PHONE).safe, SafeArea::default());
    let safe = SafeArea {
        top: 10,
        bottom: 20,
        left: 3,
        right: 4,
    };
    assert_eq!(safe.rect_in([720, 1280]), [3, 10, 716, 1260]);
    assert_eq!(safe.rect_in([1280, 720]), safe.rect());
}
