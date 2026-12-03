//! Rasterizing a font into a packed coverage atlas and its metrics table.

use std::path::Path;
use xtask::fonts::{FontSpec, PackedFont, atlas_png, default_chars, metrics_json, pack};

fn ttf() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../assets/fonts/AtkinsonHyperlegible-Regular.ttf");
    std::fs::read(path).unwrap()
}

fn spec(sizes: &[u16]) -> FontSpec {
    FontSpec {
        name: "test".into(),
        ttf: ttf(),
        sizes: sizes.to_vec(),
        chars: default_chars(),
        replacement: '?',
    }
}

fn packed() -> PackedFont {
    pack(&spec(&[16, 24])).unwrap()
}

#[test]
fn default_chars_are_printable_ascii_and_latin1() {
    let chars = default_chars();
    assert_eq!(chars.len(), 95 + 96);
    assert_eq!(chars[0], ' ');
    assert_eq!(chars[94], '~');
    assert_eq!(chars[95], '\u{a0}');
    assert_eq!(*chars.last().unwrap(), 'ÿ');
    assert!(!chars.contains(&'\u{7f}'));
}

#[test]
fn packing_twice_gives_identical_bytes() {
    let a = pack(&spec(&[16, 24, 48])).unwrap();
    let b = pack(&spec(&[16, 24, 48])).unwrap();
    assert_eq!(a.coverage, b.coverage);
    assert_eq!(atlas_png(&a).unwrap(), atlas_png(&b).unwrap());
    assert_eq!(metrics_json(&a), metrics_json(&b));
}

#[test]
fn every_size_has_every_char_and_the_replacement() {
    let font = packed();
    assert_eq!(
        font.sizes.iter().map(|s| s.px).collect::<Vec<_>>(),
        [16, 24]
    );
    for size in &font.sizes {
        let chars: Vec<char> = size.glyphs.iter().map(|g| g.ch).collect();
        assert!(chars.contains(&'?'));
        for ch in ['A', 'g', ' ', 'é', 'ÿ', '~'] {
            assert!(chars.contains(&ch), "{ch:?} missing at {} px", size.px);
        }
        assert!(size.ascent_q16 > 0 && size.descent_q16 < 0);
        assert!(size.line_height_q16 >= size.ascent_q16 - size.descent_q16);
        let a = size.glyphs.iter().find(|g| g.ch == 'A').unwrap();
        assert!(a.advance_q16 > 0 && a.width > 0 && a.height > 0);
    }
}

#[test]
fn glyph_rects_are_padded_and_do_not_overlap() {
    let font = packed();
    let rects: Vec<[u32; 4]> = font
        .sizes
        .iter()
        .flat_map(|s| s.glyphs.iter())
        .filter(|g| g.width > 0)
        .map(|g| [g.x, g.y, g.width, g.height])
        .collect();
    assert!(rects.len() > 300);
    for r in &rects {
        assert!(r[0] >= 1 && r[1] >= 1, "{r:?} touches the atlas edge");
        assert!(r[0] + r[2] < font.width && r[1] + r[3] < font.height);
    }
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            // Grow one rect by the 1 px padding: the two must still not meet.
            let apart = a[0] + a[2] < b[0]
                || b[0] + b[2] < a[0]
                || a[1] + a[3] < b[1]
                || b[1] + b[3] < a[1];
            assert!(apart, "{a:?} and {b:?} touch");
        }
    }
}

#[test]
fn coverage_outside_glyph_rects_is_clear() {
    let font = packed();
    assert_eq!(font.coverage.len(), (font.width * font.height) as usize);
    let mut inside = vec![false; font.coverage.len()];
    for g in font.sizes.iter().flat_map(|s| s.glyphs.iter()) {
        for y in g.y..g.y + g.height {
            for x in g.x..g.x + g.width {
                inside[(y * font.width + x) as usize] = true;
            }
        }
    }
    let stray = font
        .coverage
        .iter()
        .zip(&inside)
        .filter(|(c, i)| **c != 0 && !**i)
        .count();
    assert_eq!(stray, 0);
    assert!(font.coverage.contains(&255));
}

#[test]
fn a_replacement_outside_the_charset_is_rejected() {
    let mut s = spec(&[16]);
    s.chars = vec!['a', 'b'];
    let err = pack(&s).expect_err("replacement '?' is not declared");
    assert!(format!("{err:#}").contains("replacement"));
}

#[test]
fn metrics_json_lists_every_glyph() {
    let font = packed();
    let json: serde_json::Value = serde_json::from_str(&metrics_json(&font)).unwrap();
    assert_eq!(json["name"], "test");
    assert_eq!(json["replacement"], "?");
    assert_eq!(json["atlas"][0], font.width);
    assert_eq!(json["atlas"][1], font.height);
    let sizes = json["sizes"].as_array().unwrap();
    assert_eq!(sizes.len(), 2);
    assert_eq!(sizes[0]["px"], 16);
    let glyphs = sizes[0]["glyphs"].as_array().unwrap();
    assert_eq!(glyphs.len(), font.sizes[0].glyphs.len());
    let g = &font.sizes[0].glyphs[0];
    let row: Vec<i64> = glyphs[0]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_i64().unwrap())
        .collect();
    let expect = [
        g.ch as i64,
        g.advance_q16 as i64,
        g.left as i64,
        g.top as i64,
        g.width as i64,
        g.height as i64,
        g.x as i64,
        g.y as i64,
    ];
    assert_eq!(row, expect);
}
