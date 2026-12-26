//! Resize and fold contract: the engine's own screen items, those after `DrawList::past_frame`, show in the bars beside
//! a game's frame on the legacy path and the plan path, while the game's own are still cut there and everything keeps
//! its order.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{PostPass, PostStage, RenderPlan};
use game::{DrawItem, DrawList, FillShape, Rgba, Screen, ScreenSetup, Space, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

/// The frame is `[0, 120, 393, 698]`, so virtual y -200..0 is pixel rows 11 to 120.
const SIZE: [u32; 2] = [393, 852];
const RED: Rgba = Rgba::rgb(220, 30, 30);
const GREEN: Rgba = Rgba::rgb(30, 200, 60);
const BLUE: Rgba = Rgba::rgb(40, 60, 230);

fn rect(x: i32, y: i32, w: i32, h: i32, color: Rgba, layer: i8) -> DrawItem {
    let half = Vec2Fx::new(Fx(w << 15), Fx(h << 15));
    DrawItem::Fill {
        center: WorldPos::from_units(Fx(x << 16).add(half.x), Fx(y << 16).add(half.y)),
        half,
        shape: FillShape::Rect,
        color,
        layer,
    }
}

fn capture(plan: &RenderPlan, list: &DrawList) -> RgbaImage {
    let mut capturer = Capturer::new().expect("a headless GPU");
    capturer.set_screen(ScreenSetup {
        screen: Screen::PORTRAIT.bleed(false),
        insets: [0, 59, 0, 34],
        phone: true,
    });
    let view = View {
        center: WorldPos::default(),
        half_height: Fx::from_int(360),
    };
    let frame = GameFrame::still(list, plan, view, None, 255, 1, 60);
    capturer.capture_frame(&frame, SIZE).expect("capture").0
}

fn is(image: &RgbaImage, x: u32, y: u32, c: Rgba) -> bool {
    let [r, g, b, _] = image.pixel(x, y);
    let pairs = [(r, c.r), (g, c.g), (b, c.b)];
    pairs.iter().all(|(a, b)| a.abs_diff(*b) <= 2)
}

fn plans() -> [RenderPlan; 2] {
    let mut post = RenderPlan::default();
    post.post(PostStage::World, PostPass::Pixelate { cell: 1 });
    [RenderPlan::default(), post]
}

/// The game's red on the left half and its blue panel, a layer up, on the right, both reaching over the frame's top.
fn game() -> DrawList {
    let mut list = DrawList::default();
    list.push_in(Space::World, 1, true, rect(-50, -50, 100, 100, BLUE, 0));
    list.push_in(Space::Screen, 1, true, rect(0, -200, 360, 600, RED, 0));
    list.push_in(Space::Screen, 2, true, rect(360, -200, 360, 600, BLUE, 1));
    list
}

#[test]
fn a_control_in_the_bar_shows_and_the_games_items_do_not() {
    let mut list = game();
    list.past_frame();
    // Across both halves, from the bar into the frame, on the red's layer.
    list.push_in(Space::Screen, 3, true, rect(100, -150, 520, 300, GREEN, 0));
    for plan in plans() {
        let image = capture(&plan, &list);
        assert!(is(&image, 100, 80, GREEN), "in the bar");
        assert!(is(&image, 250, 80, GREEN), "in the bar, by the panel");
        assert!(is(&image, 100, 160, GREEN), "over the red");
        assert!(is(&image, 250, 160, BLUE), "under the panel");
        assert!(!is(&image, 20, 80, RED), "the game's own is cut");
        assert!(!is(&image, 380, 80, BLUE), "the game's own is cut");
        assert!(is(&image, 20, 160, RED));
        assert!(is(&image, 196, 426, BLUE), "the world is there");
    }
}

#[test]
fn a_control_inside_the_frame_changes_no_pixel() {
    let pad = rect(100, 100, 520, 300, GREEN, 0);
    let mut plain = game();
    plain.push_in(Space::Screen, 3, true, pad.clone());
    let mut marked = game();
    marked.past_frame();
    marked.push_in(Space::Screen, 3, true, pad);
    for plan in plans() {
        assert_eq!(
            capture(&plan, &plain).pixels,
            capture(&plan, &marked).pixels
        );
    }
}

#[test]
fn a_cleared_list_starts_again() {
    let mut list = game();
    list.past_frame();
    list.push_in(Space::Screen, 3, true, rect(0, 0, 9, 9, GREEN, 0));
    assert!(!list.is_past_frame(2) && list.is_past_frame(3));
    assert!(list.clone().is_past_frame(3));
    list.clear();
    list.push_in(Space::Screen, 1, true, rect(0, 0, 9, 9, GREEN, 0));
    assert!(!list.is_past_frame(0));
}
