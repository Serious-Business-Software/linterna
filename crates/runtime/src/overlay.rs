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

/// Makes `out` the frame's list `curr`, for a runner to add what it draws over the game. The game's items keep their clips,
/// materials, blend modes and flashes, which copying them one by one would drop.
pub fn copy_frame(curr: &DrawList, out: &mut DrawList) {
    out.clone_from(curr);
}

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
    let width = panel_width(lines);
    let height = panel_height(lines.len());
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

/// The height in pixels of a panel of `lines` lines of the default font at [`TEXT_PX`], with padding.
pub fn panel_height(lines: usize) -> i32 {
    let font = FontId::DEFAULT.font().size(TEXT_PX);
    let line_height = font.map_or(LINE_STEP, |f| ceil(f.line_height));
    LINE_STEP * (lines as i32 - 1) + line_height + PAD * 2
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
/// The key that switches the overlay between stats and the profiler view while the overlay is shown.
pub const PROFILER_KEY: KeyCode = KeyCode::F4;

/// Whether the overlay is shown, whether it displays the profiler view, and whether its keys are enabled.
/// Both runners pass every key event through [`DebugOverlay::takes`] before their input sees it, so taken
/// keys never reach a game or a recording.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DebugOverlay {
    shown: bool,
    key: bool,
    held: bool,
    profiler: bool,
    profiler_held: bool,
}

