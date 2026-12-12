//! E5 rule 5's GPU half: a portrait screen draws in its placed frame on the legacy path and the plan path; without
//! bleed an item past the frame is cut, with bleed it shows in the bar above, clips reach into the bar only with
//! bleed, and a landscape setup draws exactly as no setup.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{PostPass, PostStage, RenderPlan};
use game::{ClipRect, DrawItem, DrawList, FillShape, Rgba, Screen, ScreenSetup, Space, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

/// A phone of 393 by 852 points at 1x with 59 points at the top and 34 at the bottom: the frame is
/// `[0, 120, 393, 698]`.
const SIZE: [u32; 2] = [393, 852];
const RED: Rgba = Rgba::rgb(220, 30, 30);
const GREEN: Rgba = Rgba::rgb(30, 200, 60);
const BLUE: Rgba = Rgba::rgb(40, 60, 230);

fn view() -> View {
    View {
        center: WorldPos::default(),
        half_height: Fx::from_int(360),
    }
}

fn rect(x: i32, y: i32, w: i32, h: i32, color: Rgba) -> DrawItem {
    let half = Vec2Fx::new(Fx(w << 15), Fx(h << 15));
    DrawItem::Fill {
        center: WorldPos::from_units(Fx(x << 16).add(half.x), Fx(y << 16).add(half.y)),
        half,
        shape: FillShape::Rect,
        color,
        layer: 0,
    }
}

/// The whole frame red, a green band above it, and a blue band above it clipped to the 100 pixels over the frame.
fn list() -> DrawList {
    let mut list = DrawList::default();
    list.push_in(Space::Screen, 1, true, rect(0, 0, 720, 1280, RED));
    list.push_in(Space::Screen, 2, true, rect(0, -200, 360, 200, GREEN));
    let clip = ClipRect::new(360, -100, 360, 100);
    list.push_clipped(3, true, rect(360, -200, 360, 200, BLUE), clip);
    list
}

fn capture(setup: ScreenSetup, plan: &RenderPlan, list: &DrawList, size: [u32; 2]) -> RgbaImage {
    let mut capturer = Capturer::new().expect("a headless GPU");
    capturer.set_screen(setup);
    let frame = GameFrame::still(list, plan, view(), None, 255, 1, 60);
    capturer.capture_frame(&frame, size).expect("capture").0
}

fn rgb(image: &RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let [r, g, b, _] = image.pixel(x, y);
    [r, g, b]
}

fn is(image: &RgbaImage, x: u32, y: u32, c: Rgba) -> bool {
    let got = rgb(image, x, y);
    let want = [c.r, c.g, c.b];
    got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2)
}

fn plans() -> [RenderPlan; 2] {
    let mut post = RenderPlan::default();
    post.post(PostStage::World, PostPass::Pixelate { cell: 1 });
    [RenderPlan::default(), post]
}

fn phone(bleed: bool) -> ScreenSetup {
    ScreenSetup {
        screen: Screen::PORTRAIT.bleed(bleed),
        insets: [0, 59, 0, 34],
        phone: true,
    }
}

#[test]
fn the_frame_sits_where_it_was_placed() {
    for plan in plans() {
        for bleed in [false, true] {
            let image = capture(phone(bleed), &plan, &list(), SIZE);
            for x in [2, 196, 390] {
                assert!(is(&image, x, 122, RED), "top row of the frame at x {x}");
                assert!(is(&image, x, 815, RED), "bottom row of the frame at x {x}");
                assert!(!is(&image, x, 820, RED), "below the frame at x {x}");
            }
        }
    }
}

#[test]
fn bleed_shows_items_past_the_frame_and_clips_reach_the_bar() {
    for plan in plans() {
        let cut = capture(phone(false), &plan, &list(), SIZE);
        let bled = capture(phone(true), &plan, &list(), SIZE);
        // The green band covers virtual y -200..0, pixel rows about 11 to 120 on the left half.
        assert!(!is(&cut, 90, 60, GREEN));
        assert!(!is(&cut, 90, 116, GREEN));
        assert!(is(&bled, 90, 60, GREEN));
        assert!(is(&bled, 90, 116, GREEN));
        // The blue band is clipped to virtual y -100..0: pixel rows from 65 to 120 on the right half.
        assert!(is(&bled, 300, 100, BLUE));
        assert!(!is(&bled, 300, 50, BLUE));
        assert!(!is(&cut, 300, 100, BLUE));
    }
}

#[test]
fn a_landscape_setup_draws_as_no_setup() {
    let mut list = DrawList::default();
    list.push_in(Space::Screen, 1, true, rect(100, 100, 400, 300, RED));
    let clip = ClipRect::new(600, 200, 200, 100);
    list.push_clipped(2, true, rect(500, 150, 400, 300, BLUE), clip);
    for plan in plans() {
        for size in [[1280, 800], [640, 360], [393, 852]] {
            let frame = GameFrame::still(&list, &plan, view(), None, 255, 1, 60);
            let plain = Capturer::new()
                .expect("a headless GPU")
                .capture_frame(&frame, size)
                .expect("capture")
                .0;
            let set = capture(ScreenSetup::default(), &plan, &list, size);
            assert_eq!(plain.pixels, set.pixels, "{size:?}");
        }
    }
}
