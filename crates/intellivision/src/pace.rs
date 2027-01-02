//! Exact integer 60 Hz NTSC VBlank tick pacing for Mattel Intellivision games.

const NTSC_HZ: u32 = 60;
const MICROS_PER_SEC: i64 = 1_000_000;

/// Converts either 60 Hz NTSC VBlank interrupts or microsecond timestamps into whole game ticks.
#[derive(Clone, Debug)]
pub struct Pace {
    rate: u32,
    vblank_accum: u32,
    last_micros: Option<u64>,
    owed: i64,
}

impl Pace {
    /// Creates a 60 Hz NTSC pacer for a game running at `rate` ticks/second (`120`, or any divisor of `60` such as
    /// `60, 30, 20, 15, 12, 10, 6, 5`). Returns `None` if `rate == 0` or 60 Hz cannot pace `rate` evenly.
    pub fn new(rate: u32) -> Option<Pace> {
        if rate == 0 || !(rate == 2 * NTSC_HZ || NTSC_HZ.is_multiple_of(rate)) {
            return None;
        }
        Some(Pace {
            rate,
            vblank_accum: NTSC_HZ.saturating_sub(rate),
            last_micros: None,
            owed: 0,
        })
    }

    /// Display VBlank refresh rate in Hz (`60` for NTSC Intellivision).
    pub const fn refresh_rate(&self) -> u32 {
        NTSC_HZ
    }

    /// Configured game tick rate in Hz.
    pub const fn tick_rate(&self) -> u32 {
        self.rate
    }

    /// Advances by exactly one 60 Hz NTSC VBlank interrupt and returns the exact number of game ticks due (`0`, `1`, or `2`).
    pub fn step_vblank(&mut self) -> u32 {
        self.vblank_accum = self.vblank_accum.saturating_add(self.rate);
        let ticks = self.vblank_accum / NTSC_HZ;
        self.vblank_accum %= NTSC_HZ;
        ticks
    }

    /// Microsecond wall-clock pacing for host/Pretend tests, matching `handheld::Pace` jitter tolerance.
    pub fn ticks(&mut self, now_micros: u64) -> u32 {
        let Some(last) = self.last_micros.replace(now_micros) else {
            return 1;
        };
        let passed = i64::try_from(now_micros.saturating_sub(last)).unwrap_or(i64::MAX);
        self.owed = self
            .owed
            .saturating_add(passed.saturating_mul(i64::from(self.rate)));
        let due = self
            .owed
            .saturating_add(MICROS_PER_SEC / 8)
            .div_euclid(MICROS_PER_SEC)
            .max(0);
        let most = i64::from(self.rate.div_ceil(NTSC_HZ)) + 2;
        if due > most {
            self.owed = 0;
            return most as u32;
        }
        self.owed -= due * MICROS_PER_SEC;
        due as u32
    }

    /// Resets pacing state after a suspend/resume.
    pub fn reset(&mut self) {
        self.vblank_accum = NTSC_HZ.saturating_sub(self.rate);
        self.last_micros = None;
        self.owed = 0;
    }
}
