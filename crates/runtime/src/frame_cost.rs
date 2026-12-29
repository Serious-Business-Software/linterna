//! Measures what frames cost a device, for games that ask with [`Game::FRAME_COST`] and draw less where it is much.
//!
//! The runners keep a [`CostMeter`] beside the session and lend its answer to the drawing functions only.

use crate::rewind::Rewind;
use game::{FrameCost, Game};

/// The frames that are counted before there is an answer. Its middle one is where the average starts.
const FIRST: usize = 15;
/// How far the average moves towards each new time.
const SHARE: f64 = 1.0 / 16.0;
/// A time counts as at most this many times the average, so that one long frame changes little.
const MOST: f64 = 4.0;
/// An average below this many nanoseconds counts as this much for [`MOST`], so that it can always rise.
const LEAST_NS: f64 = 250_000.0;
/// Frames without a time from the graphics card before the last ones are forgotten.
const FORGET: u32 = 30;

/// A running average. A game that draws less as it rises has a steady loop with it, which it would not have with the
/// middle of the last frames: that one says nothing for a while and then everything at once.
#[derive(Default)]
struct Average {
    first: Vec<u64>,
    ns: Option<f64>,
}

impl Average {
    fn add(&mut self, ns: u64) {
        if let Some(average) = &mut self.ns {
            let most = average.max(LEAST_NS) * MOST;
            *average += ((ns as f64).min(most) - *average) * SHARE;
            return;
        }
        self.first.push(ns);
        if self.first.len() == FIRST {
            self.first.sort_unstable();
            self.ns = Some(self.first[FIRST / 2] as f64);
            self.first.clear();
        }
    }

    fn ns(&self) -> Option<u64> {
        self.ns.map(|ns| ns as u64)
    }
}

/// Smooths the times of the frames that a window shows.
#[derive(Default)]
pub struct CostMeter {
    frames: Average,
    gpu: Average,
    /// Since the last frame that was shown.
    interval_ns: u64,
    /// Frames shown since the graphics card last gave a time.
    without_gpu: u32,
    times: Vec<u64>,
    cost: Option<FrameCost>,
}

impl CostMeter {
    /// A meter when `G` asks for one. None for a replay, a speed test or a one-bit game, whose pictures must not depend
    /// on the device.
    pub fn for_game<G: Game>(replay: bool, speed_test: bool) -> Option<CostMeter> {
        let same_everywhere = replay || speed_test || G::ONE_BIT.is_some();
        (G::FRAME_COST && !same_everywhere).then(CostMeter::default)
    }

    /// Counts a frame, `elapsed_ns` after the one before it. The time of one that was not `shown` goes to the next.
    /// `gpu_times` adds what the graphics card has measured since it was last asked.
    pub fn frame(&mut self, elapsed_ns: u64, shown: bool, gpu_times: impl FnOnce(&mut Vec<u64>)) {
        self.interval_ns = self.interval_ns.saturating_add(elapsed_ns);
        if !shown {
            return;
        }
        self.frames.add(std::mem::take(&mut self.interval_ns));
        gpu_times(&mut self.times);
        self.without_gpu = if self.times.is_empty() {
            self.without_gpu.saturating_add(1)
        } else {
            0
        };
        if self.without_gpu >= FORGET {
            self.gpu = Average::default();
        }
        for ns in self.times.drain(..) {
            self.gpu.add(ns);
        }
        let frame = self.frames.ns();
        self.cost = frame.map(|ns| FrameCost::new(ns, self.gpu.ns()));
    }

    /// What a frame costs now, once enough were counted.
    pub fn cost(&self) -> Option<&FrameCost> {
        self.cost.as_ref()
    }

    /// The graphics card's time for a frame, for the debug overlay.
    pub fn gpu_ns(&self) -> Option<u64> {
        self.gpu.ns()
    }
}

/// What the drawing functions get of a runner's `meter`: nothing while the bar of `rewind` is open, since past ticks
/// must look the same whenever they are shown.
pub fn lent<'a, G: Game>(
    meter: &'a Option<CostMeter>,
    rewind: &Option<Rewind<G>>,
) -> Option<&'a FrameCost> {
    if rewind.as_ref().is_some_and(|r| r.is_scrubbing()) {
        return None;
    }
    meter.as_ref()?.cost()
}
