//! The video texture slots on the GPU: each drawn item shows its own frame's pixels, a slot uploads only when
//! its frame changes, and pixels of the wrong size draw nothing.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::RenderPlan;
use game::video::VideoId;
use game::{DrawItem, DrawList, Rgba, Space, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::video::{FrameRgba, VideoFrames, video_slots};
use std::sync::Arc;

/// Frame 0 is red, 1 green, 2 blue, 3 white, 4 yellow, each 2 by 2; frame 9 claims more pixels than it holds.
#[derive(Debug)]
struct Clip {
    pixels: Vec<Arc<Vec<u8>>>,
}

fn clip() -> Clip {
    let colors = [
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
        [255; 3],
        [255, 255, 0],
    ];
    let pixels = colors
        .iter()
        .map(|[r, g, b]| Arc::new([*r, *g, *b, 255].repeat(4)))
        .collect();
    Clip { pixels }
}

impl VideoFrames for Clip {
    fn frame(&self, _video: VideoId, frame: u32) -> Option<FrameRgba> {
        let (width, pixels) = match frame {
            9 => (64, self.pixels[0].clone()),
            n => (2, self.pixels.get(n as usize)?.clone()),
        };
        Some(FrameRgba {
            width,
            height: 2,
            pixels,
        })
    }
}

/// A 4 by 4 unit quad of `frame` centred `x` units right of the middle.
fn item(frame: u32, x: i32) -> DrawItem {
    DrawItem::Video {
        center: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
        half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
        video: VideoId(0),
        frame,
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::new(255, 255, 255, 255),
        layer: 0,
    }
}

/// The pixel at the centre of each item of `items`, drawn 2 pixels to the unit into 64 by 36.
fn draw(capturer: &mut Capturer, clip: &Clip, items: &[(u32, i32)]) -> Vec<[u8; 3]> {
    let mut list = DrawList::default();
    for (i, (frame, x)) in items.iter().enumerate() {
        list.push_in(Space::World, i as u32, false, item(*frame, *x));
    }
    let plan = RenderPlan::default();
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    };
    let frame = GameFrame::still(&list, &plan, view, None, 255, 0, 60).with_videos(clip);
    let (image, _) = capturer.capture_frame(&frame, [64, 36]).expect("a capture");
    let at = |x: i32| image.pixel((32 + 2 * x) as u32, 18);
    items
        .iter()
        .map(|(_, x)| at(*x)[..3].try_into().unwrap())
        .collect()
}

#[test]
fn each_item_shows_its_own_frame_and_only_new_frames_upload() {
    let clip = clip();
    let mut capturer = Capturer::new().expect("an adapter");
    let uploads = |c: &mut Capturer| c.composer().renderer().video_uploads();
    let two = [(0, -8), (1, 8)];
    let shown = draw(&mut capturer, &clip, &two);
    assert_eq!(shown, [[255, 0, 0], [0, 255, 0]]);
    assert_eq!(uploads(&mut capturer), 2);
    assert_eq!(draw(&mut capturer, &clip, &two), shown);
    assert_eq!(uploads(&mut capturer), 2, "the same frames stay uploaded");
    let next = draw(&mut capturer, &clip, &[(0, -8), (2, 8)]);
    assert_eq!(next, [[255, 0, 0], [0, 0, 255]]);
    assert_eq!(uploads(&mut capturer), 3, "one slot changed");
}

#[test]
fn a_fifth_frame_and_a_wrong_sized_one_draw_nothing() {
    let clip = clip();
    let mut capturer = Capturer::new().expect("an adapter");
    let empty = draw(&mut capturer, &clip, &[(77, 0)])[0];
    let five = [(0, -12), (1, -6), (2, 0), (3, 6), (4, 12)];
    let shown = draw(&mut capturer, &clip, &five);
    assert_eq!(shown[3], [255; 3]);
    assert_eq!(shown[4], empty);
    assert_eq!(draw(&mut capturer, &clip, &[(9, 0)])[0], empty);
    let mut list = DrawList::default();
    list.push_in(Space::World, 0, false, item(9, 0));
    let slots = video_slots(&list, Some(&clip));
    assert_eq!(
        slots.draws[0].omitted.as_deref(),
        Some("bad video frame size")
    );
}
