//! Captures can draw the widgets as the game does (HG-11): with the theme and strings of its `Play` rather than the
//! default ones, in screenshots, clips and store screenshots.

use linterna::app_store::STORE_DISPLAYS;
use linterna::clip::{ClipSpec, clip_frames, clip_frames_in};
use linterna::prelude::*;
use linterna::screenshot::{Look, RgbaImage, Screenshots};
use std::sync::atomic::{AtomicU32, Ordering};

const SIZE: [u32; 2] = [160, 90];

/// A dialog over red, whose scrim covers the whole screen.
struct Asking;

impl Game for Asking {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "asking";
    const TICK_RATE: u32 = 30;

    fn init(config: &u32, _seed: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }

    fn tick(state: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *state += 1;
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }

    fn background(_: &u32) -> Option<Color> {
        Some(Color::Red)
    }

    fn ui(_: &u32, ui: &mut UiTree) {
        ui.modal(WidgetId::of("ask", 0), Place::screen(Anchor::Center), |n| {
            n.button(WidgetId::of("ok", 0), "OK");
        });
    }
}

/// The game with the default theme but a solid green scrim.
fn play() -> linterna::Play<Asking> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/theme/default.json");
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("#000000b3"));
    linterna::play::<Asking>(0).ui_theme_json(text.replace("#000000b3", "#00ff00ff").leak())
}

/// Whether the scrim beside the dialog is green.
fn is_green(image: &RgbaImage) -> bool {
    let [r, g, b, _] = image.pixel(image.width / 8, image.height / 2);
    r < 10 && g > 245 && b < 10
}

fn session() -> Session<Asking> {
    Session::new(0, 1, 10).unwrap()
}

#[test]
fn a_screenshot_takes_the_games_host() {
    let mut shots = Screenshots::new().unwrap();
    assert!(!is_green(&shots.image(&session(), SIZE).unwrap()));
    shots.set_ui(play().ui_host());
    assert!(is_green(&shots.image(&session(), SIZE).unwrap()));
}

#[test]
fn a_clip_takes_a_look() {
    let mut session = session();
    session.step(&Inputs::default());
    let replay = session.record();
    let spec = ClipSpec {
        from: 0,
        to: 1,
        every: 1,
        size: SIZE,
    };
    let plain = clip_frames::<Asking>(&replay, &spec).unwrap();
    assert!(!plain.iter().any(is_green));
    let host = play().ui_host();
    let look = Look {
        videos: None,
        ui: Some(&host),
    };
    let dressed = clip_frames_in::<Asking>(&replay, &spec, look).unwrap();
    assert_eq!(dressed.len(), 2);
    assert!(dressed.iter().all(is_green));
}

#[test]
fn store_screenshots_are_the_games_own() {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    let name = format!("linterna-captures-theme-{}-{call}", std::process::id());
    let out = std::env::temp_dir().join(name);
    let written = play().app_store_screenshots(&out).unwrap();
    let mut shots = Screenshots::new().unwrap();
    shots.set_ui(play().ui_host());
    let size = STORE_DISPLAYS[0].size(Asking::ORIENTATION);
    let phone = Platform::touch_screen();
    let expected = shots.image_on(&session(), size, &phone).unwrap();
    assert!(is_green(&expected));
    let path = out.join("expected.png");
    expected.write_png_opaque(&path).unwrap();
    assert!(std::fs::read(&written[0]).unwrap() == std::fs::read(&path).unwrap());
    std::fs::remove_dir_all(&out).unwrap();
}
