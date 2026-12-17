//! Pure integer owed-tick accumulator for online play (rollback netcode rule 19).

const NS_PER_SEC: u128 = 1_000_000_000;

/// Integer nanosecond-to-tick accumulator capped at `P + 1` owed ticks (rule 19).
///
/// Unlike offline `TickClock`, `OwedTicks` never drops due ticks during normal play and discards
/// excess ticks above `P + 1` while stalled, suspended, or after any frame, plus the single tick
/// skipped by a time-sync slowdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwedTicks {
    tick_rate: u32,
    max_owed: u32,
    accum_scaled: u128,
    owed: u32,
    discarded_stalled: u64,
    discarded_normal: u64,
    slowdown_skipped: u64,
}

impl OwedTicks {
    /// Creates a new accumulator for `tick_rate` Hz (clamped to `>= 1`) and prediction window `prediction` (`P`).
    pub const fn new(tick_rate: u32, prediction: u8) -> Self {
        let rate = if tick_rate == 0 { 1 } else { tick_rate };
        Self {
            tick_rate: rate,
            max_owed: (prediction as u32) + 1,
            accum_scaled: 0,
            owed: 0,
            discarded_stalled: 0,
            discarded_normal: 0,
            slowdown_skipped: 0,
        }
    }

    /// Maximum owed ticks retained (`P + 1`).
    pub const fn max_owed(&self) -> u32 {
        self.max_owed
    }

    /// Currently owed ticks waiting to run.
    pub const fn owed(&self) -> u32 {
        self.owed
    }

    /// Updates `max_owed` when `prediction` becomes known from `MatchStart`.
    pub fn set_prediction(&mut self, prediction: u8) {
        self.max_owed = u32::from(prediction) + 1;
        self.cap_owed(true);
    }

    /// Adds whole ticks directly (e.g. to seed a peer ahead in tests).
    pub fn add_ticks(&mut self, ticks: u32) {
        self.owed = self.owed.saturating_add(ticks);
    }

    /// Advances the accumulator by `elapsed_ns` nanoseconds and returns the due ticks for this frame
    /// (at most `P + 1`). While `stalled_or_suspended`, excess owed ticks above `P + 1` are discarded.
    pub fn advance(&mut self, elapsed_ns: u64, stalled_or_suspended: bool) -> u32 {
        self.accum_scaled = self
            .accum_scaled
            .saturating_add(u128::from(elapsed_ns).saturating_mul(u128::from(self.tick_rate)));
        let added = (self.accum_scaled / NS_PER_SEC).min(u128::from(u32::MAX)) as u32;
        self.accum_scaled %= NS_PER_SEC;
        self.owed = self.owed.saturating_add(added);
        if stalled_or_suspended {
            self.cap_owed(true);
        }
        self.owed.min(self.max_owed)
    }

    /// Records the ticks actually run (`ran`), whether a time-sync slowdown discarded one tick
    /// (`slowed`), and caps any remaining owed ticks to `P + 1` (rule 19).
    pub fn consume(&mut self, ran: u32, slowed: bool, stalled_or_suspended: bool) {
        let skipped = u32::from(slowed);
        if slowed {
            self.slowdown_skipped = self.slowdown_skipped.saturating_add(1);
        }
        self.owed = self.owed.saturating_sub(ran.saturating_add(skipped));
        self.cap_owed(stalled_or_suspended);
    }

    /// Remaining sub-tick progress numerator in `0..1_000_000_000` (for host interpolation).
    pub const fn subtick_fraction_ns(&self) -> u32 {
        self.accum_scaled as u32
    }

    /// Ticks discarded above `P + 1` while stalled or suspended.
    pub const fn discarded_stalled(&self) -> u64 {
        self.discarded_stalled
    }

    /// Ticks discarded above `P + 1` after a non-stalled frame.
    pub const fn discarded_normal(&self) -> u64 {
        self.discarded_normal
    }

    /// Ticks discarded by time-sync one-tick slowdowns.
    pub const fn slowdown_skipped(&self) -> u64 {
        self.slowdown_skipped
    }

    fn cap_owed(&mut self, stalled_or_suspended: bool) {
        if self.owed > self.max_owed {
            let extra = u64::from(self.owed - self.max_owed);
            self.owed = self.max_owed;
            if stalled_or_suspended {
                self.discarded_stalled = self.discarded_stalled.saturating_add(extra);
            } else {
                self.discarded_normal = self.discarded_normal.saturating_add(extra);
            }
        }
    }
}
