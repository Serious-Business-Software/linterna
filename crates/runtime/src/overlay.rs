//! The debug overlay: frame and tick timings, the draw item count, the tick and the state hash, as a small panel in
//! the top-left corner of the screen, and the same numbers headless as [`OverlayStats`].
//!
//! It is presentation only. The panel is added to the list a frame draws, after the game's items, never to the
//! session, so it cannot change a state hash, a recorded input, a replay or a capture.

use crate::stats::StatsSummary;
use fixed::{Fx, StateHash, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Space};

/// The first draw id of the panel's screen-space items: the backing, then one per line.
pub const DRAW_ID: u32 = 0x7f00_0000;
/// The layer of the panel's text; the backing is one layer below.
pub const LAYER: i8 = i8::MAX;
/// The panel's text size in pixels (one of the default font's packed sizes).
pub const TEXT_PX: u16 = 16;
/// Pixels from the screen's top-left corner to the panel.
const MARGIN: i32 = 8;
/// Pixels between the panel's edge and its text.
const PAD: i32 = 6;
/// Pixels from one line's top to the next.
const LINE_STEP: i32 = 20;
/// The backing's colour: black, mostly opaque.
const BACKING: Rgba = Rgba::new(0, 0, 0, 190);

/// What the overlay shows, for a panel or a test: frame times from the window's stats, the time one sim tick
/// takes, ticks run per second, the items in the frame's draw list, the current tick and the state hash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OverlayStats {
    /// Frame times over the stats window.
    pub frame: StatsSummary,
    /// Wall time one sim tick took (the median of recent ticks), in nanoseconds.
    pub tick_ns: u64,
    /// Sim ticks run in the last second.
    pub ticks_per_second: u32,
    /// Items in the game's draw list for this frame, before the overlay's own.
    pub draw_items: usize,
    /// The session's current tick.
    pub tick: u32,
    /// The state hash at that tick.
    pub hash: StateHash,
}

/// Nanoseconds as milliseconds with two decimals, rounded half up: `16_666_667` is `16.67`.
pub fn ms(ns: u64) -> String {
    let hundredths = ns.saturating_add(5_000) / 10_000;
    format!("{}.{:02}", hundredths / 100, hundredths % 100)
}

impl OverlayStats {
    /// The panel's lines, top to bottom. The hash is cut to its first eight hex digits.
    pub fn lines(&self) -> [String; 4] {
        [
            format!(
                "frame {} ms, p99 {} ms",
                ms(self.frame.median_ns),
                ms(self.frame.p99_ns)
            ),
            format!(
                "sim {} ms a tick, {} ticks/s",
                ms(self.tick_ns),
                self.ticks_per_second
            ),
            format!("{} draw items", self.draw_items),
            format!("tick {}, hash {:08x}", self.tick, self.hash.a),
        ]
    }

    /// The panel's lines on one line, joined by `; `.
    pub fn describe(&self) -> String {
        self.lines().join("; ")
    }

    /// Appends the panel to `out` in screen space: a see-through backing sized to the widest line, then each line
    /// in the default font. Ids run from [`DRAW_ID`]; nothing already in `out` changes.
    pub fn draw(&self, out: &mut DrawList) {
        let lines = self.lines();
        let font = FontId::DEFAULT.font().size(TEXT_PX);
        let widest = lines
            .iter()
            .map(|line| font.map_or(0, |f| ceil(game::text::measure(f, line))))
            .max()
            .unwrap_or(0);
        let line_height = font.map_or(LINE_STEP, |f| ceil(f.line_height));
        let width = widest + PAD * 2;
        let height = LINE_STEP * (lines.len() as i32 - 1) + line_height + PAD * 2;
        let half = Vec2Fx::new(Fx::ratio(width, 2), Fx::ratio(height, 2));
        let backing = DrawItem::Fill {
            center: at(MARGIN, MARGIN).offset(half),
            half,
            shape: FillShape::Rect,
            color: BACKING,
            layer: LAYER - 1,
        };
        out.push_in(Space::Screen, DRAW_ID, true, backing);
        for (n, line) in (0..).zip(lines) {
            let text = DrawItem::Text {
                pos: at(MARGIN + PAD, MARGIN + PAD + LINE_STEP * n as i32),
                text: line,
                font: FontId::DEFAULT,
                px: TEXT_PX,
                color: Color::White,
                align: Align::Left,
                max_width: None,
                layer: LAYER,
            };
            out.push_in(Space::Screen, DRAW_ID + 1 + n, true, text);
        }
    }
}

/// A screen position in whole virtual pixels.
fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

/// `v` rounded up to whole pixels.
fn ceil(v: Fx) -> i32 {
    (v.raw() + 0xffff) >> 16
}