impl DebugOverlay {
    /// Starts shown or hidden, with the key on or off.
    pub fn new(shown: bool, key: bool) -> DebugOverlay {
        DebugOverlay {
            shown,
            key,
            held: false,
            profiler: false,
            profiler_held: false,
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

    /// True while the overlay is switched to the profiler view.
    pub fn is_profiler(&self) -> bool {
        self.profiler
    }

    /// True when [`OVERLAY_KEY`] toggles the panel; when false the key goes to the game like any other.
    pub fn key_enabled(&self) -> bool {
        self.key
    }

    /// Shows or hides the panel.
    pub fn set_shown(&mut self, shown: bool) {
        self.shown = shown;
    }

    /// Selects the profiler view (`true`) or the stats view (`false`).
    pub fn set_profiler(&mut self, profiler: bool) {
        self.profiler = profiler;
    }

    /// Shows the panel if hidden and hides it if shown.
    pub fn toggle(&mut self) {
        self.shown = !self.shown;
    }

    /// Switches between the stats view and the profiler view.
    pub fn toggle_profiler(&mut self) {
        self.profiler = !self.profiler;
    }

    /// Clears tracked key-hold flags (for example when window focus is lost).
    pub fn reset_held(&mut self) {
        self.held = false;
        self.profiler_held = false;
    }

    /// Takes `event` when it is [`OVERLAY_KEY`] (and the key is on) or [`PROFILER_KEY`] while the overlay is
    /// shown (or finishing a held press): each press toggles once and press and release are kept from the game.
    pub fn takes(&mut self, event: &DeviceEvent) -> bool {
        match *event {
            DeviceEvent::Key(OVERLAY_KEY, down) if self.key => {
                if down && !self.held {
                    self.toggle();
                }
                self.held = down;
                true
            }
            DeviceEvent::Key(PROFILER_KEY, down)
                if self.key && (self.shown || self.profiler_held) =>
            {
                if down && !self.profiler_held && self.shown {
                    self.toggle_profiler();
                }
                self.profiler_held = down;
                true
            }
            _ => false,
        }
    }
}

/// Times the runner keeps for the overlay: each drawn frame, each sim tick, the sim, draw and audio time of each
/// frame, and the ticks and frames run over each full second.
#[derive(Default)]
pub struct OverlayMeter {
    frames: FrameStats,
    ticks: FrameStats,
    second_ns: u64,
    second_ticks: u64,
    rate: u32,
    sims: FrameStats,
    draws: FrameStats,
    audios: FrameStats,
    frame_sim_ns: u64,
    frame_draw_ns: u64,
    frame_audio_ns: u64,
    second_frames: u64,
    fps: u32,
}

impl OverlayMeter {
    /// Records one sim tick that took `tick_ns` of wall time.
    pub fn tick(&mut self, tick_ns: u64) {
        self.ticks.record(tick_ns);
        self.second_ticks += 1;
        self.frame_sim_ns = self.frame_sim_ns.saturating_add(tick_ns);
    }

    /// Adds `draw_ns` of wall time spent drawing to the current frame's total: the game's draw after each tick, and
    /// building and presenting the frame.
    pub fn draw(&mut self, draw_ns: u64) {
        self.frame_draw_ns = self.frame_draw_ns.saturating_add(draw_ns);
    }

    /// Adds `audio_ns` of wall time spent in the audio player to the current frame's total. Without the runtime's
    /// `audio` feature nothing is timed and audio shows 0.00 ms.
    pub fn audio(&mut self, audio_ns: u64) {
        self.frame_audio_ns = self.frame_audio_ns.saturating_add(audio_ns);
    }

    /// Ends a frame that was not drawn: its sim, draw and audio totals are dropped and nothing is recorded, so they
    /// never add to the next drawn frame.
    pub fn skip_frame(&mut self) {
        (self.frame_sim_ns, self.frame_draw_ns, self.frame_audio_ns) = (0, 0, 0);
    }

    /// Records a frame `frame_ns` long. Once a second has passed, the ticks recorded over it (scaled to exactly one
    /// second, to the nearest tick) become the rate shown, and the count starts again.
    /// The frame also closes its sim, draw and audio totals, and its frames count towards the frames per second the same way.
    pub fn frame(&mut self, frame_ns: u64) {
        self.frames.record(frame_ns);
        self.sims.record(std::mem::take(&mut self.frame_sim_ns));
        self.draws.record(std::mem::take(&mut self.frame_draw_ns));
        self.audios.record(std::mem::take(&mut self.frame_audio_ns));
        self.second_frames += 1;
        self.second_ns = self.second_ns.saturating_add(frame_ns);
        if self.second_ns >= NS_PER_SECOND {
            self.rate = per_second(self.second_ticks, self.second_ns);
            self.fps = per_second(self.second_frames, self.second_ns);
            (self.second_ns, self.second_ticks, self.second_frames) = (0, 0, 0);
        }
    }

    /// Frames per second and the median sim, draw and audio time of a frame.
    pub fn times(&self) -> FrameTimes {
        FrameTimes {
            fps: self.fps,
            sim_ns: self.sims.summary().median_ns,
            draw_ns: self.draws.summary().median_ns,
            audio_ns: self.audios.summary().median_ns,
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

/// `count` over `ns` scaled to exactly one second, to the nearest whole number.
fn per_second(count: u64, ns: u64) -> u32 {
    let n = (u128::from(count) * u128::from(NS_PER_SECOND) + u128::from(ns / 2)) / u128::from(ns);
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The first draw id of the frame times panel, clear of the stats panel's ids.
pub const TIMES_DRAW_ID: u32 = DRAW_ID + 16;
/// Pixels between the stats panel and the frame times panel under it.
const PANEL_GAP: i32 = 4;

/// The first draw id of the panel with the graphics card's time, clear of the other two.
const GPU_DRAW_ID: u32 = TIMES_DRAW_ID + 16;

/// Appends one more panel, under the frame times ([`FrameTimes::draw`]), with the time the graphics card worked on a
/// frame. Nothing where no time is known.
pub fn draw_gpu_time(gpu_ns: Option<u64>, out: &mut DrawList) {
    let Some(ns) = gpu_ns else {
        return;
    };
    let top = MARGIN + panel_height(4) + PANEL_GAP + panel_height(1) + PANEL_GAP;
    draw_panel(
        out,
        &[format!("gpu {} ms a frame", ms(ns))],
        MARGIN,
        top,
        GPU_DRAW_ID,
    );
}

/// Frames drawn per second and where a frame's time goes: the median sim, draw and audio wall time of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameTimes {
    /// Frames drawn in the last full second.
    pub fps: u32,
    /// Wall time of all the sim ticks one frame ran, in nanoseconds.
    pub sim_ns: u64,
    /// Wall time one frame spent drawing (the game's draw after each tick, then building and presenting the frame),
    /// in nanoseconds.
    pub draw_ns: u64,
    /// Wall time one frame spent in the audio player, in nanoseconds.
    pub audio_ns: u64,
}

impl FrameTimes {
    /// The panel's one line: `60 fps; sim 0.50 ms, draw 1.20 ms, audio 0.05 ms a frame`.
    pub fn line(&self) -> String {
        format!(
            "{} fps; sim {} ms, draw {} ms, audio {} ms a frame",
            self.fps,
            ms(self.sim_ns),
            ms(self.draw_ns),
            ms(self.audio_ns)
        )
    }

    /// Appends a one-line panel to `out` in screen space, directly under the stats panel
    /// ([`OverlayStats::draw`]), with ids from [`TIMES_DRAW_ID`]. Nothing already in `out` changes.
    pub fn draw(&self, out: &mut DrawList) {
        let top = MARGIN + panel_height(4) + PANEL_GAP;
        draw_panel(out, &[self.line()], MARGIN, top, TIMES_DRAW_ID);
    }
}
