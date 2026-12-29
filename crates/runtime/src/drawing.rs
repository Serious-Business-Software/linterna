//! How a device's heat and power saving limit what is drawn: the level of 3D detail and the frames a second. Every
//! number that measuring a phone could change is here or in the renderer's table of levels.

use crate::power::{Heat, PowerState};
use game::drawing::{Drawing, FrameRate};
use game::render::Detail;

const SECOND: u64 = 1_000_000_000;
/// The least time between two steps down while the device is hot.
const STEP_DOWN_NS: u64 = 15 * SECOND;
/// How long a device must be under hot before a step up, at first and at most.
const STEP_UP_NS: u64 = 60 * SECOND;
const LONGEST_STEP_UP_NS: u64 = 8 * 60 * SECOND;
/// Getting hot this soon after a step up means the step was too much, and doubles the wait for the next one.
const TOO_SOON_NS: u64 = 5 * 60 * SECOND;
/// This long after a step up without heat, the wait is back to the first one.
const SETTLED_NS: u64 = 10 * 60 * SECOND;
/// The lowest level a hot device goes to; a critical one goes to `Low`.
const HOT_DETAIL: Detail = Detail::Medium;
/// The best level while the player has power saving on.
const SAVING_DETAIL: Detail = Detail::High;
const STANDARD_HZ: u32 = 60;
const CRITICAL_HZ: u32 = 30;
const FASTEST_HZ: u32 = 120;

/// The most frames a second, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum RateLimit {
    Fastest,
    Standard,
    Critical,
}

/// Lowers what is drawn at once when the device needs it and raises it slowly, so that it does not swing.
#[derive(Clone, Debug)]
pub struct Governor {
    detail: Detail,
    rate: RateLimit,
    saving: bool,
    /// How long the device has been under hot since it was last hot or last stepped up.
    calm_ns: u64,
    since_down_ns: u64,
    since_up_ns: u64,
    wait_ns: u64,
}

impl Default for Governor {
    fn default() -> Governor {
        Governor {
            detail: Detail::Full,
            rate: RateLimit::Fastest,
            saving: false,
            calm_ns: 0,
            since_down_ns: u64::MAX,
            since_up_ns: u64::MAX,
            wait_ns: STEP_UP_NS,
        }
    }
}

impl Governor {
    /// Counts `elapsed_ns` that ended with the device in `state`. Time in the background counts the same way.
    pub fn advance(&mut self, state: PowerState, elapsed_ns: u64) {
        self.saving = state.saving;
        self.since_down_ns = self.since_down_ns.saturating_add(elapsed_ns);
        self.since_up_ns = self.since_up_ns.saturating_add(elapsed_ns);
        if state.heat < Heat::Hot {
            self.cool(elapsed_ns);
            return;
        }
        if self.since_up_ns < TOO_SOON_NS {
            self.wait_ns = (self.wait_ns * 2).min(LONGEST_STEP_UP_NS);
        }
        // The next step up is a new one to judge.
        self.since_up_ns = u64::MAX;
        self.calm_ns = 0;
        self.rate = self.rate.max(RateLimit::Standard);
        if state.heat == Heat::Critical {
            self.detail = Detail::Low;
            self.rate = RateLimit::Critical;
            self.since_down_ns = 0;
        } else if self.detail < HOT_DETAIL && self.since_down_ns >= STEP_DOWN_NS {
            self.detail = Detail::ALL[self.detail as usize + 1];
            self.since_down_ns = 0;
        }
    }

    fn cool(&mut self, elapsed_ns: u64) {
        self.calm_ns = self.calm_ns.saturating_add(elapsed_ns);
        while self.calm_ns >= self.wait_ns && !self.is_best() {
            self.calm_ns -= self.wait_ns;
            self.since_up_ns = self.calm_ns;
            self.detail = Detail::ALL[(self.detail as usize).saturating_sub(1)];
            self.rate = match self.rate {
                RateLimit::Critical => RateLimit::Standard,
                _ => RateLimit::Fastest,
            };
        }
        if self.is_best() && self.since_up_ns >= SETTLED_NS {
            self.wait_ns = STEP_UP_NS;
        }
    }

    fn is_best(&self) -> bool {
        self.detail == Detail::Full && self.rate == RateLimit::Fastest
    }

    /// The best level the device should draw now.
    pub fn detail(&self) -> Detail {
        match self.saving {
            true => self.detail.max(SAVING_DETAIL),
            false => self.detail,
        }
    }

    /// Frames a second for a game that asks for `rate`, on a screen that shows `fastest_hz`.
    pub fn hz(&self, rate: FrameRate, fastest_hz: u32) -> u32 {
        let asked = match rate {
            FrameRate::Fastest if !self.saving => fastest_hz.clamp(STANDARD_HZ, FASTEST_HZ),
            _ => STANDARD_HZ,
        };
        match self.rate {
            RateLimit::Fastest => asked,
            RateLimit::Standard => asked.min(STANDARD_HZ),
            RateLimit::Critical => CRITICAL_HZ,
        }
    }
}

/// What `LINTERNA_DETAIL` (a [`Detail::name`]) and `LINTERNA_FRAME_RATE` (a number) fix, for measuring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Forced {
    pub detail: Option<Detail>,
    pub hz: Option<u32>,
}

impl Forced {
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Forced {
        Forced {
            detail: get("LINTERNA_DETAIL").and_then(|name| Detail::named(&name)),
            hz: get("LINTERNA_FRAME_RATE")
                .and_then(|n| n.parse().ok())
                .filter(|hz| (1..=240).contains(hz)),
        }
    }

    /// The level to draw for a game that asks for `drawing`.
    pub fn detail(&self, drawing: Drawing, governor: &Governor) -> Detail {
        self.detail
            .unwrap_or_else(|| drawing.detail.level(governor.detail()))
    }

    /// The frames a second to draw for a game that asks for `drawing`.
    pub fn hz(&self, drawing: Drawing, governor: &Governor, fastest_hz: u32) -> u32 {
        self.hz
            .unwrap_or_else(|| governor.hz(drawing.frame_rate, fastest_hz))
    }
}

pub use render::SHAPES_3D;

/// How much of ground that can be dug this build shows for `G`: a game with [`game::Game::ONE_BIT`] has no 3D anywhere.
pub fn shapes_3d<G: game::Game>() -> game::d3::Shapes3d {
    match G::ONE_BIT {
        None => render::SHAPES_3D,
        Some(_) => game::d3::Shapes3d::Missing,
    }
}
