//! When the next frame is due. The event loop wakes for touches and timers too, so a wake never means a frame: the
//! runner asks here, and sleeps again when nothing is due. Pure: times are nanoseconds from any fixed start.

const SECOND: u64 = 1_000_000_000;
/// A frame this much before its time is taken, so that a wake just ahead of it is not wasted.
const EARLY_NS: u64 = 2_000_000;
/// How many frames' time to wait for the screen's link before drawing by the clock instead. On an iPhone 17 Pro the
/// link once went quiet in the middle of a scene, so the wait has to be too short to see.
const LOST_FRAMES: u64 = 3;

/// The wait for a link that pulses at `hz`.
fn lost_ns(hz: u32) -> u64 {
    LOST_FRAMES * SECOND / u64::from(hz.max(1))
}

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

/// What a phone's screen does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhoneScreen {
    /// The rate it shows now, where the system says.
    pub now_hz: Option<u32>,
    pub fastest_hz: u32,
    /// Whether there is a link to it.
    pub link: bool,
}

impl PhoneScreen {
    /// A screen with no link that says its rate now and its fastest, or says nothing and is taken to stop at 60.
    pub fn from_rates(rates: Option<(u32, u32)>) -> PhoneScreen {
        let (now_hz, fastest_hz) = rates.unzip();
        PhoneScreen {
            now_hz,
            fastest_hz: fastest_hz.unwrap_or(60),
            link: false,
        }
    }

    /// An iPhone's or iPad's screen, whose fastest rate an app gets only if it `may_pass_60`.
    pub fn apple(fastest_hz: u32, may_pass_60: bool) -> PhoneScreen {
        let hz = match may_pass_60 {
            true => fastest_hz.max(60),
            false => 60,
        };
        PhoneScreen {
            now_hz: Some(hz),
            fastest_hz: hz,
            link: true,
        }
    }
}

/// The least, the most and the preferred rate to ask a link for, to get `hz`. Apple's screens show the fast rates
/// from 80 up.
pub fn link_range(hz: u32) -> [f32; 3] {
    let hz = hz as f32;
    [if hz > 60.0 { 80.0f32.min(hz) } else { hz }, hz, hz]
}

/// How often the screen is asked: the system changes its rate by itself.
const SCREEN_EVERY_NS: u64 = SECOND;

/// The phone's screen, asked for once a second.
#[derive(Clone, Debug)]
pub struct ScreenWatch {
    screen: PhoneScreen,
    since_ns: u64,
}

impl ScreenWatch {
    pub fn new(screen: PhoneScreen) -> ScreenWatch {
        let since_ns = 0;
        ScreenWatch { screen, since_ns }
    }

    /// Has the next [`ScreenWatch::advance`] ask, for a window that may be on another screen now.
    pub fn look_again(&mut self) {
        self.since_ns = SCREEN_EVERY_NS;
    }

    pub fn screen(&self) -> PhoneScreen {
        self.screen
    }

    /// Counts a frame's time and gives the screen, asked for with `read` when a second has passed.
    pub fn advance(&mut self, elapsed_ns: u64, read: impl FnOnce() -> PhoneScreen) -> PhoneScreen {
        self.since_ns = self.since_ns.saturating_add(elapsed_ns);
        if self.since_ns >= SCREEN_EVERY_NS {
            self.since_ns = 0;
            self.screen = read();
        }
        self.screen
    }
}

/// What the platform was last told about how the window is drawn, so that it hears each change once and not every
/// frame: the rate on Android, and the [`Pace`] on iOS, whose link also starts and stops at the same rate.
#[derive(Clone, Copy, Debug)]
pub struct Told<T>(Option<T>);

impl<T> Default for Told<T> {
    fn default() -> Told<T> {
        Told(None)
    }
}

impl<T: Copy + PartialEq> Told<T> {
    /// Whether to tell the platform `what` now.
    pub fn tell(&mut self, what: T) -> bool {
        self.0.replace(what) != Some(what)
    }

    /// The next window has not been told anything.
    pub fn new_window(&mut self) {
        self.0 = None;
    }
}

#[derive(Clone, Debug, Default)]
pub struct Pacer {
    pace: Pace,
    /// The time the next frame is due by the clock.
    next_ns: u64,
    /// When the link's wait began: the end of the last frame, or when it was due until [`Pacer::drew`] says it ended.
    quiet_from_ns: u64,
    lost: bool,
    /// Whether a frame is due whatever the pace says.
    hurried: bool,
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
        (self.next_ns, self.quiet_from_ns) = (now_ns, now_ns);
        self.lost = false;
    }

    /// Whether to draw a frame now. `pulse` is whether the link pulsed since the last call.
    pub fn due(&mut self, now_ns: u64, pulse: bool) -> bool {
        let hurried = std::mem::take(&mut self.hurried);
        let paced = match self.pace {
            Pace::Screen => true,
            Pace::Clock(hz) => self.clock(now_ns, hz),
            Pace::Link(_) if pulse => {
                self.lost = false;
                true
            }
            Pace::Link(hz) if self.lost => self.clock(now_ns, hz),
            Pace::Link(hz) => {
                self.lost = now_ns >= self.quiet_from_ns.saturating_add(lost_ns(hz));
                if self.lost {
                    self.next_ns = now_ns;
                }
                self.lost && self.clock(now_ns, hz)
            }
        };
        let due = paced || hurried;
        if due {
            self.quiet_from_ns = now_ns;
        }
        due
    }

    /// Has the next frame drawn at once: the window changed, and what it shows no longer fits. The pace goes on after it.
    pub fn hurry(&mut self) {
        self.hurried = true;
    }

    /// The frame that was due ended at `now_ns`. The link is not heard while a frame is drawn, so a slow frame is no
    /// sign that it stopped, and its wait begins here.
    pub fn drew(&mut self, now_ns: u64) {
        self.quiet_from_ns = self.quiet_from_ns.max(now_ns);
        // A change the frame itself found is in it.
        self.hurried = false;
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
            _ if self.hurried => None,
            Pace::Screen => None,
            Pace::Link(hz) if !self.lost => Some(self.quiet_from_ns.saturating_add(lost_ns(hz))),
            Pace::Link(_) | Pace::Clock(_) => Some(self.next_ns),
        }
    }

    /// Whether the link stopped and the clock has taken over.
    pub fn lost_link(&self) -> bool {
        self.lost
    }
}
