//! 60 Hz NTSC VBlank tick pacing for Sega Master System games.

/// One second in microseconds.
const SECOND_MICROS: i64 = 1_000_000;
/// NTSC Sega Master System display refresh rate (Hz).
pub const VBLANK_HZ: u32 = 60;

/// Turns a 60 Hz VBlank counter or microsecond clock into whole deterministic simulation ticks.
#[derive(Clone, Debug)]
pub struct Pace {
    rate: u32,
    last: Option<u64>,
    owed_micros: i64,
    vblank_acc: u32,
}

impl Pace {
    /// Creates a pacer for `rate` ticks per second on a 60 Hz NTSC Master System display.
    /// Supports rates that divide 60 (`60`, `30`, `20`, `15`, `12`, `10`, `6`, `5`, `4`, `3`, `2`, `1`) or `120` Hz.
    pub fn new(rate: u32) -> Option<Pace> {
        if rate == 0 || !(rate == 2 * VBLANK_HZ || VBLANK_HZ.is_multiple_of(rate)) {
            return None;
        }
        Some(Pace {
            rate,
            last: None,
            owed_micros: 0,
            vblank_acc: VBLANK_HZ - rate.min(VBLANK_HZ),
        })
    }

    /// Display refresh rate in frames per second (`60`).
    pub fn refresh_rate(&self) -> u32 {
        VBLANK_HZ
    }

    /// Configured game tick rate in ticks per second.
    pub fn tick_rate(&self) -> u32 {
        self.rate
    }

    /// Exact integer tick count due on one 60 Hz hardware VBlank interrupt (zero clock jitter).
    pub fn vblank_ticks(&mut self) -> u32 {
        self.vblank_acc += self.rate;
        let due = self.vblank_acc / VBLANK_HZ;
        self.vblank_acc %= VBLANK_HZ;
        due
    }

    /// Ticks due at host timestamp `now_micros` (used by `Device` / `Pretend`).
    pub fn ticks(&mut self, now_micros: u64) -> u32 {
        let Some(last) = self.last.replace(now_micros) else {
            return 1;
        };
        let passed = i64::try_from(now_micros.saturating_sub(last)).unwrap_or(i64::MAX);
        self.owed_micros = self
            .owed_micros
            .saturating_add(passed.saturating_mul(i64::from(self.rate)));
        let due = (self.owed_micros.saturating_add(SECOND_MICROS / 8))
            .div_euclid(SECOND_MICROS)
            .max(0);
        let most = i64::from(self.rate.div_ceil(VBLANK_HZ)) + 2;
        if due > most {
            self.owed_micros = 0;
            return most as u32;
        }
        self.owed_micros -= due * SECOND_MICROS;
        due as u32
    }

    /// Resets timing state so the next call starts fresh.
    pub fn skip(&mut self) {
        self.last = None;
        self.owed_micros = 0;
        self.vblank_acc = VBLANK_HZ - self.rate.min(VBLANK_HZ);
    }
}
