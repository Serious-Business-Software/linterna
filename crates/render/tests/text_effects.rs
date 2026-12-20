//! Styled text: a drop shadow or an outline drawn under the letters, from one draw item, in the same layer, with
//! the effect's copies first so the letters stay on top.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, Space, TextEffect, View};
use render::capture::{Capturer, describe};
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame};
use render::readback::RgbaImage;

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn styled(text: &str, color: Color, effect: TextEffect) -> DrawItem {
    DrawItem::StyledText {
        pos: pos(100, 200),
        text: text.into(),
        font: FontId::DEFAULT,
        px: 48,
        color,
        align: Align::Left,
        max_width: None,
        layer: 4,
        effect,
    }
}

fn plain(text: &str) -> DrawItem {
    DrawItem::Text {
        pos: pos(100, 200),
        text: text.into(),
        font: FontId::DEFAULT,
        px: 48,
        color: Color::White,
        align: Align::Left,
        max_width: None,
        layer: 4,
    }
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(360),
    }
}

fn frame(item: DrawItem) -> Frame {
    let mut list = DrawList::default();
    list.push_in(Space::Screen, 1, true, item);
    let mut out = Frame::default();
    build_frame(
        &list,
        &list,
        1.0,
        &camera_for_view(&view(), 16.0 / 9.0),
        &mut out,
    );
    out
}

fn tint(packed: u32) -> u32 {
    (packed >> 8) & 0xff
}

#[test]
fn a_shadow_is_a_moved_copy_under_the_letters() {
    let letters = frame(plain("Hi")).sprites;
    let shadow = TextEffect::Shadow {
        color: Color::Black,
        offset: [3, 4],
    };
    let both = frame(styled("Hi", Color::White, shadow)).sprites;
    let n = letters.len();
    assert!(n > 0);
    assert_eq!(both.len(), 2 * n);
    assert_eq!(both[n..], letters[..], "the letters come last, unmoved");
    for (copy, glyph) in both[..n].iter().zip(&letters) {
        assert_eq!(
            tint(copy.packed),
            u32::from(Color::Black.palette_index().unwrap())
        );
        assert_eq!(copy.pos, [glyph.pos[0] + 3.0, glyph.pos[1] - 4.0]);
    }
}

#[test]
fn an_outline_rings_the_letters_in_eight_directions() {
    let letters = frame(plain("H")).sprites;
    let outline = TextEffect::Outline {
        color: Color::Red,
        width: 2,
    };
    let rimmed = frame(styled("H", Color::White, outline)).sprites;
    let n = letters.len();
    assert_eq!(rimmed.len(), 9 * n);
    let mut shifts: Vec<[i32; 2]> = rimmed[..8 * n]
        .iter()
        .zip(letters.iter().cycle())
        .map(|(c, g)| [(c.pos[0] - g.pos[0]) as i32, (c.pos[1] - g.pos[1]) as i32])
        .collect();
    shifts.sort();
    shifts.dedup();
    assert_eq!(shifts.len(), 8);
    assert!(
        shifts
            .iter()
            .all(|s| s[0].abs() <= 2 && s[1].abs() <= 2 && *s != [0, 0])
    );
    assert!(
        rimmed[..8 * n]
            .iter()
            .all(|c| tint(c.packed) == u32::from(Color::Red.palette_index().unwrap()))
    );
}

#[test]
fn styled_text_is_described_like_text() {
    let mut list = DrawList::default();
    let shadow = TextEffect::Shadow {
        color: Color::Black,
        offset: [2, 2],
    };
    list.push_in(
        Space::Screen,
        7,
        true,
        styled("Hello", Color::Yellow, shadow),
    );
    let text = describe(&list);
    assert!(
        text.contains("text id 7 (screen): 48 px, \"Hello\""),
        "{text}"
    );
}

fn capture(list: &DrawList) -> RgbaImage {
    Capturer::new()
        .expect("gpu")
        .capture(list, &view(), [1280, 720])
        .unwrap()
}

#[test]
fn the_shadow_shows_beside_the_letters_on_the_gpu() {
    let mut list = DrawList::default();
    list.push_in(
        Space::Screen,
        1,
        true,
        DrawItem::Rect {
            center: pos(640, 360),
            half: Vec2Fx::new(Fx::from_int(640), Fx::from_int(360)),
            color: Color::Gray,
        },
    );
    let shadow = TextEffect::Shadow {
        color: Color::Black,
        offset: [6, 6],
    };
    list.push_in(Space::Screen, 2, true, styled("I", Color::White, shadow));
    let img = capture(&list);
    let at = |x: u32, y: u32| {
        let i = ((y * img.width + x) * 4) as usize;
        [img.pixels[i], img.pixels[i + 1], img.pixels[i + 2]]
    };
    let rows = 200..260u32;
    let cols = 95..140u32;
    let white = rows
        .clone()
        .flat_map(|y| cols.clone().map(move |x| (x, y)))
        .filter(|&(x, y)| at(x, y)[0] > 230)
        .count();
    let black = rows
        .flat_map(|y| cols.clone().map(move |x| (x, y)))
        .filter(|&(x, y)| at(x, y)[0] < 40)
        .count();
    assert!(white > 50, "the letter shows: {white}");
    assert!(black > 50, "its shadow shows beside it: {black}");
}
