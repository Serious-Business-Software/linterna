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

impl StatsSummary {
    /// `median 8.50 ms p99 12.00 ms max 20.00 ms`.
    pub fn describe(&self) -> String {
        let ms = |ns: u64| ns as f64 / 1e6;
        format!(
            "median {:.2} ms p99 {:.2} ms max {:.2} ms",
            ms(self.median_ns),
            ms(self.p99_ns),
            ms(self.max_ns)
        )
    }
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

/// The window title: alive count, frame time median and 99th percentile, last tick time and camera.
pub fn format_title(
    alive: usize,
    median_ns: u64,
    p99_ns: u64,
    tick_ms: f64,
    camera: &str,
) -> String {
    let ms = |ns: u64| ns as f64 / 1e6;
    format!(
        "Horde  {alive} alive  frame {:.1} / {:.1} ms  tick {tick_ms:.1} ms  {camera}",
        ms(median_ns),
        ms(p99_ns)
    )
}
