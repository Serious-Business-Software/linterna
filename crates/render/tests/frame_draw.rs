//! Drawing frames: shapes look exactly as before, and screen items sit in a letterboxed 1280x720 virtual screen
//! whatever the camera does.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, Space, View};
use render::capture::Capturer;
use render::draw_list::{build_draw_list, camera_for_view};
use render::gpu::Gpu;
use render::pipeline::{OFFSCREEN_FORMAT, SpriteRenderer, render_offscreen};
use render::readback::RgbaImage;

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn view(center: WorldPos) -> View {
    View {
        center,
        half_height: Fx::from_int(9),
    }
}

fn rect(x: i32, y: i32, half: i32, color: Color) -> DrawItem {
    DrawItem::Rect {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(half), Fx::from_int(half)),
        color,
    }
}

fn capture(list: &DrawList, center: WorldPos, size: [u32; 2]) -> RgbaImage {
    Capturer::new()
        .expect("gpu")
        .capture(list, &view(center), size)
        .unwrap()
}

fn is_background(p: [u8; 4]) -> bool {
    p[0] < 70 && p[1] < 70 && p[2] < 90
}

#[test]
fn shapes_draw_the_same_pixels_through_frames() {
    let mut list = DrawList::default();
    list.push(1, false, rect(-3, 1, 2, Color::Green));
    let circle = DrawItem::Circle {
        center: pos(4, -2),
        radius: Fx::from_int(2),
        color: Color::Orange,
    };
    list.push(2, false, circle);
    let number = DrawItem::Number {
        pos: pos(0, 5),
        value: 2026,
        digit_height: Fx::from_int(3),
        color: Color::White,
    };
    list.push(3, false, number);
    let size = [320, 180];
    let gpu = Gpu::new_headless().expect("gpu");
    let mut renderer = SpriteRenderer::new(&gpu, OFFSCREEN_FORMAT);
    let camera = camera_for_view(&view(pos(0, 0)), 16.0 / 9.0);
    let mut old = Vec::new();
    build_draw_list(&DrawList::default(), &list, 1.0, &camera, &mut old);
    let before = render_offscreen(&gpu, &mut renderer, size, &camera, &old).unwrap();
    assert_eq!(capture(&list, pos(0, 0), size), before);
}

#[test]
fn screen_items_stay_in_the_letterbox_when_the_camera_moves() {
    // 400x400: the 16:9 letterbox is 400x225 at y 87, 0.3125 px per virtual pixel.
    let mut list = DrawList::default();
    list.push(1, false, rect(0, 0, 1, Color::Blue));
    list.push_in(Space::Screen, 2, false, rect(640, 360, 160, Color::Red));
    list.push_in(Space::Screen, 3, false, rect(0, 0, 32, Color::Red));
    list.push_in(Space::Screen, 4, false, rect(1100, 100, 32, Color::Green));
    let red = |p: [u8; 4]| p[0] > 200 && p[1] < 80;
    let green = |p: [u8; 4]| p[1] > 150 && p[0] < 100;
    for center in [pos(0, 0), pos(900, -40)] {
        let image = capture(&list, center, [400, 400]);
        assert!(red(image.pixel(200, 200)), "centre, over the world");
        assert!(!red(image.pixel(200, 140)), "above the big rect");
        assert!(
            red(image.pixel(4, 91)),
            "the top left corner of the letterbox"
        );
        assert!(is_background(image.pixel(4, 80)), "the bar above it");
        assert!(green(image.pixel(344, 118)), "y points down");
        assert!(!green(image.pixel(344, 282)), "not mirrored to the bottom");
    }
}
