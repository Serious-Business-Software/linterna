//! App Store screenshots are of the phone and iPad builds, so they draw the way the iOS runner draws: through
//! `Game::draw_on` for a touch screen, with touch prompts rather than keyboard ones (Q-5). Desktop screenshots still
//! draw through `Game::draw`.

use linterna::app_store::{StoreDisplay, capture};
use linterna::prelude::*;
use linterna::screenshot::Screenshots;
use std::path::PathBuf;

/// Fills the virtual screen with its prompt's colour: red for the keyboard prompt, green for the tap prompt.
struct Prompted;

fn fill(color: Color, out: &mut DrawList) {
    let item = DrawItem::Fill {
        center: WorldPos::from_units(Fx::from_int(640), Fx::from_int(360)),
        half: Vec2Fx::new(Fx::from_int(640), Fx::from_int(360)),
        shape: linterna::game::FillShape::Rect,
        color: color.into(),
        layer: 0,
    };
    out.push_in(Space::Screen, 1, false, item);
}

impl Game for Prompted {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "prompted";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, _seed: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }

    fn tick(state: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *state += 1;
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, out: &mut DrawList) {
        fill(Color::Red, out);
    }

    fn draw_on(state: &u32, platform: &Platform, out: &mut DrawList) {
        if platform.prefers_touch_prompts() {
            fill(Color::Green, out);
        } else {
            Self::draw(state, out);
        }
    }

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }

    fn background(_: &u32) -> Option<Color> {
        Some(Color::Blue)
    }
}

const SMALL: StoreDisplay = StoreDisplay {
    folder: "small",
    label: "a small test display",
    portrait: [90, 160],
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("linterna-store-touch-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn png_of(image: &linterna::screenshot::RgbaImage, path: &std::path::Path) -> Vec<u8> {
    image.write_png_opaque(path).unwrap();
    std::fs::read(path).unwrap()
}

#[test]
fn the_touch_screen_is_the_device_the_ios_runner_starts_on() {
    let phone = Platform::touch_screen();
    assert!(phone.touch && phone.mobile);
    assert_eq!(phone.last_input, InputKind::Touch);
    assert!(phone.prefers_touch_prompts());
    assert_eq!(phone.safe_area, SafeArea::default());
}

#[test]
fn desktop_screenshots_draw_the_keyboard_prompt_and_phone_ones_the_tap_prompt() {
    let session = Session::<Prompted>::new(0, 1, 10).unwrap();
    let mut shots = Screenshots::new().unwrap();
    let [r, g, _, _] = shots.image(&session, [160, 90]).unwrap().pixel(80, 45);
    assert!(
        r > 200 && g < 100,
        "desktop shows the keyboard prompt: {r} {g}"
    );
    let phone = Platform::touch_screen();
    let [r, g, _, _] = shots
        .image_on(&session, [160, 90], &phone)
        .unwrap()
        .pixel(80, 45);
    assert!(g > 100 && r < 100, "a phone shows the tap prompt: {r} {g}");
}

#[test]
fn store_screenshots_draw_the_tap_prompt() {
    let out = temp_dir("capture");
    let start = || Ok(Session::<Prompted>::new(0, 1, 10)?);
    let written = capture::<Prompted>(start, &[SMALL], &out).unwrap();
    assert_eq!(written, [out.join("small/01-title.png")]);
    let stored = std::fs::read(&written[0]).unwrap();

    let session = start().unwrap();
    let mut shots = Screenshots::new().unwrap();
    let phone = shots
        .image_on(&session, [160, 90], &Platform::touch_screen())
        .unwrap();
    let desktop = shots.image(&session, [160, 90]).unwrap();
    assert_eq!(
        stored,
        png_of(&phone, &out.join("phone.png")),
        "the store shot is the phone's frame"
    );
    assert_ne!(
        stored,
        png_of(&desktop, &out.join("desktop.png")),
        "not the desktop's frame"
    );
    let _ = std::fs::remove_dir_all(&out);
}
