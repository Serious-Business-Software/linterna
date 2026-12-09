//! App Store screenshots (Q3-3): each of a game's `store_scenes` (by default only its first state, `title`) is drawn
//! headlessly at every display size App Store Connect needs, the right way up for the game's orientation, as an
//! opaque PNG at `<out>/<folder>/<NN>-<scene>.png`. `Play::app_store_screenshots` is what `Play::run` does when
//! `cargo xtask screenshots <game> --app-store` sets `LINTERNA_APP_STORE_SCREENSHOTS`.

use linterna::app_store::{STORE_DISPLAYS, StoreDisplay, capture};
use linterna::prelude::*;
use std::path::{Path, PathBuf};

/// Red until tick 10, then blue; upright, with a scene before and after the change.
struct Upright;

impl Game for Upright {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "upright";
    const TICK_RATE: u32 = 60;
    const ORIENTATION: Orientation = Orientation::Portrait;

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

    fn background(state: &u32) -> Option<Color> {
        Some(if *state < 10 { Color::Red } else { Color::Blue })
    }

    fn store_scenes() -> Vec<StoreScene> {
        vec![
            StoreScene::new("title"),
            StoreScene::new("later").wait(4).hold(Inputs::default(), 8),
        ]
    }
}

/// The same game with the default scenes, played sideways.
struct Sideways;

impl Game for Sideways {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "sideways";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, seed: u32) -> Result<u32, ConfigError> {
        Upright::init(config, seed)
    }

    fn tick(state: &mut u32, inputs: &Inputs, ctx: &mut TickCtx) {
        Upright::tick(state, inputs, ctx)
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        Upright::hash(state, h)
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(state: &u32) -> View {
        Upright::view(state)
    }
}

/// A scene whose name is a path.
struct Sneaky;

impl Game for Sneaky {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "sneaky";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, seed: u32) -> Result<u32, ConfigError> {
        Upright::init(config, seed)
    }

    fn tick(state: &mut u32, inputs: &Inputs, ctx: &mut TickCtx) {
        Upright::tick(state, inputs, ctx)
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        Upright::hash(state, h)
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(state: &u32) -> View {
        Upright::view(state)
    }

    fn store_scenes() -> Vec<StoreScene> {
        vec![StoreScene::new("../escape")]
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("linterna-app-store-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Width, height and PNG colour type (2 is RGB, 6 is RGBA) from the file's header.
fn png_header(path: &Path) -> (u32, u32, u8) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let word = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    (word(16), word(20), bytes[25])
}

const SMALL: StoreDisplay = StoreDisplay {
    folder: "small",
    label: "a small test display",
    portrait: [90, 160],
};

#[test]
fn the_table_has_the_required_sizes_of_each_display() {
    let sizes: Vec<(&str, [u32; 2])> = STORE_DISPLAYS
        .iter()
        .map(|d| (d.folder, d.portrait))
        .collect();
    assert_eq!(
        sizes,
        [
            ("iphone-large", [1320, 2868]),
            ("iphone-medium", [1206, 2622]),
            ("iphone-duo-outer", [1398, 2034]),
            ("iphone-duo-inner", [2007, 2853]),
            ("ipad-13", [2064, 2752]),
        ]
    );
    let ipad = STORE_DISPLAYS[4];
    assert_eq!(ipad.size(Orientation::Portrait), [2064, 2752]);
    assert_eq!(ipad.size(Orientation::Landscape), [2752, 2064]);
}

#[test]
fn each_scene_is_drawn_after_its_inputs_as_an_opaque_png() {
    let out = temp_dir("scenes");
    let start = || Ok(Session::<Upright>::new(0, 1, 10)?);
    let written = capture::<Upright>(start, &[SMALL], &out).unwrap();
    let title = out.join("small/01-title.png");
    let later = out.join("small/02-later.png");
    assert_eq!(written, [title.clone(), later.clone()]);
    assert_eq!(png_header(&title), (90, 160, 2));
    assert_eq!(png_header(&later), (90, 160, 2));
    assert_ne!(
        std::fs::read(&title).unwrap(),
        std::fs::read(&later).unwrap(),
        "the later scene is past tick 10, so blue, not red"
    );
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn the_default_scene_is_the_title_turned_for_a_landscape_game() {
    let out = temp_dir("default");
    let start = || Ok(Session::<Sideways>::new(0, 1, 10)?);
    let written = capture::<Sideways>(start, &[SMALL], &out).unwrap();
    assert_eq!(written, [out.join("small/01-title.png")]);
    assert_eq!(png_header(&written[0]), (160, 90, 2));
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn a_scene_name_must_be_a_plain_file_name() {
    let out = temp_dir("sneaky");
    let start = || Ok(Session::<Sneaky>::new(0, 1, 10)?);
    let error = capture::<Sneaky>(start, &[SMALL], &out)
        .unwrap_err()
        .to_string();
    assert!(error.contains("plain file name"), "{error}");
    assert!(!out.exists());
}

#[test]
fn play_writes_every_display_size_for_the_game() {
    let out = temp_dir("play");
    let written = linterna::play::<Upright>(0)
        .app_store_screenshots(&out)
        .unwrap();
    assert_eq!(written.len(), 2 * STORE_DISPLAYS.len());
    for display in STORE_DISPLAYS {
        let [w, h] = display.portrait;
        for name in ["01-title.png", "02-later.png"] {
            let path = out.join(display.folder).join(name);
            assert!(written.contains(&path), "{}", path.display());
            assert_eq!(png_header(&path), (w, h, 2), "{}", path.display());
        }
    }
    assert_eq!(
        linterna::APP_STORE_SCREENSHOTS_ENV,
        "LINTERNA_APP_STORE_SCREENSHOTS"
    );
    let _ = std::fs::remove_dir_all(&out);
}
