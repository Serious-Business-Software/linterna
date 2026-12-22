//! A `DrawItem::Video` draws in its own layer, between the items of lower and higher layers.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::video::VideoId;
use game::{DrawItem, DrawList, FillShape, Rgba, Space, View};
use render::draw_list::camera_for_view;
use render::frame::{Frame, Pipe, build_frame_on_with};
use render::video::{FrameRgba, VideoFrames};
use std::sync::Arc;

#[derive(Debug)]
struct Clip;

impl VideoFrames for Clip {
    fn frame(&self, _video: VideoId, _frame: u32) -> Option<FrameRgba> {
        Some(FrameRgba {
            width: 1,
            height: 1,
            pixels: Arc::new(vec![255; 4]),
        })
    }
}

#[test]
fn a_video_draws_above_lower_layers_and_below_higher_ones() {
    let center = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    let half = Vec2Fx::new(Fx::from_int(2), Fx::from_int(2));
    let fill = |layer| DrawItem::Fill {
        shape: FillShape::Rect,
        center,
        half,
        color: Rgba::new(255, 0, 0, 255),
        layer,
    };
    let video = DrawItem::Video {
        center,
        half,
        video: VideoId(0),
        frame: 0,
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::new(255, 255, 255, 255),
        layer: 2,
    };
    let mut list = DrawList::default();
    for (i, item) in [video, fill(3), fill(1)].into_iter().enumerate() {
        list.push_in(Space::World, i as u32, false, item);
    }
    let view = View {
        center,
        half_height: Fx::from_int(9),
    };
    let camera = camera_for_view(&view, 16.0 / 9.0);
    let screen = render::frame::screen_camera();
    let mut frame = Frame::default();
    build_frame_on_with(
        &list,
        &list,
        1.0,
        [&camera, &screen],
        Some(&Clip),
        &mut frame,
    );
    let at = frame
        .batches
        .iter()
        .position(|b| matches!(b.pipe, Pipe::Video(_)))
        .expect("a video batch");
    assert_eq!((at, frame.batches.len()), (1, 3), "fill 1, video, fill 3");
}
