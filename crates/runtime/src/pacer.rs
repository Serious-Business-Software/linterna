//! When the next frame is due. The event loop wakes for touches and timers too, so a wake never means a frame: the
//! runner asks here, and sleeps again when nothing is due. Pure: times are nanoseconds from any fixed start.

const SECOND: u64 = 1_000_000_000;
/// A frame this much before its time is taken, so that a wake just ahead of it is not wasted.
const EARLY_NS: u64 = 2_000_000;
/// How long to wait for the screen's link before drawing by the clock instead.
const LOST_NS: u64 = 250_000_000;

/// What sets the time between two frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pace {
    /// The screen: every frame is due, and showing it waits for the screen.
    #[default]
    Screen,
    /// The clock, at this many frames a second, on a screen that is faster.
    Clock(u32),
    /// A link to the screen that pulses at this many frames a second.
    Link(u32),
}

/// How to draw `hz` frames a second on a screen that shows `screen_hz` when left alone, where the system says.
/// `link` is whether the platform has a link to the screen.
pub fn pace(hz: u32, screen_hz: Option<u32>, link: bool) -> Pace {
    // Asking for the fast rates is the link's work, so a fast screen with a link always uses it.
    let fast = screen_hz.is_some_and(|screen| screen > 60);
    match screen_hz {
        Some(screen) if hz >= screen && !(link && fast) => Pace::Screen,
        _ if link => Pace::Link(hz),
        _ => Pace::Clock(hz),
    }
}

#[derive(Clone, Debug, Default)]
pub struct Pacer {
    pace: Pace,
    /// The time the next frame is due by the clock.
    next_ns: u64,
    /// When the last frame was due.
    last_ns: u64,
    lost: bool,
}

impl Pacer {
    /// Changes the pace from `now_ns` on. The same pace again changes nothing.
    pub fn set(&mut self, pace: Pace, now_ns: u64) {
        if pace != self.pace {
            self.pace = pace;
            self.restart(now_ns);
        }
    }

    pub fn pace(&self) -> Pace {
        self.pace
    }

    /// Starts afresh, as when the app comes back to the screen: a frame is due now, and none is owed.
    pub fn restart(&mut self, now_ns: u64) {
        (self.next_ns, self.last_ns) = (now_ns, now_ns);
        self.lost = false;
    }

    /// Whether to draw a frame now. `pulse` is whether the link pulsed since the last call.
    pub fn due(&mut self, now_ns: u64, pulse: bool) -> bool {
        let due = match self.pace {
            Pace::Screen => true,
            Pace::Clock(hz) => self.clock(now_ns, hz),
            Pace::Link(_) if pulse => {
                self.lost = false;
                true
            }
            Pace::Link(hz) if self.lost => self.clock(now_ns, hz),
            Pace::Link(hz) => {
                self.lost = now_ns >= self.last_ns.saturating_add(LOST_NS);
                if self.lost {
                    self.next_ns = now_ns;
                }
                self.lost && self.clock(now_ns, hz)
            }
        };
        if due {
            self.last_ns = now_ns;
        }
        due
    }

    /// Frames are due on a fixed grid, so small delays do not add up. The next one is always ahead: frames missed in
    /// a stall are not made up for.
    fn clock(&mut self, now_ns: u64, hz: u32) -> bool {
        if now_ns.saturating_add(EARLY_NS) < self.next_ns {
            return false;
        }
        let period = SECOND / u64::from(hz.max(1));
        self.next_ns += period;
        let soonest = now_ns + EARLY_NS;
        if self.next_ns <= soonest {
            self.next_ns += (soonest - self.next_ns) / period * period + period;
        }
        true
    }

    /// The time to sleep until when nothing else happens; `None` to look again at once.
    pub fn sleep_until(&self) -> Option<u64> {
        match self.pace {
            Pace::Screen => None,
            Pace::Link(_) if !self.lost => Some(self.last_ns.saturating_add(LOST_NS)),
            Pace::Link(_) | Pace::Clock(_) => Some(self.next_ns),
        }
    }

    /// Whether the link stopped and the clock has taken over.
    pub fn lost_link(&self) -> bool {
        self.lost
    }
}
