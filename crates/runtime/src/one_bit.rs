//! One-bit games on a computer: the picture their handheld shows, as an image, without a window or a GPU. The same
//! picture is what [`crate::screenshot`] takes of such a game and what its window shows.

use crate::screenshot::RgbaImage;
use game::session::Session;
use game::{Game, Screen, ScreenFit};
pub use render_mono::{Frame, Kind, Painter, Report};
use std::path::Path;

/// `session`'s current state as the handheld shows it, one image pixel to a screen pixel, and what the picture leaves
/// out, a line each. `None` for a game without [`Game::ONE_BIT`].
pub fn described<G: Game>(session: &Session<G>) -> Option<(RgbaImage, Option<String>)> {
    described_at(session, G::SCREEN.size.map(u32::from))
}

/// [`described`] at `size` pixels, enlarged as [`enlarge`] does.
pub fn described_at<G: Game>(
    session: &Session<G>,
    size: [u32; 2],
) -> Option<(RgbaImage, Option<String>)> {
    let mut painter = Painter::new::<G>()?;
    let frame = painter.draw::<G>(session.state(), session.tick_index());
    let image = enlarge(frame, size);
    Some((image, describe(painter.report())))
}

/// [`described`] without the words.
pub fn image<G: Game>(session: &Session<G>) -> Option<RgbaImage> {
    Some(described(session)?.0)
}

/// Draws `session`'s current state and writes it to `path` as a PNG, creating its folder.
pub fn save_png<G: Game>(session: &Session<G>, path: &Path) -> anyhow::Result<()> {
    let image = image(session).ok_or_else(|| anyhow::anyhow!("{} is not a one-bit game", G::NAME));
    image?.write_png(path)
}

/// `report` in words, a line for each kind of thing left out; `None` when nothing was.
pub fn describe(report: &Report) -> Option<String> {
    let lines: Vec<&str> = report.found().map(|(kind, _)| kind.message()).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// How a one-bit game's screen goes in a window or an image: in the middle, enlarged by the largest whole number of times
/// that fits, so every pixel is the same square.
pub fn screen(screen: Screen) -> Screen {
    Screen {
        fit: ScreenFit::Whole,
        ..screen
    }
}

/// `frame` in an image of `size` pixels, where [`screen`] puts it, with black around it.
pub fn enlarge(frame: &Frame, size: [u32; 2]) -> RgbaImage {
    let whole = screen(Screen {
        size: frame.size(),
        ..Screen::LANDSCAPE
    });
    let [left, top, wide, high] = whole.place(size, [0; 4], false).rect;
    let [w, h] = frame.size().map(u32::from);
    let mut pixels = [0, 0, 0, 255].repeat(size[0] as usize * size[1] as usize);
    let near = |at: u32, wide: u32, w: u32| ((2 * at + 1) * w / (2 * wide)) as u16;
    for y in 0..high {
        let start = ((top + y) * size[0] + left) as usize * 4;
        let row = pixels[start..].chunks_exact_mut(4).take(wide as usize);
        for (x, pixel) in (0..).zip(row) {
            if frame.white(near(x, wide, w), near(y, high, h)) {
                pixel.fill(255);
            }
        }
    }
    RgbaImage {
        width: size[0],
        height: size[1],
        pixels,
    }
}
