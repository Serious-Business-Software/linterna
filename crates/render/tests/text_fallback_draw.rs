//! Font fallback on the render side: each glyph instance names its font's slot in the chain, every font in the chain
//! gets a glyph layer, and a glyph from a fallback font samples that font's atlas.

use fixed::{Fx, WorldPos};
use game::text::{Align, DEFAULT_FONT, FontAsset, FontId};
use game::{Color, DrawItem, DrawList, Space, View};
use render::capture::Capturer;
use render::draw_list::camera_for_view;
use render::frame::{Frame, GLYPH_PAGE_BIT, build_frame};
use render::readback::RgbaImage;

/// A font whose atlas is all clear: only the replacement '?' at 48 px, a 4x4 glyph with no coverage.
const BLANK_JSON: &str = r#"{"name": "blank", "replacement": "?", "atlas": [4, 4], "sizes": [
{"px": 48, "ascent_q16": 3014656, "descent_q16": -786432, "line_height_q16": 3932160, "glyphs": [
[63, 3145728, 0, 40, 4, 4, 0, 0]]}]}"#;

static BLANK: FontAsset = FontAsset::new(BLANK_JSON, include_bytes!("data/blank-glyph-atlas.png"));
const THEN_DEFAULT: &[&FontAsset] = &[&DEFAULT_FONT];
const CHAIN: FontId = FontId::new(&BLANK).with_fallbacks(THEN_DEFAULT);

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn text(font: FontId, s: &str) -> DrawList {
    let mut list = DrawList::default();
    let item = DrawItem::Text {
        pos: pos(100, 200),
        text: s.to_string(),
        font,
        px: 48,
        color: Color::Yellow,
        align: Align::Left,
        max_width: None,
        layer: 1,
    };
    list.push_in(Space::Screen, 2, false, item);
    list
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(360),
    }
}

#[test]
fn glyph_instances_name_their_fonts_slot() {
    let list = text(CHAIN, "H?");
    let camera = camera_for_view(&view(), 16.0 / 9.0);
    let mut frame = Frame::default();
    build_frame(&list, &list, 1.0, &camera, &mut frame);
    assert_eq!(frame.font, Some(CHAIN));
    let slots: Vec<u32> = frame.sprites.iter().map(|g| g.packed & 0xff).collect();
    assert_eq!(slots, vec![1, 0]);
    assert!(frame.sprites.iter().all(|g| g.packed & GLYPH_PAGE_BIT != 0));
    let h = DEFAULT_FONT.font().size(48).unwrap().glyph('H');
    let pair = |a: u32, b: u32| a | b << 16;
    assert_eq!(
        frame.sprites[0].rect,
        [pair(h.atlas[0], h.atlas[1]), pair(h.width, h.height)]
    );
}

fn lit(img: &RgbaImage) -> usize {
    (150..280)
        .flat_map(|y| (90..170).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let i = ((y * img.width + x) * 4) as usize;
            img.pixels[i] > 200 && img.pixels[i + 1] > 200
        })
        .count()
}

#[test]
fn a_fallback_glyph_samples_its_own_fonts_atlas() {
    let mut capturer = Capturer::new().expect("gpu");
    let size = [1280, 720];
    let chained = capturer.capture(&text(CHAIN, "H"), &view(), size).unwrap();
    assert!(
        lit(&chained) > 100,
        "the H comes from the default font's atlas"
    );
    let alone = FontId::new(&BLANK);
    let blank = capturer.capture(&text(alone, "H"), &view(), size).unwrap();
    assert_eq!(
        lit(&blank),
        0,
        "without the fallback the H is the clear '?'"
    );
}
