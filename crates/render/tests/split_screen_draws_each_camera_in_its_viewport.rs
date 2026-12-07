//! Render contract conformance test 18: with two and with four cameras, each camera's rectangle shows exactly what
//! that camera alone draws at the rectangle's size, a camera's clear colour fills only its rectangle, and screen items
//! draw once over all of them. The references are captures of one full-screen camera at each rectangle's size, so
//! no golden image is stored.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, Viewport};
use game::{Color, DrawItem, DrawList, Rgba, Space, View};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];
const THIRD: Fx = Fx(21627);

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x) + THIRD, Fx::from_int(y) + THIRD)
}

fn view(x: i32, y: i32) -> View {
    View {
        center: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        half_height: Fx::from_int(9),
    }
}

/// Shapes spread over the world, and with `hud` a yellow screen bar over output pixels 150 to 170 by 5 to 25.
fn scene(hud: bool) -> DrawList {
    let mut list = DrawList::default();
    let colors = [
        Color::Red,
        Color::Green,
        Color::Blue,
        Color::White,
        Color::Orange,
    ];
    for (i, c) in colors.into_iter().enumerate() {
        let i = i as i32;
        let rect = DrawItem::Rect {
            center: pos(-12 + 6 * i, 5 - 3 * i),
            half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(2)),
            color: c,
        };
        list.push(i as u32 + 1, false, rect);
        let disc = DrawItem::Circle {
            center: pos(10 - 5 * i, -6 + 4 * i),
            radius: Fx::from_int(2),
            color: c,
        };
        list.push(i as u32 + 10, false, disc);
    }
    if hud {
        let bar = DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(640), Fx::from_int(60)),
            half: Vec2Fx::new(Fx::from_int(40), Fx::from_int(40)),
            color: Color::Yellow,
        };
        list.push_in(Space::Screen, 20, false, bar);
    }
    list
}

fn capture(list: &DrawList, plan: &RenderPlan, background: Color, size: [u32; 2]) -> RgbaImage {
    let mut capturer = Capturer::new().expect("gpu");
    let frame = GameFrame::still(list, plan, view(0, 0), Some(background), 255, 1, 60);
    let (image, report) = capturer.capture_frame(&frame, size).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    image
}

/// What one camera on `view` draws alone at `size`, over `background`.
fn alone(view: View, background: Color, size: [u32; 2]) -> RgbaImage {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view));
    capture(&scene(false), &plan, background, size)
}

/// `image` with `part` pasted at `at`.
fn paste(image: &mut RgbaImage, part: &RgbaImage, at: [u32; 2]) {
    for y in 0..part.height {
        for x in 0..part.width {
            let i = (((at[1] + y) * image.width + at[0] + x) * 4) as usize;
            image.pixels[i..i + 4].copy_from_slice(&part.pixel(x, y));
        }
    }
}

fn with_hud(mut image: RgbaImage) -> RgbaImage {
    let [r, g, b] = Color::Yellow.srgb();
    for y in 5..25 {
        for x in 150..170 {
            let i = ((y * image.width + x) * 4) as usize;
            image.pixels[i..i + 4].copy_from_slice(&[r, g, b, 255]);
        }
    }
    image
}

#[test]
fn split_screen_draws_each_camera_in_its_viewport() {
    let dim = Rgba::rgb(42, 47, 58);
    assert_eq!(Color::Dim.srgb(), [42, 47, 58]);

    // Two cameras side by side; the right one clears to the dim colour over the black background.
    let mut plan = RenderPlan::default();
    plan.camera(
        CameraId(0),
        CameraDesc::new(view(-4, 0)).viewport(Viewport::LEFT_HALF),
    );
    let right = CameraDesc::new(view(5, 2))
        .viewport(Viewport::RIGHT_HALF)
        .clear(dim);
    plan.camera(CameraId(1), right);
    let split = capture(&scene(true), &plan, Color::Black, SIZE);
    let mut expected = RgbaImage {
        width: SIZE[0],
        height: SIZE[1],
        pixels: vec![0; (SIZE[0] * SIZE[1] * 4) as usize],
    };
    paste(
        &mut expected,
        &alone(view(-4, 0), Color::Black, [160, 180]),
        [0, 0],
    );
    paste(
        &mut expected,
        &alone(view(5, 2), Color::Dim, [160, 180]),
        [160, 0],
    );
    check(&split, &with_hud(expected.clone()), Class::Near).unwrap();

    // Four quadrants on four views, the fourth clearing to the dim colour.
    let views = [view(-6, 3), view(6, 3), view(-6, -3), view(6, -3)];
    let mut plan = RenderPlan::default();
    for (i, v) in views.into_iter().enumerate() {
        let mut desc = CameraDesc::new(v).viewport(Viewport::quadrant(i as u8));
        if i == 3 {
            desc = desc.clear(dim);
        }
        plan.camera(CameraId(i as u8), desc);
    }
    let quads = capture(&scene(true), &plan, Color::Black, SIZE);
    for (i, v) in views.into_iter().enumerate() {
        let background = if i == 3 { Color::Dim } else { Color::Black };
        let at = [160 * (i as u32 % 2), 90 * (i as u32 / 2)];
        paste(&mut expected, &alone(v, background, [160, 90]), at);
    }
    check(&quads, &with_hud(expected), Class::Near).unwrap();
}
