//! Font fallback: text names a chain of fonts, and each character is drawn, measured and wrapped with the first font
//! in the chain that has a glyph for it. Line metrics come from the first font, and a character no font has uses
//! the first font's replacement glyph.

use fixed::Fx;
use game::text::{Align, FontAsset, FontChain, FontId, FontSize, Glyph, layout, measure};

fn px(n: i32) -> Fx {
    Fx::from_int(n)
}

fn glyph(ch: char, advance: i32, left: i32, top: i32, size: [u32; 2], atlas: [u32; 2]) -> Glyph {
    Glyph {
        ch,
        advance: px(advance),
        left,
        top,
        width: size[0],
        height: size[1],
        atlas,
    }
}

/// Lowercase letters advance 10 px, a space 5 px and the replacement '?' 12 px. Ascent 12, line height 20.
fn latin() -> FontSize {
    let mut glyphs: Vec<Glyph> = ('a'..='z')
        .enumerate()
        .map(|(i, ch)| glyph(ch, 10, 1, 10, [8, 10], [i as u32 * 10, 0]))
        .collect();
    glyphs.push(glyph(' ', 5, 0, 0, [0, 0], [0, 0]));
    glyphs.push(glyph('?', 12, 2, 10, [8, 10], [500, 20]));
    FontSize::new(16, px(12), px(-4), px(20), '?', glyphs).unwrap()
}

/// Greek letters advance 14 px. It also has an 'a' that advances 99 px, which the first font must win over.
/// Ascent 30, line height 40, replacement '#'.
fn greek() -> FontSize {
    let glyphs = vec![
        glyph('α', 14, 0, 9, [12, 9], [0, 100]),
        glyph('β', 14, 0, 9, [12, 9], [20, 100]),
        glyph('a', 99, 0, 9, [12, 9], [40, 100]),
        glyph('#', 7, 0, 4, [4, 4], [60, 100]),
    ];
    FontSize::new(16, px(30), px(-6), px(40), '#', glyphs).unwrap()
}

#[test]
fn the_first_font_with_a_glyph_draws_each_character() {
    let (latin, greek) = (latin(), greek());
    let chain = FontChain::new(&latin, &[Some(&greek)]);
    let l = layout(chain, "aα", None, Align::Left);
    assert_eq!(l.glyphs.len(), 2);
    let (a, alpha) = (l.glyphs[0], l.glyphs[1]);
    assert_eq!((a.ch, a.font, a.atlas, a.x), ('a', 0, [0, 0], px(1)));
    assert_eq!((alpha.ch, alpha.font), ('α', 1));
    assert_eq!(alpha.atlas, [0, 100]);
    assert_eq!((alpha.width, alpha.height), (12, 9));
    assert_eq!(alpha.x, px(10));
    assert_eq!(l.width, px(24));
    assert_eq!(measure(chain, "aαβ"), px(38));
}

#[test]
fn line_metrics_come_from_the_first_font() {
    let (latin, greek) = (latin(), greek());
    let chain = FontChain::new(&latin, &[Some(&greek)]);
    assert_eq!(
        (chain.px, chain.ascent, chain.line_height),
        (16, px(12), px(20))
    );
    let l = layout(chain, "α\nα", None, Align::Left);
    assert_eq!(l.height, px(40));
    // The baseline is the first font's: ascent 12, and the glyph's top is 9 above it.
    assert_eq!(l.glyphs[0].y, px(3));
    assert_eq!(l.glyphs[1].y, px(23));
}

#[test]
fn characters_no_font_has_use_the_first_fonts_replacement() {
    let (latin, greek) = (latin(), greek());
    let chain = FontChain::new(&latin, &[Some(&greek)]);
    let l = layout(chain, "☃", None, Align::Left);
    assert_eq!(l.glyphs.len(), 1);
    let g = l.glyphs[0];
    assert_eq!((g.ch, g.font, g.atlas), ('☃', 0, [500, 20]));
    assert_eq!(l.width, px(12));
    assert_eq!(chain.pick('☃'), (0, latin.glyph('?')));
    assert_eq!(chain.pick('β'), (1, greek.glyph('β')));
    assert_eq!(chain.pick('a'), (0, latin.glyph('a')));
    assert!(chain.has('β') && !chain.has('☃'));
}

