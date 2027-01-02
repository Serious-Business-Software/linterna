//! Integer microsecond VBlank pacer aligned to the Game Boy's ~60 Hz vertical blank rate.

const MICROSECONDS_PER_SEC: i64 = 1_000_000;
const DMG_REFRESH_HZ: u32 = 60;

/// Converts monotonic microsecond timestamps into exact simulation tick counts per VBlank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pace {
    rate: u32,
    refresh: u32,
    last: Option<u64>,
    owed: i64,
}

impl Pace {
    /// Creates a pacer for `rate` ticks/sec when `rate` divides 60 evenly or equals 120 (2 ticks/frame).
    pub fn new(rate: u32) -> Option<Pace> {
        if rate == 0 {
            return None;
        }
        let compatible = rate == 2 * DMG_REFRESH_HZ || DMG_REFRESH_HZ.is_multiple_of(rate);
        if !compatible {
            return None;
        }
        Some(Pace {
            rate,
            refresh: DMG_REFRESH_HZ,
            last: None,
            owed: 0,
        })
    }

    /// Nominal display refresh frequency in Hz (`60`).
    pub fn refresh_rate(&self) -> u32 {
        self.refresh
    }

    /// Simulation tick rate in Hz.
    pub fn tick_rate(&self) -> u32 {
        self.rate
    }

    /// Number of simulation ticks due at `now` microseconds.
    pub fn ticks(&mut self, now: u64) -> u32 {
        let Some(last) = self.last.replace(now) else {
            return 1;
        };
        let elapsed = i64::try_from(now.saturating_sub(last)).unwrap_or(i64::MAX);
        self.owed = self
            .owed
            .saturating_add(elapsed.saturating_mul(i64::from(self.rate)));
        let due = self
            .owed
            .saturating_add(MICROSECONDS_PER_SEC / 8)
            .div_euclid(MICROSECONDS_PER_SEC)
            .max(0);
        let cap = i64::from(self.rate.div_ceil(self.refresh)) + 2;
        if due > cap {
            self.owed = 0;
            return cap as u32;
        }
        self.owed -= due * MICROSECONDS_PER_SEC;
        due as u32
    }

    /// Drops accumulated elapsed time up to `now` (e.g. after loading SRAM).
    pub fn drop_until(&mut self, now: u64) {
        self.last = Some(now);
        self.owed = 0;
    }

    /// Resets pacing so the next call executes a single fresh tick.
    pub fn skip(&mut self) {
        self.last = None;
        self.owed = 0;
    }
}
