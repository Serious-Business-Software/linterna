//! Frame time statistics over a rolling window.

use std::collections::VecDeque;

/// Frames kept in the window.
pub const WINDOW: usize = 600;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatsSummary {
    pub median_ns: u64,
    pub p99_ns: u64,
    pub max_ns: u64,
    pub count: usize,
}

#[derive(Default)]
pub struct FrameStats {
    frames: VecDeque<u64>,
}

impl FrameStats {
    pub fn record(&mut self, frame_ns: u64) {
        if self.frames.len() == WINDOW {
            self.frames.pop_front();
        }
        self.frames.push_back(frame_ns);
    }

    /// Nearest-rank percentiles over the recorded frames; all zero when empty.
    pub fn summary(&self) -> StatsSummary {
        let mut sorted: Vec<u64> = self.frames.iter().copied().collect();
        sorted.sort_unstable();
        let n = sorted.len();
        let rank = |percent: usize| match n {
            0 => 0,
            _ => sorted[(n * percent).div_ceil(100).max(1) - 1],
        };
        StatsSummary {
            median_ns: rank(50),
            p99_ns: rank(99),
            max_ns: sorted.last().copied().unwrap_or(0),
            count: n,
        }
    }
}
