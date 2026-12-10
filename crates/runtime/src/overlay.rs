//! The debug overlay: frame and tick timings, the draw item count, the tick and the state hash, as a small panel in
//! the top-left corner of the screen, and the same numbers headless as [`OverlayStats`].
//!
//! It is presentation only. The panel is added to the list a frame draws, after the game's items, never to the
//! session, so it cannot change a state hash, a recorded input, a replay or a capture.

use crate::input::{DeviceEvent, KeyCode};
use crate::stats::{FrameStats, StatsSummary};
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
        draw_panel(out, &self.lines(), MARGIN, MARGIN, DRAW_ID);
    }
}

/// The width in pixels of a panel of `lines`: the widest line in the default font at [`TEXT_PX`], and padding.
pub fn panel_width(lines: &[String]) -> i32 {
    let font = FontId::DEFAULT.font().size(TEXT_PX);
    let widest = lines
        .iter()
        .map(|line| font.map_or(0, |f| ceil(game::text::measure(f, line))))
        .max()
        .unwrap_or(0);
    widest + PAD * 2
}

/// Appends a panel of `lines` to `out` in screen space with its top-left corner at `left`, `top`: a see-through
/// backing, then each line in the default font, with ids from `first_id`. The overlay and the achievement toast
/// use it.
pub fn draw_panel(out: &mut DrawList, lines: &[String], left: i32, top: i32, first_id: u32) {
    let font = FontId::DEFAULT.font().size(TEXT_PX);
    let line_height = font.map_or(LINE_STEP, |f| ceil(f.line_height));
    let width = panel_width(lines);
    let height = LINE_STEP * (lines.len() as i32 - 1) + line_height + PAD * 2;
    let half = Vec2Fx::new(Fx::ratio(width, 2), Fx::ratio(height, 2));
    let backing = DrawItem::Fill {
        center: at(left, top).offset(half),
        half,
        shape: FillShape::Rect,
        color: BACKING,
        layer: LAYER - 1,
    };
    out.push_in(Space::Screen, first_id, true, backing);
    for (n, line) in (0..).zip(lines) {
        let text = DrawItem::Text {
            pos: at(left + PAD, top + PAD + LINE_STEP * n as i32),
            text: line.clone(),
            font: FontId::DEFAULT,
            px: TEXT_PX,
            color: Color::White,
            align: Align::Left,
            max_width: None,
            layer: LAYER,
        };
        out.push_in(Space::Screen, first_id + 1 + n, true, text);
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

/// The key that shows and hides the overlay in the desktop window and the web player.
pub const OVERLAY_KEY: KeyCode = KeyCode::F3;

/// Whether the overlay is shown, and whether [`OVERLAY_KEY`] toggles it. Both runners pass every key event through
/// [`DebugOverlay::takes`] before their input sees it, so the key never reaches a game or a recording.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DebugOverlay {
    shown: bool,
    key: bool,
    held: bool,
}

impl DebugOverlay {
    /// Starts shown or hidden, with the key on or off.
    pub fn new(shown: bool, key: bool) -> DebugOverlay {
        DebugOverlay {
            shown,
            key,
            held: false,
        }
    }

    /// Starts shown or hidden, with the key on unless `G` sets `Game::DEBUG_OVERLAY_KEY` to false.
    pub fn for_game<G: game::Game>(shown: bool) -> DebugOverlay {
        DebugOverlay::new(shown, G::DEBUG_OVERLAY_KEY)
    }

    /// True while the panel is drawn.
    pub fn is_shown(&self) -> bool {
        self.shown
    }

    /// True when [`OVERLAY_KEY`] toggles the panel; when false the key goes to the game like any other.
    pub fn key_enabled(&self) -> bool {
        self.key
    }

    /// Shows the panel if hidden and hides it if shown.
    pub fn toggle(&mut self) {
        self.shown = !self.shown;
    }

    /// Takes `event` when it is [`OVERLAY_KEY`] and the key is on: a press toggles the panel once however long the
    /// key is held, and the press and its release are kept from the game. Returns whether it took the event.
    pub fn takes(&mut self, event: &DeviceEvent) -> bool {
        match *event {
            DeviceEvent::Key(OVERLAY_KEY, down) if self.key => {
                if down && !self.held {
                    self.toggle();
                }
                self.held = down;
                true
            }
            _ => false,
        }
    }
}

/// Times the runner keeps for the overlay: each drawn frame, each sim tick, and the ticks run over each full second.
#[derive(Default)]
pub struct OverlayMeter {
    frames: FrameStats,
    ticks: FrameStats,
    second_ns: u64,
    second_ticks: u64,
    rate: u32,
}

impl OverlayMeter {
    /// Records one sim tick that took `tick_ns` of wall time.
    pub fn tick(&mut self, tick_ns: u64) {
        self.ticks.record(tick_ns);
        self.second_ticks += 1;
    }

    /// Records a frame `frame_ns` long. Once a second has passed, the ticks recorded over it (scaled to exactly one
    /// second, to the nearest tick) become the rate shown, and the count starts again.
    pub fn frame(&mut self, frame_ns: u64) {
        self.frames.record(frame_ns);
        self.second_ns = self.second_ns.saturating_add(frame_ns);
        if self.second_ns >= NS_PER_SECOND {
            let per_second = (u128::from(self.second_ticks) * u128::from(NS_PER_SECOND)
                + u128::from(self.second_ns / 2))
                / u128::from(self.second_ns);
            self.rate = u32::try_from(per_second).unwrap_or(u32::MAX);
            (self.second_ns, self.second_ticks) = (0, 0);
        }
    }

    /// The overlay's numbers now, for a session at `tick` with `hash` whose frame draws `draw_items` game items.
    pub fn stats(&self, tick: u32, hash: StateHash, draw_items: usize) -> OverlayStats {
        OverlayStats {
            frame: self.frames.summary(),
            tick_ns: self.ticks.summary().median_ns,
            ticks_per_second: self.rate,
            draw_items,
            tick,
            hash,
        }
    }
}

const NS_PER_SECOND: u64 = 1_000_000_000;
