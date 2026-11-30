//! A fixed-step clock: turns elapsed wall time into a number of simulation ticks and an interpolation fraction.

/// Most ticks one call to `advance` returns; any backlog beyond that is dropped rather than chased.
pub const MAX_TICKS_PER_FRAME: u32 = 8;

pub struct TickClock {
    tick_rate: u32,
    accumulator_ns: u64,
}

impl TickClock {
    pub fn new(tick_rate: u32) -> TickClock {
        TickClock {
            tick_rate: tick_rate.max(1),
            accumulator_ns: 0,
        }
    }

    /// Adds `elapsed_ns` and returns the ticks to run now (at most 8) and the fraction of the next tick already
    /// elapsed, in `[0, 1)`. If more than 8 ticks were due, the rest of the backlog is discarded.
    pub fn advance(&mut self, elapsed_ns: u64) -> (u32, f32) {
        let step = 1_000_000_000 / u64::from(self.tick_rate);
        self.accumulator_ns = self.accumulator_ns.saturating_add(elapsed_ns);
        let due = self.accumulator_ns / step;
        let ticks = due.min(u64::from(MAX_TICKS_PER_FRAME)) as u32;
        if due > u64::from(MAX_TICKS_PER_FRAME) {
            self.accumulator_ns = 0;
        } else {
            self.accumulator_ns -= u64::from(ticks) * step;
        }
        let frac = (self.accumulator_ns as f64 / step as f64) as f32;
        (ticks, frac.min(1.0 - f32::EPSILON / 2.0))
    }
}
