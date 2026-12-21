//! The frame a renderer is handed, and the numbers it needs to draw it: pages and ambient light.

use fixed::{Fx, WorldPos};
use game::render::{AmbientScale, RenderPlan};
use game::{Atlas, DrawList, View};
use render_core::atlas_page::decode_pages;
use render_core::frame::ambient_linear;
use render_core::game_frame::{FrameReport, GameFrame};
use render_core::image::RgbaImage;

#[test]
fn a_still_frame_shows_one_tick_and_a_plain_plan() {
    let (list, plan) = (DrawList::default(), RenderPlan::default());
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::ONE,
    };
    let frame = GameFrame::still(&list, &plan, view, None, 200, 7, 60);
    assert!(std::ptr::eq(frame.prev, frame.curr));
    assert_eq!((frame.alpha, frame.tick, frame.ambient), (1.0, 7, 200));
    assert!(frame.is_legacy());
    assert!(FrameReport::default().warnings.is_empty());
}

#[test]
fn a_page_decodes_to_its_pixels() {
    let image = RgbaImage {
        width: 2,
        height: 1,
        pixels: vec![1, 2, 3, 255, 4, 5, 6, 128],
    };
    let page: &'static [u8] = Box::leak(image.png_bytes().unwrap().into_boxed_slice());
    let atlas = Atlas {
        pages: Box::leak(Box::new([page])),
        rects: &[],
        sprites: &[],
    };
    let pages = decode_pages(&atlas).unwrap();
    assert_eq!(pages[0].size, [2, 1]);
    assert_eq!(pages[0].rgba, image.pixels);
}

#[test]
fn ambient_light_follows_its_scale() {
    assert_eq!(ambient_linear(255, AmbientScale::Linear), 1.0);
    assert_eq!(ambient_linear(255, AmbientScale::Perceptual), 1.0);
    assert!(ambient_linear(128, AmbientScale::Perceptual) < 0.25);
}
