//! Exact integer frame pacing for the 60 Hz NTSC Super NES display.

/// One second in microseconds.
const SECOND_MICROS: i64 = 1_000_000;
/// Super NES NTSC vertical refresh rate (60 Hz nominal).
pub const NTSC_REFRESH: u32 = 60;

/// Converts either a microsecond clock or discrete 60 Hz VBlank interrupts into simulation ticks.
#[derive(Clone, Debug)]
pub struct Pace {
    rate: u32,
    last: Option<u64>,
    owed: i64,
    vblank_acc: u32,
}

impl Pace {
    /// Creates a pacer for `rate` simulation ticks per second (`60, 30, 20, 15, 12, 10, 6, 5, 4, 3, 2, 1` or `120`),
    /// returning `None` if 60 Hz cannot pace `rate` evenly.
    pub fn new(rate: u32) -> Option<Pace> {
        if rate == 0 {
            return None;
        }
        let valid = rate == 2 * NTSC_REFRESH || NTSC_REFRESH.is_multiple_of(rate);
        if !valid {
            return None;
        }
        Some(Pace {
            rate,
            last: None,
            owed: 0,
            vblank_acc: NTSC_REFRESH.saturating_sub(rate.min(NTSC_REFRESH)),
        })
    }

    /// Display refresh frequency in Hz (`60`).
    pub fn refresh_rate(&self) -> u32 {
        NTSC_REFRESH
    }

    /// Exact number of simulation ticks to run on one 60 Hz hardware VBlank interrupt.
    ///
    /// At `rate == 60`, returns `1` every VBlank; at `rate == 30`, returns `1` on VBlank 0, `0` on VBlank 1, etc.
    pub fn vblank_ticks(&mut self) -> u32 {
        if self.rate == NTSC_REFRESH {
            return 1;
        }
        self.vblank_acc = self.vblank_acc.saturating_add(self.rate);
        let due = self.vblank_acc / NTSC_REFRESH;
        self.vblank_acc %= NTSC_REFRESH;
        due
    }

    /// Number of simulation ticks due at `now` microseconds on a host [`Device`](crate::Device).
    pub fn ticks(&mut self, now: u64) -> u32 {
        let Some(last) = self.last.replace(now) else {
            return 1;
        };
        let passed = i64::try_from(now.saturating_sub(last)).unwrap_or(i64::MAX);
        self.owed = self
            .owed
            .saturating_add(passed.saturating_mul(i64::from(self.rate)));
        let due = (self.owed.saturating_add(SECOND_MICROS / 8))
            .div_euclid(SECOND_MICROS)
            .max(0);
        let most = i64::from(self.rate.div_ceil(NTSC_REFRESH)) + 2;
        if due > most {
            self.owed = 0;
            return most as u32;
        }
        self.owed -= due * SECOND_MICROS;
        due as u32
    }

    /// Drops elapsed wall time up to `now` (e.g. after loading a save).
    pub fn drop_until(&mut self, now: u64) {
        self.last = Some(now);
        self.owed = 0;
    }

    /// Resets clock tracking so the next `ticks` call runs one immediate tick.
    pub fn skip(&mut self) {
        self.last = None;
        self.owed = 0;
    }
}
