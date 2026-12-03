//! Fixed-point text layout: measuring, wrapping, newlines, alignment and the replacement glyph.

use fixed::Fx;
use game::text::{Align, FontSize, Glyph, Line, default_font, layout, measure};

fn px(n: i32) -> Fx {
    Fx::from_int(n)
}

/// A monospace test font: letters advance 10 px (8x10 bitmap, 1 px left bearing, top 10 above the baseline),
/// 'g' hangs 3 px below the baseline, a space advances 5 px with no bitmap, and '?' advances 12 px.
/// Ascent 12, descent -4, line height 20.
fn font() -> FontSize {
    let mut glyphs = Vec::new();
    for (i, ch) in ('a'..='z').chain('A'..='Z').enumerate() {
        glyphs.push(Glyph {
            ch,
            advance: px(10),
            left: 1,
            top: if ch == 'g' { 7 } else { 10 },
            width: 8,
            height: 10,
            atlas: [i as u32 * 10, 0],
        });
    }
    glyphs.push(Glyph {
        ch: ' ',
        advance: px(5),
        left: 0,
        top: 0,
        width: 0,
        height: 0,
        atlas: [0, 0],
    });
    glyphs.push(Glyph {
        ch: '?',
        advance: px(12),
        left: 2,
        top: 10,
        width: 8,
        height: 10,
        atlas: [500, 20],
    });
    FontSize::new(16, px(12), px(-4), px(20), '?', glyphs).unwrap()
}

fn line_text(text: &str, line: &Line) -> String {
    text.chars()
        .skip(line.start)
        .take(line.end - line.start)
        .collect()
}

fn lines(text: &str, max: i32) -> Vec<String> {
    let l = layout(&font(), text, Some(px(max)), Align::Left);
    l.lines.iter().map(|line| line_text(text, line)).collect()
}

#[test]
fn measure_sums_advances() {
    assert_eq!(measure(&font(), "abc"), px(30));
    assert_eq!(measure(&font(), "a b"), px(25));
}

#[test]
fn measure_takes_the_widest_line() {
    assert_eq!(measure(&font(), "ab\nabcd\nc"), px(40));
}

#[test]
fn trailing_spaces_do_not_count() {
    assert_eq!(measure(&font(), "ab  "), px(20));
}

#[test]
fn an_empty_string_has_one_empty_line() {
    let l = layout(&font(), "", None, Align::Left);
    assert_eq!(l.lines.len(), 1);
    assert_eq!(l.width, Fx::ZERO);
    assert_eq!(l.height, px(20));
    assert!(l.glyphs.is_empty());
}

#[test]
fn wraps_on_spaces() {
    let text = "ab cd ef";
    let l = layout(&font(), text, Some(px(55)), Align::Left);
    let got: Vec<String> = l.lines.iter().map(|line| line_text(text, line)).collect();
    assert_eq!(got, ["ab cd", "ef"]);
    assert_eq!(l.lines[0].width, px(45));
    assert_eq!(l.lines[1].width, px(20));
    assert_eq!(l.width, px(45));
    assert_eq!(l.height, px(40));
    let e = l.glyphs.iter().find(|g| g.ch == 'e').unwrap();
    // Second line: top 20, baseline 32, bitmap top 10 above it; pen at 0 plus the 1 px bearing.
    assert_eq!((e.x, e.y), (px(1), px(22)));
}

#[test]
fn a_word_longer_than_the_line_breaks_between_chars() {
    assert_eq!(lines("abcdefg", 25), ["ab", "cd", "ef", "g"]);
    assert_eq!(lines("x abcdefg", 25), ["x", "ab", "cd", "ef", "g"]);
    // Narrower than one glyph: still one character per line, never an empty loop.
    assert_eq!(lines("abc", 3), ["a", "b", "c"]);
}

#[test]
fn newlines_always_break() {
    let l = layout(&font(), "ab\n\ncd", None, Align::Left);
    assert_eq!(l.lines.len(), 3);
    assert_eq!(l.lines[1].width, Fx::ZERO);
    assert_eq!(l.height, px(60));
    let c = l.glyphs.iter().find(|g| g.ch == 'c').unwrap();
    assert_eq!((c.x, c.y), (px(1), px(42)));
    assert_eq!(lines("ab cd\nef", 1000), ["ab cd", "ef"]);
}

#[test]
fn carriage_returns_are_ignored() {
    let a = layout(&font(), "ab\r\ncd", None, Align::Right);
    let b = layout(&font(), "ab\ncd", None, Align::Right);
    assert_eq!(a.glyphs, b.glyphs);
    assert_eq!(a.width, b.width);
    assert_eq!(a.height, b.height);
}

#[test]
fn align_center_and_right() {
    let f = font();
    let first_x = |align, max| layout(&f, "ab\nabcd", max, align).glyphs[0].x;
    assert_eq!(first_x(Align::Left, None), px(1));
    assert_eq!(first_x(Align::Center, None), px(11));
    assert_eq!(first_x(Align::Right, None), px(21));
    assert_eq!(first_x(Align::Center, Some(px(100))), px(41));
    assert_eq!(first_x(Align::Right, Some(px(100))), px(81));
    // The wider line starts at the box's left edge when centred without a width.
    let l = layout(&f, "ab\nabcd", None, Align::Center);
    assert_eq!(l.glyphs[2].x, px(1));
    // Odd remainders stay exact in fixed point.
    let l = layout(&f, "a", Some(px(15)), Align::Center);
    assert_eq!(l.glyphs[0].x, Fx(Fx::from_int(5).0 / 2 + Fx::ONE.0));
}

#[test]
fn an_unknown_char_uses_the_replacement_glyph() {
    let f = font();
    assert_eq!(measure(&f, "a€"), px(22));
    let l = layout(&f, "a€b", None, Align::Left);
    assert_eq!(l.glyphs.len(), 3);
    assert_eq!(l.glyphs[1].ch, '€');
    assert_eq!(l.glyphs[1].atlas, [500, 20]);
    assert_eq!(l.glyphs[1].x, px(12));
    assert_eq!(l.glyphs[2].x, px(23));
}

#[test]
fn glyph_y_comes_from_the_baseline() {
    let l = layout(&font(), "ag", None, Align::Left);
    assert_eq!(l.glyphs[0].y, px(2));
    assert_eq!(l.glyphs[1].y, px(5));
    assert_eq!((l.glyphs[1].width, l.glyphs[1].height), (8, 10));
    assert_eq!(l.glyphs[1].atlas, [60, 0]);
}

#[test]
fn spaces_place_no_glyph() {
    let l = layout(&font(), "a b", None, Align::Left);
    assert_eq!(l.glyphs.len(), 2);
    assert_eq!(l.glyphs[1].x, px(16));
}

#[test]
fn the_default_font_lays_out_every_latin1_char() {
    let font = default_font();
    let size = font.size(16).unwrap();
    let text: String = (0x20u8..=0x7e).chain(0xa0..=0xff).map(char::from).collect();
    let max = px(300);
    let l = layout(size, &text, Some(max), Align::Center);
    assert!(l.lines.len() > 1);
    assert!(l.lines.iter().all(|line| line.width <= max));
    let visible = text.chars().filter(|c| size.glyph(*c).width > 0).count();
    assert_eq!(l.glyphs.len(), visible);
    let odd = layout(size, "日本\u{0}\t\u{10ffff} x", Some(px(1)), Align::Right);
    assert_eq!(odd.glyphs.len(), 6);
}
