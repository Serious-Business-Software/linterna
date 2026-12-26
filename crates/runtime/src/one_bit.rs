//! One-bit games on a computer: the picture their handheld shows, as an image, without a window or a GPU. The same
//! picture is what [`crate::screenshot`] takes of such a game and what its window shows.

use crate::screenshot::RgbaImage;
use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::session::Session;
use game::video::VideoId;
use game::{Color, DrawItem, DrawList, Game, RenderPlan, Rgba, Screen, ScreenFit, Space, View};
use render::compose::GameFrame;
use render::video::{FrameRgba, VideoFrames};
pub use render_mono::{Frame, Kind, Painter, Report};
use std::path::Path;
use std::sync::Arc;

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

/// The window of a one-bit game: its picture as one item that fills the game's screen, for the engine's own overlays
/// to go on top of.
pub struct Display {
    painter: Painter,
    list: DrawList,
    plan: RenderPlan,
    picture: Picture,
    told: Vec<Kind>,
}

/// The pixels of the last picture, for the renderer.
#[derive(Debug)]
struct Picture(FrameRgba);

impl VideoFrames for Picture {
    fn frame(&self, _: VideoId, _: u32) -> Option<FrameRgba> {
        Some(self.0.clone())
    }

    fn sharp(&self) -> bool {
        true
    }
}

impl Display {
    /// `None` for a game without [`Game::ONE_BIT`].
    pub fn new<G: Game>() -> Option<Display> {
        let painter = Painter::new::<G>()?;
        let [w, h] = G::SCREEN.size.map(i32::from);
        let mut list = DrawList::default();
        let item = DrawItem::Video {
            center: WorldPos::from_units(Fx::ratio(w, 2), Fx::ratio(h, 2)),
            half: Vec2Fx::new(Fx::ratio(w, 2), Fx::ratio(h, 2)),
            video: VideoId(0),
            frame: 0,
            source: None,
            angle: Angle::ZERO,
            flip_x: false,
            flip_y: false,
            tint: Rgba::rgb(255, 255, 255),
            layer: 0,
        };
        list.push_in(Space::Screen, 0, true, item);
        let picture = Picture(rgba(painter.frame()));
        Some(Display {
            painter,
            list,
            plan: RenderPlan::default(),
            picture,
            told: Vec::new(),
        })
    }

    /// Draws `state`, and gives what no picture before this one left out, each once in the display's life.
    pub fn show<G: Game>(&mut self, state: &G::State, tick: u32) -> Vec<Kind> {
        let picture = rgba(self.painter.draw::<G>(state, tick));
        // The same pixels stay on the GPU.
        if picture != self.picture.0 {
            self.picture = Picture(picture);
        }
        let found = self.painter.report().found().map(|(kind, _)| kind);
        let new: Vec<Kind> = found.filter(|kind| !self.told.contains(kind)).collect();
        self.told.extend(&new);
        new
    }

    /// The picture, for overlays to be drawn after.
    pub fn list(&self) -> &DrawList {
        &self.list
    }

    /// The window's frame of `list`, which is [`Display::list`] with any overlays: nothing is blended between two ticks,
    /// as a handheld does not either, and black is around the picture.
    pub fn frame<'a>(&'a self, list: &'a DrawList, tick: u32, tick_rate: u32) -> GameFrame<'a> {
        // Nothing here is in the world, so any view will do.
        let view = View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        };
        let black = Some(Color::Rgba(Rgba::rgb(0, 0, 0)));
        GameFrame::still(list, &self.plan, view, black, 255, tick, tick_rate)
            .with_videos(&self.picture)
    }
}

fn rgba(frame: &Frame) -> FrameRgba {
    let [width, height] = frame.size();
    let image = enlarge(frame, [width, height].map(u32::from));
    FrameRgba {
        width,
        height,
        pixels: Arc::new(image.pixels),
    }
}
