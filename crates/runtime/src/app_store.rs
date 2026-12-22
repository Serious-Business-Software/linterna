//! App Store screenshots (Q3-3): every scene a game lists in `Game::store_scenes`, drawn headlessly through
//! [`Screenshots`] at each display size App Store Connect needs, the right way up for the game's orientation.
//! `cargo xtask screenshots <game> --app-store` runs the game's own binary to make them (see `linterna::Play`).

use crate::screenshot::Screenshots;
use game::Game;
use game::platform::{Orientation, Platform};
use game::session::Session;
use std::path::{Path, PathBuf};

/// One display size App Store Connect takes screenshots for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreDisplay {
    /// The folder its screenshots go in.
    pub folder: &'static str,
    /// App Store Connect's name for it.
    pub label: &'static str,
    /// Width and height in pixels when held upright.
    pub portrait: [u32; 2],
}

impl StoreDisplay {
    /// Width and height in pixels for a game played in `orientation`.
    pub fn size(&self, orientation: Orientation) -> [u32; 2] {
        let [w, h] = self.portrait;
        match orientation {
            Orientation::Portrait => [w, h],
            Orientation::Landscape => [h, w],
        }
    }
}

/// The display sizes a Linterna game (iPhone and iPad, built with the iOS 27 SDK) must provide, the largest size of
/// each. From Apple's screenshot specifications,
/// https://developer.apple.com/help/app-store-connect/reference/screenshot-specifications (read 2026-12-09):
/// Dynamic Island (medium) is required to submit; Dynamic Island (large) stands in for Face ID (large), which is
/// required on iPhone without it; 13-inch iPad is required for apps that run on iPad; and both iPhone Duo screens
/// are required from April 2027 for apps built with the iOS 27.1 SDK or later. Every other size is scaled from these.
pub const STORE_DISPLAYS: [StoreDisplay; 5] = [
    StoreDisplay {
        folder: "iphone-large",
        label: "iPhone Dynamic Island (large), 6.9-inch",
        portrait: [1320, 2868],
    },
    StoreDisplay {
        folder: "iphone-medium",
        label: "iPhone Dynamic Island (medium), 6.3-inch",
        portrait: [1206, 2622],
    },
    StoreDisplay {
        folder: "iphone-duo-outer",
        label: "iPhone Duo (outer)",
        portrait: [1398, 2034],
    },
    StoreDisplay {
        folder: "iphone-duo-inner",
        label: "iPhone Duo (inner)",
        portrait: [2007, 2853],
    },
    StoreDisplay {
        folder: "ipad-13",
        label: "iPad 13-inch",
        portrait: [2064, 2752],
    },
];

/// The display sizes Google Play Console expects for phone, 7-inch tablet, and 10-inch tablet screenshots
/// (16:9 / 16:10 high-res PNGs, turned sideways for landscape games via [`StoreDisplay::size`]).
pub const PLAY_STORE_DISPLAYS: [StoreDisplay; 3] = [
    StoreDisplay {
        folder: "phone",
        label: "Phone (16:9)",
        portrait: [1080, 1920],
    },
    StoreDisplay {
        folder: "tablet-7",
        label: "7-inch tablet",
        portrait: [1200, 1920],
    },
    StoreDisplay {
        folder: "tablet-10",
        label: "10-inch tablet",
        portrait: [1600, 2560],
    },
];

/// Draws every scene of `G::store_scenes()` at every display in `displays`, the right way up for
/// `G::ORIENTATION`, as opaque PNGs at `<out>/<folder>/<NN>-<scene>.png` (numbered from 01 in the game's order).
/// `start` makes a fresh session at tick 0 for each scene. Every display is a phone or tablet, so each scene is drawn
/// through `Game::draw_on` for [`Platform::touch_screen`], as the iOS runner draws, with touch prompts rather than
/// keyboard ones. Returns the files written, scene by scene.
pub fn capture<G: Game>(
    start: impl Fn() -> anyhow::Result<Session<G>>,
    displays: &[StoreDisplay],
    out: &Path,
) -> anyhow::Result<Vec<PathBuf>> {
    capture_in(start, displays, out, None)
}

/// [`capture`] with the game's video clips read from `videos` before the default folders.
pub fn capture_in<G: Game>(
    start: impl Fn() -> anyhow::Result<Session<G>>,
    displays: &[StoreDisplay],
    out: &Path,
    videos: Option<&Path>,
) -> anyhow::Result<Vec<PathBuf>> {
    let mut shots = Screenshots::for_game::<G>(None)?;
    if let Some(videos) = videos {
        shots.video_dir(videos);
    }
    let mut written = Vec::new();
    for (n, scene) in G::store_scenes().iter().enumerate() {
        anyhow::ensure!(
            !scene.name.is_empty() && !scene.name.contains(['/', '\\']),
            "store scene {} needs a plain file name, not {:?}",
            n + 1,
            scene.name
        );
        let mut session = start()?;
        for inputs in &scene.inputs {
            session.step(inputs);
        }
        for display in displays {
            let path = out
                .join(display.folder)
                .join(format!("{:02}-{}.png", n + 1, scene.name));
            let size = display.size(G::ORIENTATION);
            shots
                .image_on(&session, size, &Platform::touch_screen())?
                .write_png_opaque(&path)?;
            written.push(path);
        }
    }
    Ok(written)
}
