//! An enlarged frame of a sharp provider keeps its pixels as squares; any other is smoothed as before.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::RenderPlan;
use game::video::VideoId;
use game::{DrawItem, DrawList, Rgba, Space, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::video::{FrameRgba, VideoFrames};
use std::sync::Arc;

/// A 4 by 4 checkerboard of black and white.
#[derive(Debug)]
struct Checks {
    sharp: bool,
    pixels: Arc<Vec<u8>>,
}

impl VideoFrames for Checks {
    fn frame(&self, _: VideoId, _: u32) -> Option<FrameRgba> {
        Some(FrameRgba {
            width: 4,
            height: 4,
            pixels: self.pixels.clone(),
        })
    }

    fn sharp(&self) -> bool {
        self.sharp
    }
}

/// The board over the whole of a 48 by 27 output's middle, 6 pixels to a square: how many pixels are neither black
/// nor white, and how many are not what the board has there.
fn draw(capturer: &mut Capturer, sharp: bool) -> [usize; 2] {
    let board = |i: usize| {
        if (i % 4 + i / 4).is_multiple_of(2) {
            255
        } else {
            0
        }
    };
    let pixels = (0..16)
        .flat_map(|i| [board(i), board(i), board(i), 255])
        .collect();
    let checks = Checks {
        sharp,
        pixels: Arc::new(pixels),
    };
    let center = WorldPos::from_units(Fx::from_int(640), Fx::from_int(360));
    let mut list = DrawList::default();
    let item = DrawItem::Video {
        center,
        half: Vec2Fx::new(Fx::from_int(160), Fx::from_int(160)),
        video: VideoId(0),
        frame: 0,
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::new(255, 255, 255, 255),
        layer: 0,
    };
    list.push_in(Space::Screen, 0, false, item);
    let plan = RenderPlan::default();
    let view = View {
        center,
        half_height: Fx::ONE,
    };
    let frame = GameFrame::still(&list, &plan, view, None, 255, 0, 60).with_videos(&checks);
    // 320 units of the 1280 are 24 of these 96 pixels.
    let (image, _) = capturer.capture_frame(&frame, [96, 54]).expect("a capture");
    let (mut grey, mut wrong) = (0, 0);
    for (x, y) in (0..24).flat_map(|y| (0..24).map(move |x| (x, y))) {
        let light = image.pixel(36 + x, 15 + y)[0];
        grey += usize::from(!matches!(light, 0 | 255));
        wrong += usize::from(light != board((y / 6 * 4 + x / 6) as usize));
    }
    [grey, wrong]
}

#[test]
fn a_sharp_provider_keeps_square_pixels() {
    let mut capturer = Capturer::new().expect("an adapter");
    let [grey, _] = draw(&mut capturer, false);
    assert!(grey > 100, "smoothed: {grey}");
    assert_eq!(draw(&mut capturer, true), [0, 0]);
    assert_eq!(draw(&mut capturer, false)[0], grey, "and back");
}
