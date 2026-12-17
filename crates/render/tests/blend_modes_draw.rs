//! Blend modes per item (QW2-2b): additive, multiply and screen beside premultiplied alpha, for fills, meshes and
//! shapes, split into their own batches and blended in linear space on an sRGB target.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{BlendMode, Color, DrawItem, DrawList, FillShape, Rgba, Space, View};
use render::capture::Capturer;
use render::draw_list::camera_for_view;
use render::frame::{Frame, Pipe, build_frame};
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [1280, 720];
const BELOW: Rgba = Rgba::rgb(128, 64, 200);
const ABOVE: Rgba = Rgba::rgb(100, 150, 50);

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn fill(x: i32, half: i32, color: Rgba) -> DrawItem {
    DrawItem::Fill {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::from_int(half), Fx::from_int(half)),
        shape: FillShape::Rect,
        color,
        layer: 0,
    }
}

fn square(x: i32, half: i32, color: Rgba) -> DrawItem {
    let h = Fx::from_int(half);
    DrawItem::Polygon {
        origin: pos(x, 0),
        points: vec![
            Vec2Fx::new(-h, -h),
            Vec2Fx::new(h, -h),
            Vec2Fx::new(h, h),
            Vec2Fx::new(-h, h),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        color,
        layer: 0,
    }
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(360),
    }
}

fn capture(list: &DrawList) -> RgbaImage {
    Capturer::new()
        .expect("gpu")
        .capture(list, &view(), SIZE)
        .unwrap()
}

fn pixel(img: &RgbaImage, x: i32) -> [u8; 3] {
    let i = ((360 * img.width + (640 + x) as u32) * 4) as usize;
    img.pixels[i..i + 3].try_into().unwrap()
}

fn linear(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn encode(l: f64) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let c = if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0).round() as u8
}

/// What `mode` makes of `above` (alpha `a` of 255) over the opaque `BELOW`, channel by channel.
fn expected(mode: BlendMode, above: Rgba, a: u8) -> [u8; 3] {
    let a = f64::from(a) / 255.0;
    let (d, s) = (
        [BELOW.r, BELOW.g, BELOW.b].map(linear),
        [above.r, above.g, above.b].map(|c| linear(c) * a),
    );
    std::array::from_fn(|i| {
        encode(match mode {
            BlendMode::Alpha => s[i] + d[i] * (1.0 - a),
            BlendMode::Add => s[i] + d[i],
            BlendMode::Multiply => s[i] * d[i] + d[i] * (1.0 - a),
            BlendMode::Screen => s[i] + d[i] * (1.0 - s[i]),
        })
    })
}

fn close(got: [u8; 3], want: [u8; 3], what: &str) {
    let near = got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2);
    assert!(near, "{what}: got {got:?}, want {want:?}");
}

const MODES: [BlendMode; 4] = [
    BlendMode::Alpha,
    BlendMode::Add,
    BlendMode::Multiply,
    BlendMode::Screen,
];

#[test]
fn fills_and_meshes_blend_by_their_mode() {
    let mut list = DrawList::default();
    list.push(1, true, fill(0, 600, BELOW));
    for (n, mode) in MODES.into_iter().enumerate() {
        let x = -500 + 120 * n as i32;
        list.push_blended(Space::World, 10 + n as u32, true, fill(x, 20, ABOVE), mode);
        let translucent = ABOVE.with_alpha(128);
        list.push_blended(
            Space::World,
            20 + n as u32,
            true,
            square(x + 500, 20, ABOVE),
            mode,
        );
        list.push_blended(
            Space::World,
            40 + n as u32,
            true,
            fill(x + 60, 20, translucent),
            mode,
        );
    }
    let img = capture(&list);
    close(pixel(&img, 300), [BELOW.r, BELOW.g, BELOW.b], "background");
    for (n, mode) in MODES.into_iter().enumerate() {
        let x = -500 + 120 * n as i32;
        close(
            pixel(&img, x),
            expected(mode, ABOVE, 255),
            &format!("{mode:?} fill"),
        );
        close(
            pixel(&img, x + 500),
            expected(mode, ABOVE, 255),
            &format!("{mode:?} polygon"),
        );
        close(
            pixel(&img, x + 60),
            expected(mode, ABOVE, 128),
            &format!("{mode:?} translucent fill"),
        );
    }
}

#[test]
fn shapes_add_their_palette_colour() {
    let mut list = DrawList::default();
    list.push(1, true, fill(0, 600, BELOW));
    let rect = DrawItem::Rect {
        center: pos(0, 0),
        half: Vec2Fx::new(Fx::from_int(20), Fx::from_int(20)),
        color: Color::Blue,
    };
    list.push_blended(Space::World, 2, true, rect, BlendMode::Add);
    let img = capture(&list);
    let [r, g, b] = Color::Blue.srgb();
    close(
        pixel(&img, 0),
        expected(BlendMode::Add, Rgba::rgb(r, g, b), 255),
        "added rect",
    );
}

#[test]
fn a_mode_change_starts_a_batch_and_the_frame_reports_it() {
    let mut list = DrawList::default();
    list.push(1, true, fill(0, 10, BELOW));
    list.push(2, true, fill(30, 10, BELOW));
    list.push_blended(Space::World, 3, true, fill(60, 10, ABOVE), BlendMode::Add);
    list.push_blended(Space::World, 4, true, fill(90, 10, ABOVE), BlendMode::Add);
    list.push_blended(
        Space::World,
        5,
        true,
        fill(120, 10, ABOVE),
        BlendMode::Screen,
    );
    list.push(6, true, fill(150, 10, BELOW));
    let camera = camera_for_view(&view(), 16.0 / 9.0);
    let mut out = Frame::default();
    build_frame(&list, &list, 1.0, &camera, &mut out);
    let batches: Vec<(Pipe, std::ops::Range<u32>, BlendMode)> = (out.batches.iter().enumerate())
        .map(|(i, b)| (b.pipe, b.range.clone(), out.blend(i)))
        .collect();
    assert_eq!(
        batches,
        vec![
            (Pipe::Atlas, 0..2, BlendMode::Alpha),
            (Pipe::Atlas, 2..4, BlendMode::Add),
            (Pipe::Atlas, 4..5, BlendMode::Screen),
            (Pipe::Atlas, 5..6, BlendMode::Alpha),
        ]
    );
    out.clear();
    assert_eq!(out.blend(1), BlendMode::Alpha);
}
