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
    let LayoutRoom { laid, chars } = room;
    let TextLayout { glyphs, lines, .. } = laid;
    lines.clear();
    glyphs.clear();
    // Without wrapping or a newline the line defines its own alignment
    // box. Place glyphs as we measure, with no character scratch buffer.
    if max_width.is_none() && !text.contains('\n') {
        let mut width = Fx::ZERO;
        let mut end = 0;
        for ch in text.trim_end_matches(' ').chars() {
            end += 1;
            width = place(font, glyphs, ch, width, font.ascent);
        }
        lines.push(Line {
            start: 0,
            end,
            width,
        });
        laid.width = width;
        laid.height = font.line_height;
        return;
    }

    chars.clear();
    chars.extend(text.chars());
    let mut start = 0;
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '\n' {
            wrap(font, chars, start, i, max_width, lines);
            start = i + 1;
        }
    }
    let end = chars.len();
    wrap(font, chars, start, end, max_width, lines);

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
            pen = place(font, glyphs, ch, pen, baseline);
        }
    }
    let height = Fx(font.line_height.0.wrapping_mul(lines.len() as i32));
    (laid.width, laid.height) = (width, height);
}

fn place(font: &FontChain, glyphs: &mut Vec<PlacedGlyph>, ch: char, pen: Fx, baseline: Fx) -> Fx {
    if ch == '\r' {
        return pen;
    }
    let (slot, g) = font.pick(ch);
    if g.width > 0 && g.height > 0 {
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
    pen.add(g.advance)
}

/// Appends the lines of the paragraph `chars[from..to]` (no newlines inside).
fn wrap(
    font: &FontChain,
    chars: &[char],
    from: usize,
    to: usize,
    max_width: Option<Fx>,
    lines: &mut Vec<Line>,
) {
    // Only three prefix widths matter: the line start, the last
    // breakable space and the current position. Keep the last non-space
    // end separately so trailing spaces never contribute to a line.
    let mut total = Fx::ZERO;
    let mut base = Fx::ZERO;
    let mut line = Line {
        start: from,
        end: from,
        width: Fx::ZERO,
    };
    let mut space = None;
    for (i, &ch) in chars.iter().enumerate().take(to).skip(from) {
        let before = total;
        total = total.add(advance(font, ch));
        if ch == ' ' {
            if i > line.start {
                space = Some((line, i + 1, total));
            }
            continue;
        }
        if let Some(max) = max_width
            && i > line.start
            && total.sub(base) > max
        {
            if let Some((finished, start, prefix)) = space.take() {
                lines.push(finished);
                line.start = start;
                base = prefix;
                line.width = before.sub(base);
            }
            // A long word may still need a second break.
            if i > line.start && total.sub(base) > max {
                lines.push(line);
                line.start = i;
                base = before;
            }
        }
        line.end = i + 1;
        line.width = total.sub(base);
    }
    lines.push(line);
}

#[test]
fn streaming_wrap_matches_prefix_widths() {
    let font = super::FontId::DEFAULT.chain(16).unwrap();
    // Compare all short paragraphs, including runs of spaces, ignored
    // carriage returns, a missing glyph and words wider than the limit.
    for mut code in 0..4096 {
        let chars: [char; 6] = core::array::from_fn(|_| {
            let ch = ['A', ' ', '\r', '界'][code % 4];
            code /= 4;
            ch
        });
        let mut prefix = [Fx::ZERO; 7];
        for (i, &ch) in chars.iter().enumerate() {
            prefix[i + 1] = prefix[i].add(advance(&font, ch));
        }
        for limit in [
            None,
            Some(Fx::ZERO),
            Some(Fx::from_int(15)),
            Some(Fx::from_int(32)),
        ] {
            let mut actual = Vec::new();
            wrap(&font, &chars, 0, chars.len(), limit, &mut actual);
            let mut start = 0;
            let mut expected = Vec::new();
            while start < chars.len() {
                let overflow = (start + 1..chars.len()).find(|&i| {
                    chars[i] != ' ' && limit.is_some_and(|m| prefix[i + 1].sub(prefix[start]) > m)
                });
                let (mut end, next) = if let Some(i) = overflow {
                    (start + 1..i)
                        .rev()
                        .find(|&k| chars[k] == ' ')
                        .map_or((i, i), |k| (k, k + 1))
                } else {
                    (chars.len(), chars.len())
                };
                while end > start && chars[end - 1] == ' ' {
                    end -= 1;
                }
                expected.push(Line {
                    start,
                    end,
                    width: prefix[end].sub(prefix[start]),
                });
                start = next;
            }
            assert_eq!(actual, expected, "{chars:?} {limit:?}");
        }
    }
}

#[test]
fn unbounded_label_matches_an_exact_width_box() {
    let font = super::FontId::DEFAULT.chain(16).unwrap();
    for text in ["", "   ", "  Score 12  ", "é 界 ", "A\r B", " \r", "\r\r"] {
        let width = text
            .trim_end_matches(' ')
            .chars()
            .fold(Fx::ZERO, |w, ch| w.add(advance(&font, ch)));
        for align in [Align::Left, Align::Center, Align::Right] {
            let mut room = LayoutRoom::default();
            layout_into(font, text, None, align, &mut room);
            assert_eq!(room.chars.capacity(), 0);
            assert_eq!(room.laid, layout(font, text, Some(width), align));
        }
    }
}
