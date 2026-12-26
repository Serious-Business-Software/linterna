//! How many ticks each refresh of the display runs, in whole numbers, so the count is exact however long a game runs.

/// A second in the unit of [`Pace`]: a tick is this much, and a microsecond is worth the game's tick rate.
const TICK: i64 = 1_000_000;

/// Turns a clock into ticks.
#[derive(Clone, Debug)]
pub struct Pace {
    rate: u32,
    refresh: u32,
    last: Option<u64>,
    /// Time not yet played, less than a tick; a little below nothing after a tick that came early.
    owed: i64,
}

impl Pace {
    /// For a game of `rate` ticks a second, or `None` when no display rate here can follow it. The display runs at 50 or
    /// 30, and the game at that, at twice that, or at a whole fraction of it.
    pub fn new(rate: u32) -> Option<Pace> {
        let follows = |refresh: u32| rate == 2 * refresh || refresh.is_multiple_of(rate);
        let refresh = [50, 30].into_iter().find(|refresh| follows(*refresh))?;
        Some(Pace {
            rate,
            refresh,
            last: None,
            owed: 0,
        })
    }

    /// How often the display should refresh, in times a second.
    pub fn refresh_rate(&self) -> u32 {
        self.refresh
    }

    /// The ticks to run now. The first call, and the first after [`Pace::skip`], runs one. A tick is run up to an eighth
    /// of its length early, and the difference is carried, so a clock that jitters neither skips one nor runs two. At
    /// most two more than a refresh's share are run, and time beyond them is dropped.
    pub fn ticks(&mut self, now: u64) -> u32 {
        let Some(last) = self.last.replace(now) else {
            return 1;
        };
        let passed = i64::try_from(now.saturating_sub(last)).unwrap_or(i64::MAX);
        self.owed = (self.owed).saturating_add(passed.saturating_mul(self.rate.into()));
        let due = (self.owed.saturating_add(TICK / 8)).div_euclid(TICK).max(0);
        let most = i64::from(self.rate.div_ceil(self.refresh)) + 2;
        if due > most {
            self.owed = 0;
            return most as u32;
        }
        self.owed -= due * TICK;
        due as u32
    }

    /// The time up to `now` was not play: a save, for example.
    pub fn drop_until(&mut self, now: u64) {
        self.last = Some(now);
        self.owed = 0;
    }

    /// The next call starts again, whatever time it comes at.
    pub fn skip(&mut self) {
        (self.last, self.owed) = (None, 0);
    }
}
