//! Google Play screenshots (AN-2): `Play::play_store_screenshots` writes each Play Store display size, phone and
//! two tablets, as opaque PNGs at `<out>/<folder>/<NN>-<scene>.png`, which `cargo xtask screenshots <game>
//! --play-store` asks for through `LINTERNA_PLAY_STORE_SCREENSHOTS`.

use linterna::app_store::PLAY_STORE_DISPLAYS;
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

fn temp_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("linterna-play-store-{tag}-{}", std::process::id()));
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

#[test]
fn play_writes_every_google_play_display_size_for_the_game() {
    let sizes: Vec<(&str, [u32; 2])> = PLAY_STORE_DISPLAYS
        .iter()
        .map(|d| (d.folder, d.portrait))
        .collect();
    assert_eq!(
        sizes,
        [
            ("phone", [1080, 1920]),
            ("tablet-7", [1200, 1920]),
            ("tablet-10", [1600, 2560]),
        ]
    );
    let out = temp_dir("play-store");
    let written = linterna::play::<Upright>(0)
        .play_store_screenshots(&out)
        .unwrap();
    assert_eq!(written.len(), 2 * PLAY_STORE_DISPLAYS.len());
    for display in PLAY_STORE_DISPLAYS {
        let [w, h] = display.portrait;
        for name in ["01-title.png", "02-later.png"] {
            let path = out.join(display.folder).join(name);
            assert!(written.contains(&path), "{}", path.display());
            assert_eq!(png_header(&path), (w, h, 2), "{}", path.display());
        }
    }
    assert_eq!(
        linterna::PLAY_STORE_SCREENSHOTS_ENV,
        "LINTERNA_PLAY_STORE_SCREENSHOTS"
    );
    let _ = std::fs::remove_dir_all(&out);
}
