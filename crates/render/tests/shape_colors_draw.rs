//! CL contract test 7: plain shapes in `Color::Rgba` are lowered to fills and polygons, so they draw in the exact
//! colour with alpha: `Rect`, `Circle` (at 15/16 of its radius, like the palette disc), `RectEx` turned, and
//! `Number` digits; a `Color::Rgba` background clears to that colour. The colour `#3a7f20` is far from every palette
//! entry, so the nearest-palette fallback of the parent cannot pass.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::RenderPlan;
use game::{Color, DrawItem, DrawList, Rgba, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

/// 320x180 with a half height of 9 units: 10 px per unit, the origin at pixel (160, 90).
const SIZE: [u32; 2] = [320, 180];
const GREEN: Rgba = Rgba::rgb(0x3a, 0x7f, 0x20);

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn capture(list: &DrawList, background: Color) -> RgbaImage {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let plan = RenderPlan::default();
    let frame = GameFrame::still(list, &plan, view, Some(background), 255, 0, 60);
    Capturer::new()
        .expect("gpu")
        .capture_frame(&frame, SIZE)
        .unwrap()
        .0
}

fn to_srgb(l: f64) -> u8 {
    let s = if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn lin(b: u8) -> f64 {
    let s = f64::from(b) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn near(p: [u8; 4], want: [u8; 3]) -> bool {
    (0..3).all(|i| p[i].abs_diff(want[i]) <= 3)
}

const G: [u8; 3] = [0x3a, 0x7f, 0x20];
const BLACK: [u8; 3] = [10, 10, 12];

#[test]
fn an_opaque_rect_and_circle_draw_in_the_colour() {
    let mut list = DrawList::default();
    let rect = DrawItem::Rect {
        center: pos(-8, 0),
        half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
        color: Color::Rgba(GREEN),
    };
    let circle = DrawItem::Circle {
        center: pos(4, 0),
        radius: Fx::from_int(4),
        color: Color::Rgba(GREEN),
    };
    list.push(1, false, rect);
    list.push(2, false, circle);
    let image = capture(&list, Color::Black);
    assert!(near(image.pixel(80, 90), G), "{:?}", image.pixel(80, 90));
    assert!(near(image.pixel(200, 90), G), "{:?}", image.pixel(200, 90));
    // 3.85 units right of the circle's centre: inside its radius, outside 15/16 of it.
    assert!(
        near(image.pixel(238, 89), BLACK),
        "{:?}",
        image.pixel(238, 89)
    );
    assert!(near(image.pixel(233, 89), G), "{:?}", image.pixel(233, 89));
}

#[test]
fn a_half_transparent_rect_blends_in_linear_light() {
    let mut list = DrawList::default();
    let white = DrawItem::Rect {
        center: pos(0, 0),
        half: Vec2Fx::new(Fx::from_int(20), Fx::from_int(10)),
        color: Color::White,
    };
    let veil = DrawItem::Rect {
        center: pos(0, 0),
        half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
        color: Color::Rgba(GREEN.with_alpha(128)),
    };
    list.push(1, false, white);
    list.push(2, false, veil);
    let image = capture(&list, Color::Black);
    let a = 128.0 / 255.0;
    let want = G.map(|c| to_srgb(lin(c) * a + (1.0 - a)));
    assert!(
        near(image.pixel(160, 90), want),
        "{:?}, want {want:?}",
        image.pixel(160, 90)
    );
    assert!(near(image.pixel(10, 10), [255, 255, 255]));
}

#[test]
fn a_turned_rect_ex_draws_as_its_turned_box() {
    let mut list = DrawList::default();
    let item = DrawItem::RectEx {
        center: pos(0, 0),
        half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(3)),
        angle: Angle::from_degrees(45),
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        color: Color::Rgba(GREEN),
    };
    list.push(1, false, item);
    let image = capture(&list, Color::Black);
    assert!(near(image.pixel(160, 90), G));
    // A corner of the unturned box (2.8, 2.8) lies outside the turned one; (4, 0) lies inside it.
    assert!(
        near(image.pixel(188, 62), BLACK),
        "{:?}",
        image.pixel(188, 62)
    );
    assert!(near(image.pixel(199, 89), G), "{:?}", image.pixel(199, 89));
}

#[test]
fn number_digits_draw_their_cells_in_the_colour() {
    let mut list = DrawList::default();
    // One digit 8, 5 units high: 3 by 5 cells of one unit, centred on the origin.
    let item = DrawItem::Number {
        pos: pos(0, 0),
        value: 8,
        digit_height: Fx::from_int(5),
        color: Color::Rgba(GREEN),
    };
    list.push(1, false, item);
    let image = capture(&list, Color::Black);
    // The middle row is lit across; the cells between the rows are not.
    assert!(near(image.pixel(160, 90), G), "{:?}", image.pixel(160, 90));
    assert!(near(image.pixel(150, 90), G), "{:?}", image.pixel(150, 90));
    assert!(
        near(image.pixel(160, 80), BLACK),
        "{:?}",
        image.pixel(160, 80)
    );
    assert!(near(image.pixel(160, 70), G), "{:?}", image.pixel(160, 70));
}

#[test]
fn a_custom_background_clears_to_its_colour() {
    let image = capture(&DrawList::default(), Color::Rgba(GREEN));
    assert!(near(image.pixel(160, 90), G), "{:?}", image.pixel(160, 90));
}

#[test]
fn an_invisible_custom_colour_draws_nothing() {
    let mut list = DrawList::default();
    let rect = DrawItem::Rect {
        center: pos(0, 0),
        half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
        color: Color::Rgba(GREEN.with_alpha(0)),
    };
    list.push(1, false, rect);
    let image = capture(&list, Color::Black);
    assert!(near(image.pixel(160, 90), BLACK));
}
