//! Text on the GPU: glyphs from the default font's atlas, tinted and blended over what is below, and a golden capture
//! of a screen-space text frame that desktop (Metal) and the Linux gate (lavapipe) must both match within 3 per
//! channel. At 1280x720 the virtual screen maps one to one onto pixels, so every glyph texel lands on one pixel.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, Space, View};
use render::capture::Capturer;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [1280, 720];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn text(at: WorldPos, s: &str, px: u16, color: Color, align: Align, max: Option<i32>) -> DrawItem {
    DrawItem::Text {
        pos: at,
        text: s.to_string(),
        font: FontId::DEFAULT,
        px,
        color,
        align,
        max_width: max.map(Fx::from_int),
        layer: 1,
    }
}

fn scene() -> DrawList {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::Rect {
            center: pos(0, 0),
            half: Vec2Fx::new(Fx::from_int(300), Fx::from_int(60)),
            color: Color::Blue,
        },
    );
    let screen = [
        text(
            pos(640, 40),
            "3      7",
            48,
            Color::White,
            Align::Center,
            None,
        ),
        text(
            pos(40, 300),
            "Linterna: AaBbQq 0123456789",
            24,
            Color::Yellow,
            Align::Left,
            None,
        ),
        text(
            pos(1240, 300),
            "right, Latin-1: \u{e9}\u{f1}\u{fc}",
            24,
            Color::Cyan,
            Align::Right,
            None,
        ),
        text(
            pos(640, 340),
            "A wanderer caught you. Press Space to try again.",
            16,
            Color::White,
            Align::Center,
            Some(200),
        ),
        text(
            pos(40, 600),
            "unknown \u{2603} char",
            16,
            Color::Pink,
            Align::Left,
            None,
        ),
    ];
    for (i, item) in screen.into_iter().enumerate() {
        list.push_in(Space::Screen, 10 + i as u32, false, item);
    }
    list
}

fn capture(list: &DrawList) -> RgbaImage {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(360),
    };
    Capturer::new()
        .expect("gpu")
        .capture(list, &view, SIZE)
        .unwrap()
}

fn pixel(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    img.pixels[i..i + 4].try_into().unwrap()
}

#[test]
fn text_draws_tinted_glyphs_and_leaves_gaps_clear() {
    let mut list = DrawList::default();
    list.push_in(
        Space::Screen,
        2,
        false,
        text(pos(100, 200), "H", 48, Color::Yellow, Align::Left, None),
    );
    let img = capture(&list);
    let bright = |p: [u8; 4]| p[0] > 200 && p[1] > 200;
    let lit = (190..260)
        .flat_map(|y| (90..160).map(move |x| (x, y)))
        .filter(|&(x, y)| bright(pixel(&img, x, y)))
        .count();
    assert!(lit > 100, "the H has solid strokes: {lit}");
    let yellowish = (190..260)
        .flat_map(|y| (90..160).map(move |x| (x, y)))
        .map(|(x, y)| pixel(&img, x, y))
        .filter(|p| bright(*p))
        .all(|p| p[2] < 120);
    assert!(yellowish, "the H is tinted yellow");
    assert!(
        pixel(&img, 5, 5)[0] < 70,
        "nothing is drawn away from the text"
    );
}

#[test]
fn the_text_scene_matches_the_golden_capture() {
    let image = capture(&scene());
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let actual = root.join("../../target/text-scene-actual.png");
    image.write_png(&actual).unwrap();
    let golden = std::fs::read(root.join("tests/data/text-scene.png")).unwrap();
    let mut reader = png::Decoder::new(golden.as_slice()).read_info().unwrap();
    let mut px = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut px).unwrap();
    assert_eq!([info.width, info.height], SIZE);
    let off = image
        .pixels
        .chunks(4)
        .zip(px.chunks(4))
        .filter(|(a, b)| (0..4).any(|i| a[i].abs_diff(b[i]) > 3))
        .count();
    assert_eq!(
        off,
        0,
        "pixels off by more than 3; see {}",
        actual.display()
    );
}
