//! A fixed-step clock: turns elapsed wall time into a number of simulation ticks and an interpolation fraction.
//!
//! When more ticks are due than the cap allows, the clock runs the cap and drops the rest of the whole ticks due, so
//! game time slows down (time dilation) instead of a backlog building up and every later frame chasing it. The tick
//! length and the tick sequence never change; only how many ticks run per wall-clock second does.

/// The default cap: most ticks one call to `advance` returns.
pub const MAX_TICKS_PER_FRAME: u32 = 8;
/// The cap the windowed runner uses, so a slow tick costs at most two ticks of wall time per frame.
pub const WINDOWED_MAX_TICKS: u32 = 2;
/// Wall time over which `ratio` is measured.
const RATIO_WINDOW_NS: u64 = 1_000_000_000;

pub struct TickClock {
    tick_rate: u32,
    max_ticks: u32,
    accumulator_ns: u64,
    real_ns: u64,
    dropped_ns: u64,
    window_real_ns: u64,
    window_dropped_ns: u64,
    ratio: f64,
}

impl TickClock {
    pub fn new(tick_rate: u32) -> TickClock {
        TickClock::with_max_ticks(tick_rate, MAX_TICKS_PER_FRAME)
    }

    /// A clock that runs at most `max_ticks` (at least 1) ticks per `advance`.
    pub fn with_max_ticks(tick_rate: u32, max_ticks: u32) -> TickClock {
        TickClock {
            tick_rate: tick_rate.max(1),
            max_ticks: max_ticks.max(1),
            accumulator_ns: 0,
            real_ns: 0,
            dropped_ns: 0,
            window_real_ns: 0,
            window_dropped_ns: 0,
            ratio: 1.0,
        }
    }

    /// Adds `elapsed_ns` and returns the ticks to run now (at most the cap) and the fraction of the next tick already
    /// elapsed, in `[0, 1)`. If more ticks were due than the cap, the extra whole ticks are dropped (game time slows).
    pub fn advance(&mut self, elapsed_ns: u64) -> (u32, f32) {
        let step = 1_000_000_000 / u64::from(self.tick_rate);
        self.accumulator_ns = self.accumulator_ns.saturating_add(elapsed_ns);
        let due = self.accumulator_ns / step;
        let ticks = due.min(u64::from(self.max_ticks)) as u32;
        let dropped = (due - u64::from(ticks)) * step;
        self.accumulator_ns -= u64::from(ticks) * step + dropped;
        self.real_ns = self.real_ns.saturating_add(elapsed_ns);
        self.dropped_ns = self.dropped_ns.saturating_add(dropped);
        self.window_real_ns = self.window_real_ns.saturating_add(elapsed_ns);
        self.window_dropped_ns = self.window_dropped_ns.saturating_add(dropped);
        if self.window_real_ns >= RATIO_WINDOW_NS {
            self.ratio = time_ratio(self.window_real_ns, self.window_dropped_ns);
            self.window_real_ns = 0;
            self.window_dropped_ns = 0;
        }
        let frac = (self.accumulator_ns as f64 / step as f64) as f32;
        (ticks, frac.min(1.0 - f32::EPSILON / 2.0))
    }

    /// Game time per real time over the last whole second measured: 1.0 at full speed, lower when dilated. 1.0 until
    /// a second has passed.
    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    /// Time accumulated toward the next tick, always less than one tick.
    pub fn backlog_ns(&self) -> u64 {
        self.accumulator_ns
    }

    /// All wall time passed to `advance`.
    pub fn real_ns(&self) -> u64 {
        self.real_ns
    }

    /// All wall time dropped because the cap was hit.
    pub fn dropped_ns(&self) -> u64 {
        self.dropped_ns
    }
}

/// Game time per real time for `real_ns` of wall time of which `dropped_ns` was dropped; 1.0 when no time passed.
pub fn time_ratio(real_ns: u64, dropped_ns: u64) -> f64 {
    match real_ns {
        0 => 1.0,
        r => 1.0 - dropped_ns.min(r) as f64 / r as f64,
    }
}
