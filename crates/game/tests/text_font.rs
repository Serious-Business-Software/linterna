//! Packed font metrics in the game crate: the committed default font and replacement-glyph fallback.

use fixed::Fx;
use game::text::{DEFAULT_FONT_ATLAS, DEFAULT_FONT_JSON, Font, FontSize, Glyph, default_font};

fn glyph(ch: char) -> Glyph {
    Glyph {
        ch,
        advance: Fx::from_int(10),
        left: 1,
        top: 10,
        width: 8,
        height: 10,
        atlas: [0, 0],
    }
}

#[test]
fn the_default_font_has_16_24_and_48_px() {
    let font = default_font();
    assert_eq!(font.name, "default");
    assert_eq!(
        font.sizes().collect::<Vec<_>>(),
        [12, 16, 20, 24, 32, 40, 48, 64]
    );
    assert_eq!(font.atlas_size[0], 1024);
    assert!(font.atlas_size[1] > 0);
    assert!(font.size(16).is_some());
    assert!(font.size(17).is_none());
    assert!(DEFAULT_FONT_ATLAS.starts_with(b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn glyph_metrics_are_whole_pixels_and_q16_advances() {
    let font = default_font();
    let (small, large) = (font.size(16).unwrap(), font.size(48).unwrap());
    let (a16, a48) = (small.glyph('A'), large.glyph('A'));
    assert_eq!(a16.ch, 'A');
    assert!(a16.width > 0 && a16.height > 0 && a16.top > 0);
    // Three times the size is three times the advance, give or take rounding.
    let diff = (a48.advance.0 - 3 * a16.advance.0).abs();
    assert!(diff <= 3, "{a16:?} {a48:?}");
    assert!(small.ascent > Fx::ZERO && small.descent < Fx::ZERO);
    assert!(small.line_height >= small.ascent.sub(small.descent));
    assert_eq!(small.glyph(' ').width, 0);
    assert!(small.glyph(' ').advance > Fx::ZERO);
    assert_eq!(small.glyphs().len(), 95 + 96);
}

#[test]
fn an_unknown_char_gives_the_replacement_glyph() {
    let font = default_font();
    let size = font.size(24).unwrap();
    assert_eq!(size.replacement(), '?');
    assert!(size.has('é') && size.has('ÿ'));
    assert!(!size.has('€') && !size.has('\u{0}'));
    assert_eq!(size.glyph('€'), size.glyph('?'));
    assert_eq!(size.glyph('\u{10ffff}'), size.glyph('?'));
}

#[test]
fn a_replacement_missing_from_the_glyphs_is_an_error() {
    let one = Fx::ONE;
    assert!(FontSize::new(16, one, one, one, '?', vec![glyph('a')]).is_err());
    let ok = FontSize::new(
        16,
        one,
        one,
        one,
        '?',
        vec![glyph('b'), glyph('?'), glyph('a')],
    );
    let ok = ok.unwrap();
    let order: Vec<char> = ok.glyphs().iter().map(|g| g.ch).collect();
    assert_eq!(order, ['?', 'a', 'b']);
    assert_eq!(ok.glyph('z').ch, '?');
}

#[test]
fn malformed_json_is_an_error_not_a_panic() {
    assert!(Font::from_json("{").is_err());
    assert!(Font::from_json("").is_err());
    let no_replacement =
        DEFAULT_FONT_JSON.replacen("\"replacement\": \"?\"", "\"replacement\": \"\u{20ac}\"", 1);
    assert_ne!(no_replacement, DEFAULT_FONT_JSON);
    assert!(Font::from_json(&no_replacement).is_err());
    let bad = r#"{"name": "x", "replacement": "?", "atlas": [4, 4], "sizes": [
        {"px": 8, "ascent_q16": 1, "descent_q16": 0, "line_height_q16": 1, "glyphs": [[55296, 1, 0, 0, 0, 0, 0, 0]]}]}"#;
    assert!(Font::from_json(bad).is_err());
    let unknown = r#"{"name": "x", "replacement": "?", "atlas": [4, 4], "sizes": [], "extra": 1}"#;
    assert!(Font::from_json(unknown).is_err());
}
