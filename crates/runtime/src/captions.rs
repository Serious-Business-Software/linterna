//! Drawing sound captions (QW-4): the lines of `audio::captions::Captions`, at the bottom centre of the safe area,
//! sized by the player's text scale. Like the debug overlay it is drawn on a copy of the frame's list, never into
//! the session. It uses no audio types, so it builds without the `audio` feature.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::a11y::SoundSide;
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Space};
use ui::{Insets, TextScale, packed_px};

/// How long a caption stays, in nanoseconds of wall time (matches `audio::captions::CAPTION_NS`).
pub const CAPTION_NS: u64 = 3_000_000_000;
/// Most captions shown at once (matches `audio::captions::MAX_CAPTIONS`).
pub const MAX_CAPTIONS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
struct BufferLine {
    text: String,
    side: Option<SoundSide>,
    left_ns: u64,
}

/// Audio-free caption buffer used when `feature = "audio"` is off, audio is absent, or a web game is silent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaptionBuffer {
    shown: Vec<BufferLine>,
}

impl CaptionBuffer {
    /// Adds a resolved caption line, refreshing TTL when the same `(text, side)` is already shown.
    pub fn push_line(&mut self, text: String, side: Option<SoundSide>) {
        self.shown
            .retain(|c| (c.text.as_str(), c.side) != (text.as_str(), side));
        self.shown.push(BufferLine {
            text,
            side,
            left_ns: CAPTION_NS,
        });
        if self.shown.len() > MAX_CAPTIONS {
            self.shown.remove(0);
        }
    }

    pub fn advance(&mut self, dt_ns: u64) {
        for line in &mut self.shown {
            line.left_ns = line.left_ns.saturating_sub(dt_ns);
        }
        self.shown.retain(|c| c.left_ns > 0);
    }

    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    pub fn lines(&self) -> Vec<String> {
        self.shown
            .iter()
            .map(|c| match c.side {
                Some(SoundSide::Left) => format!("< {}", c.text),
                Some(SoundSide::Right) => format!("{} >", c.text),
                None => c.text.clone(),
            })
            .collect()
    }
}

/// The audio-backed lines to draw for this game state, oldest first.
#[cfg(feature = "audio")]
pub fn audio_lines<G: game::Game>(
    captions: &audio::captions::Captions,
    state: &G::State,
) -> Vec<String> {
    captions.lines_with_video(G::show_video_captions(state))
}

/// The buffer a video step may write to. Hidden cues are removed before sound captions are added,
/// so they cannot use any of the available caption slots.
#[cfg(feature = "audio")]
pub fn video_target<'a, G: game::Game>(
    captions: Option<&'a mut audio::captions::Captions>,
    state: &G::State,
) -> Option<&'a mut audio::captions::Captions> {
    let captions = captions?;
    if G::show_video_captions(state) {
        Some(captions)
    } else {
        captions.set_video(&[]);
        None
    }
}

/// The first draw id of the captions: per line, a backing then the text.
pub const DRAW_ID: u32 = 0x7d00_0000;
/// The layer of the caption text, above scene transitions and UI screens and modals, below tooltips and the
/// debug overlay; the backings are one layer below.
pub const LAYER: i8 = 125;
/// The caption size in pixels at 100% text scale.
pub const WANTED_PX: u16 = 20;
/// Pixels between the safe area's bottom edge and the lowest caption.
const BOTTOM: i32 = 24;
/// Pixels between a caption's text and its backing's edge, and the least gap to the safe area's sides.
const PAD: i32 = 8;
/// Pixels between two captions' backings.
const GAP: i32 = 4;
const BACKING: Rgba = Rgba::new(0, 0, 0, 200);
const ELLIPSIS: &str = "...";

/// The packed text size captions draw at for `scale`: [`WANTED_PX`] scaled, then the largest packed size at or
/// below it (UI contract rule 13).
pub fn text_px(scale: TextScale) -> u16 {
    let wanted = u32::from(WANTED_PX) * scale.percent() / 100;
    packed_px(u16::try_from(wanted).unwrap_or(u16::MAX))
}

/// Appends `lines` (oldest first, so the newest is lowest) to `out` in screen space, centred in the safe area
/// `safe` above its bottom edge, at [`text_px`] of `scale`. A line wider than the safe area is cut with `...`.
pub fn draw(out: &mut DrawList, lines: &[String], scale: TextScale, safe: Insets) {
    draw_on(out, lines, scale, safe, game::Screen::LANDSCAPE.size);
}

/// `draw` on a game screen of `size` (`Game::SCREEN.size`, E5 rule 13), with `safe` insets of that screen.
pub fn draw_on(
    out: &mut DrawList,
    lines: &[String],
    scale: TextScale,
    safe: Insets,
    size: [u16; 2],
) {
    let px = text_px(scale);
    let Some(font) = FontId::DEFAULT.font().size(px) else {
        return;
    };
    let [screen_w, screen_h] = size.map(i32::from);
    let (left, right) = (i32::from(safe.left), screen_w - i32::from(safe.right));
    let centre = (left + right) / 2;
    let max_text = (right - left - 4 * PAD).max(0);
    let line_h = ceil(font.line_height);
    let box_h = line_h + 2 * PAD;
    let mut bottom = screen_h - i32::from(safe.bottom) - BOTTOM;
    for (n, line) in (0u32..).zip(lines.iter().rev()) {
        let text = fit(font, line, max_text);
        let width = ceil(game::text::measure(font, &text)) + 2 * PAD;
        let half = Vec2Fx::new(Fx::ratio(width, 2), Fx::ratio(box_h, 2));
        let top = bottom - box_h;
        let backing = DrawItem::Fill {
            center: at(centre, top).offset(Vec2Fx::new(Fx::ZERO, half.y)),
            half,
            shape: FillShape::Rect,
            color: BACKING,
            layer: LAYER - 1,
        };
        out.push_in(Space::Screen, DRAW_ID + 2 * n, true, backing);
        let text = DrawItem::Text {
            pos: at(centre, top + PAD),
            text,
            font: FontId::DEFAULT,
            px,
            color: Color::White,
            align: Align::Center,
            max_width: None,
            layer: LAYER,
        };
        out.push_in(Space::Screen, DRAW_ID + 2 * n + 1, true, text);
        bottom = top - GAP;
    }
}

/// `line`, or as much of it as fits in `max` pixels with `...` after it.
fn fit(font: &game::text::FontSize, line: &str, max: i32) -> String {
    if ceil(game::text::measure(font, line)) <= max {
        return line.to_string();
    }
    let mut cut: Vec<char> = line.chars().collect();
    while !cut.is_empty() {
        cut.pop();
        let text: String = cut.iter().collect::<String>() + ELLIPSIS;
        if ceil(game::text::measure(font, &text)) <= max {
            return text;
        }
    }
    ELLIPSIS.to_string()
}

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn ceil(v: Fx) -> i32 {
    (v.raw() + 0xffff) >> 16
}