#[test]
fn wrapping_uses_the_fallback_advances() {
    let (latin, greek) = (latin(), greek());
    let chain = FontChain::new(&latin, &[Some(&greek)]);
    let text = "aa αα";
    let l = layout(chain, text, Some(px(30)), Align::Left);
    let widths: Vec<Fx> = l.lines.iter().map(|line| line.width).collect();
    assert_eq!(widths, vec![px(20), px(28)]);
    let l = layout(chain, "αααα", Some(px(30)), Align::Left);
    assert_eq!(
        l.lines.len(),
        2,
        "two 14 px letters fit in 30 px, not three"
    );
}

#[test]
fn a_font_missing_the_size_keeps_its_slot() {
    let (latin, greek) = (latin(), greek());
    let chain = FontChain::new(&latin, &[None, Some(&greek)]);
    let l = layout(chain, "α", None, Align::Left);
    assert_eq!(l.glyphs[0].font, 2);
    assert_eq!(chain.font(1), None);
    assert_eq!(chain.font(2), Some(&greek));
    assert_eq!(chain.font(0), Some(&latin));
}

#[test]
fn a_plain_font_size_is_a_chain_of_one() {
    let latin = latin();
    let text = "abc ☃ αβ\nzz";
    let plain = layout(&latin, text, Some(px(40)), Align::Center);
    let chain = layout(
        FontChain::new(&latin, &[]),
        text,
        Some(px(40)),
        Align::Center,
    );
    assert_eq!(plain, chain);
    assert!(plain.glyphs.iter().all(|g| g.font == 0));
}

const LATIN_JSON: &str = r#"{"name": "latin", "replacement": "?", "atlas": [512, 256], "sizes": [
{"px": 16, "ascent_q16": 786432, "descent_q16": -262144, "line_height_q16": 1310720, "glyphs": [
[32, 327680, 0, 0, 0, 0, 0, 0],
[63, 786432, 2, 10, 8, 10, 500, 20],
[97, 655360, 1, 10, 8, 10, 0, 0]]}]}"#;

const GREEK_JSON: &str = r##"{"name": "greek", "replacement": "#", "atlas": [128, 128], "sizes": [
{"px": 16, "ascent_q16": 1966080, "descent_q16": -393216, "line_height_q16": 2621440, "glyphs": [
[35, 458752, 0, 4, 4, 4, 60, 100],
[945, 917504, 0, 9, 12, 9, 0, 100]]}]}"##;

static LATIN: FontAsset = FontAsset::new(LATIN_JSON, &[]);
static GREEK: FontAsset = FontAsset::new(GREEK_JSON, &[]);

const GREEK_AFTER: &[&FontAsset] = &[&GREEK];
const LATIN_AFTER: &[&FontAsset] = &[&LATIN];
const CHAIN: FontId = FontId::new(&LATIN).with_fallbacks(GREEK_AFTER);

#[test]
fn a_font_id_names_a_chain_that_measures_and_lays_out() {
    assert_eq!(CHAIN.measure(16, "aα"), Some([px(24), px(20)]));
    assert_eq!(
        FontId::new(&LATIN).measure(16, "aα"),
        Some([px(22), px(20)])
    );
    let l = CHAIN.layout(16, "aα", None, Align::Left).unwrap();
    let fonts: Vec<u8> = l.glyphs.iter().map(|g| g.font).collect();
    assert_eq!(fonts, vec![0, 1]);
    assert_eq!(CHAIN.layout(24, "a", None, Align::Left), None);
    let chain = CHAIN.chain(16).unwrap();
    assert_eq!(chain.pick('α').0, 1);
    assert!(CHAIN.chain(24).is_none());
    let names: Vec<&str> = CHAIN.assets().map(|a| a.font().name.as_str()).collect();
    assert_eq!(names, vec!["latin", "greek"]);
    assert_eq!(CHAIN.fallbacks().len(), 1);
    assert_eq!(CHAIN.font().name, "latin");
}

#[test]
fn font_ids_are_equal_when_their_chains_are() {
    assert_eq!(CHAIN, FontId::new(&LATIN).with_fallbacks(GREEK_AFTER));
    assert_ne!(CHAIN, FontId::new(&LATIN));
    assert_ne!(CHAIN, FontId::new(&GREEK).with_fallbacks(LATIN_AFTER));
    assert_eq!(format!("{:?}", FontId::new(&LATIN)), r#"FontId("latin")"#);
    assert_eq!(format!("{CHAIN:?}"), r#"FontId("latin", "greek")"#);
}

#[test]
fn fallback_layout_is_deterministic() {
    let text = "aαb βa ☃ αααα aa";
    let a = CHAIN.layout(16, text, Some(px(50)), Align::Right).unwrap();
    let b = CHAIN.layout(16, text, Some(px(50)), Align::Right).unwrap();
    assert_eq!(a, b);
}
