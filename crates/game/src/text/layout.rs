//! Text layout as a pure function on fixed-point metrics: measuring, greedy wrapping on spaces and alignment.
//!
//! Layout space is y down, in pixels of the font's size, with the origin at the top-left of the text box. Line
//! `n` has its top at `n * line_height` and its baseline at `top + ascent`.

use super::FontChain;
use crate::prelude::*;
use fixed::Fx;

/// Where each line sits inside the box: the `max_width` given to [`layout`], or else the widest line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// A glyph placed in layout space: `x` and `y` are the top-left corner of its bitmap, `atlas` the same corner in
/// the atlas of the chain's font in slot `font` (0 is the first font). `ch` is the character in the text, even when
/// the replacement glyph draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedGlyph {
    pub ch: char,
    pub font: u8,
    pub x: Fx,
    pub y: Fx,
    pub width: u32,
    pub height: u32,
    pub atlas: [u32; 2],
}

/// One laid-out line: the characters `start..end` of the text (counted in chars, not bytes, without the newline,
/// the space a wrap broke at or trailing spaces) and their width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub start: usize,
    pub end: usize,
    pub width: Fx,
}

/// The placed glyphs (only those with pixels, in text order), the lines, the widest line and the total height.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextLayout {
    pub glyphs: Vec<PlacedGlyph>,
    pub lines: Vec<Line>,
    pub width: Fx,
    pub height: Fx,
}

/// Room for laying out text again and again without taking new memory each time (see [`layout_into`]).
#[derive(Clone, Debug, Default)]
pub struct LayoutRoom {
    /// The last text laid out.
    pub laid: TextLayout,
    chars: Vec<char>,
    widths: Vec<Fx>,
}

fn advance(font: &FontChain, ch: char) -> Fx {
    if ch == '\r' {
        Fx::ZERO
    } else {
        font.glyph(ch).advance
    }
}

/// The width of the widest line of `text`, without wrapping, in a font or a [`FontChain`].
pub fn measure<'a>(font: impl Into<FontChain<'a>>, text: &str) -> Fx {
    layout(font, text, None, Align::Left).width
}

/// Lays out `text`. `\n` always starts a new line and `\r` is ignored. With `max_width`, lines wrap greedily at
/// spaces, and a word wider than the line breaks between characters (always at least one character per line).
/// Each character uses the first font in the chain with a glyph for it, and characters no font has use the first
/// font's replacement glyph. Never panics.
pub fn layout<'a>(
    font: impl Into<FontChain<'a>>,
    text: &str,
    max_width: Option<Fx>,
    align: Align,
) -> TextLayout {
    let mut room = LayoutRoom::default();
    layout_into(font, text, max_width, align, &mut room);
    room.laid
}

/// [`layout`] into `room`, which takes memory only for a longer text than it has seen.
pub fn layout_into<'a>(
    font: impl Into<FontChain<'a>>,
    text: &str,
    max_width: Option<Fx>,
    align: Align,
    room: &mut LayoutRoom,
) {
    let font = &font.into();
    let LayoutRoom {
        laid,
        chars,
        widths,
    } = room;
    let TextLayout { glyphs, lines, .. } = laid;
    chars.clear();
    chars.extend(text.chars());
    lines.clear();
    glyphs.clear();
    let mut start = 0;
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '\n' {
            wrap(font, chars, start, i, max_width, widths, lines);
            start = i + 1;
        }
    }
    let end = chars.len();
    wrap(font, chars, start, end, max_width, widths, lines);

    let width = lines.iter().map(|l| l.width).max().unwrap_or(Fx::ZERO);
    let room = max_width.unwrap_or(width);
    for (n, line) in lines.iter().enumerate() {
        let mut pen = match align {
            Align::Left => Fx::ZERO,
            Align::Center => room.sub(line.width).div(Fx::from_int(2)),
            Align::Right => room.sub(line.width),
        };
        let baseline = Fx(font.line_height.0.wrapping_mul(n as i32)).add(font.ascent);
        for &ch in &chars[line.start..line.end] {
            let (slot, g) = font.pick(ch);
            if ch != '\r' && g.width > 0 && g.height > 0 {
                glyphs.push(PlacedGlyph {
                    ch,
                    font: slot,
                    x: pen.add(Fx::from_int(g.left)),
                    y: baseline.sub(Fx::from_int(g.top)),
                    width: g.width,
                    height: g.height,
                    atlas: g.atlas,
                });
            }
            pen = pen.add(advance(font, ch));
        }
    }
    let height = Fx(font.line_height.0.wrapping_mul(lines.len() as i32));
    (laid.width, laid.height) = (width, height);
}

/// Appends the lines of the paragraph `chars[from..to]` (no newlines inside).
fn wrap(
    font: &FontChain,
    chars: &[char],
    from: usize,
    to: usize,
    max_width: Option<Fx>,
    cum: &mut Vec<Fx>,
    lines: &mut Vec<Line>,
) {
    // `cum[k]` is the width of `chars[from..from + k]`.
    cum.clear();
    cum.push(Fx::ZERO);
    for &ch in &chars[from..to] {
        cum.push(cum[cum.len() - 1].add(advance(font, ch)));
    }
    let w = |a: usize, b: usize| cum[b - from].sub(cum[a - from]);
    let line = |a: usize, mut b: usize| {
        while b > a && chars[b - 1] == ' ' {
            b -= 1;
        }
        Line {
            start: a,
            end: b,
            width: w(a, b),
        }
    };
    let (mut start, mut space) = (from, None);
    for (i, &ch) in chars.iter().enumerate().take(to).skip(from) {
        if ch == ' ' {
            space = Some(i);
            continue;
        }
        let Some(max) = max_width else { continue };
        if i > start && w(start, i + 1) > max {
            // Break at the last space if there is one; the characters after it all fit before `i` did.
            if let Some(s) = space.filter(|&s| s > start) {
                lines.push(line(start, s));
                start = s + 1;
            }
            if i > start && w(start, i + 1) > max {
                lines.push(line(start, i));
                start = i;
            }
            space = None;
        }
    }
    lines.push(line(start, to));
}
