//! Fills: rectangles and ellipses in any colour with alpha, in the world or on the screen, ordered by layer with
//! sprites and text, and blended over what is below. The named palette colours keep their values.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Space, View};
use render::capture::Capturer;
use render::draw_list::camera_for_view;
use render::frame::{FILL_BIT, Frame, Pipe, build_frame};
use render::pipeline::color_srgb;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [1280, 720];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn fill(x: i32, y: i32, half: [i32; 2], shape: FillShape, color: Rgba, layer: i8) -> DrawItem {
    DrawItem::Fill {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(half[0]), Fx::from_int(half[1])),
        shape,
        color,
        layer,
    }
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(360),
    }
}

fn frame(list: &DrawList) -> Frame {
    let camera = camera_for_view(&view(), 16.0 / 9.0);
    let mut out = Frame::default();
    build_frame(list, list, 1.0, &camera, &mut out);
    out
}

fn capture(list: &DrawList) -> RgbaImage {
    Capturer::new()
        .expect("gpu")
        .capture(list, &view(), SIZE)
        .unwrap()
}

fn pixel(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    img.pixels[i..i + 4].try_into().unwrap()
}

#[test]
fn palette_colours_convert_to_rgba() {
    assert_eq!(Rgba::from(Color::Red), Rgba::rgb(230, 60, 60));
    assert_eq!(Color::Red.with_alpha(128), Rgba::new(230, 60, 60, 128));
    assert_eq!(Rgba::from(Color::Clear).a, 0);
    assert_eq!(Color::Clear.with_alpha(200).a, 0);
    assert_eq!(Rgba::new(1, 2, 3, 4).packed(), 0x0403_0201);
    assert_eq!(Rgba::rgb(9, 9, 9).with_alpha(7).a, 7);
    for color in [Color::White, Color::Dim, Color::Pink, Color::Black] {
        assert_eq!(color.srgb(), color_srgb(color));
    }
}

#[test]
fn fills_are_atlas_instances_ordered_by_layer() {
    let mut list = DrawList::default();
    let band = Color::Black.with_alpha(128);
    list.push_in(
        Space::Screen,
        1,
        true,
        fill(640, 360, [640, 80], FillShape::Rect, band, 5),
    );
    let ball = Rgba::rgb(10, 20, 30);
    list.push(2, true, fill(0, 0, [4, 2], FillShape::Ellipse, ball, -1));
    let hidden = Rgba::new(255, 255, 255, 0);
    list.push(3, true, fill(0, 0, [4, 4], FillShape::Rect, hidden, 0));
    let f = frame(&list);
    assert_eq!(f.sprites.len(), 2, "a fill with no alpha is not drawn");
    assert!(f.batches.iter().all(|b| b.pipe == Pipe::Atlas));
    let world = f.sprites[0];
    assert_eq!(world.packed, FILL_BIT);
    assert_eq!(world.rect, [ball.packed(), 1]);
    assert_eq!(world.half, [4.0, 2.0]);
    let screen = f.sprites[1];
    assert_eq!(screen.rect, [band.packed(), 0]);
    assert_eq!(f.batches.last().unwrap().space, Space::Screen);
}

#[test]
fn a_translucent_band_darkens_what_is_below_and_an_ellipse_keeps_its_corners_clear() {
    let mut list = DrawList::default();
    list.push_in(
        Space::Screen,
        1,
        true,
        DrawItem::Rect {
            center: pos(640, 360),
            half: Vec2Fx::new(Fx::from_int(640), Fx::from_int(360)),
            color: Color::White,
        },
    );
    let band = Color::Black.with_alpha(128);
    list.push_in(
        Space::Screen,
        2,
        true,
        fill(640, 360, [640, 60], FillShape::Rect, band, 3),
    );
    let red = Rgba::rgb(230, 0, 0);
    list.push_in(
        Space::Screen,
        3,
        true,
        fill(200, 150, [100, 100], FillShape::Ellipse, red, 3),
    );
    let img = capture(&list);
    assert_eq!(pixel(&img, 640, 100)[..3], [255, 255, 255]);
    let mid = pixel(&img, 640, 360);
    assert!(
        (170..=200).contains(&mid[0]) && mid[0] == mid[1] && mid[1] == mid[2],
        "half black over white is a middle grey: {mid:?}"
    );
    let inside = pixel(&img, 200, 150);
    assert!(inside[0] > 220 && inside[1] < 10, "{inside:?}");
    assert_eq!(
        pixel(&img, 110, 60)[..3],
        [255, 255, 255],
        "the corner of the ellipse's box stays clear"
    );
    let rim = pixel(&img, 200, 52);
    assert!(rim[0] > 220, "the ellipse reaches its box's edge: {rim:?}");
}
