//! Exact integer 60 Hz NTSC tick pacing for Atari 2600 games.

/// One second in microseconds.
const TICK: i64 = 1_000_000;
/// NTSC vertical refresh rate (60 Hz).
pub const NTSC_REFRESH: u32 = 60;

/// Turns a microsecond clock into fixed game ticks for a 60 Hz NTSC display.
#[derive(Clone, Debug)]
pub struct Pace {
    rate: u32,
    last: Option<u64>,
    owed: i64,
}

impl Pace {
    /// Creates a pacer for `rate` ticks per second, or `None` when `rate == 0` or 60 Hz is not an
    /// integer multiple (or half) of `rate` (supports `120, 60, 30, 20, 15, 12, 10, 6, 5, 4, 3, 2, 1`).
    pub fn new(rate: u32) -> Option<Pace> {
        if rate == 0 {
            return None;
        }
        let valid = rate == 2 * NTSC_REFRESH || NTSC_REFRESH.is_multiple_of(rate);
        valid.then_some(Pace {
            rate,
            last: None,
            owed: 0,
        })
    }

    pub fn refresh_rate(&self) -> u32 {
        NTSC_REFRESH
    }

    pub fn tick_rate(&self) -> u32 {
        self.rate
    }

    /// Number of game ticks due at `now` microseconds. The first call runs 1 tick.
    pub fn ticks(&mut self, now: u64) -> u32 {
        let Some(last) = self.last.replace(now) else {
            return 1;
        };
        let passed = i64::try_from(now.saturating_sub(last)).unwrap_or(i64::MAX);
        self.owed = self
            .owed
            .saturating_add(passed.saturating_mul(self.rate.into()));
        let due = (self.owed.saturating_add(TICK / 8)).div_euclid(TICK).max(0);
        let most = i64::from(self.rate.div_ceil(NTSC_REFRESH)) + 2;
        if due > most {
            self.owed = 0;
            return most as u32;
        }
        self.owed -= due * TICK;
        due as u32
    }

    pub fn skip(&mut self) {
        self.last = None;
        self.owed = 0;
    }
}
