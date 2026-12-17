//! Per-system profiler over recent ticks: nested scope median, 99th percentile and share of the
//! tick, available headlessly as [`ProfilerSummary`].

use crate::overlay::{draw_panel, ms};
use crate::stats::WINDOW;
use game::DrawList;
use game::profile::{ProfileClock, ScopeRecorder, TickProfile};
use std::cmp::Reverse;
use std::collections::{BTreeMap, VecDeque};
use web_time::Instant;

/// Ticks kept in the profiler's rolling window by default.
pub const DEFAULT_WINDOW: usize = WINDOW;
/// First draw id of the profiler panel, clear of `overlay::DRAW_ID` and `TIMES_DRAW_ID`.
pub const PROFILER_DRAW_ID: u32 = 0x7f10_0000;
/// Maximum scope rows shown in the on-screen profiler panel before truncating.
pub const MAX_PANEL_SCOPES: usize = 20;
/// Minimum rendered frames between on-screen profiler summary recomputations.
pub const SUMMARY_REFRESH_FRAMES: u32 = 10;
const MARGIN: i32 = 8;

/// Monotonic wall-clock source backed by `web_time::Instant` (desktop and wasm32).
pub struct MonotonicClock(Instant);

impl Default for MonotonicClock {
    fn default() -> MonotonicClock {
        MonotonicClock::new()
    }
}

impl MonotonicClock {
    pub fn new() -> MonotonicClock {
        MonotonicClock(Instant::now())
    }
}

impl ProfileClock for MonotonicClock {
    fn now_ns(&self) -> u64 {
        u64::try_from(self.0.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}

/// Statistics for one nested scope path over the profiler's window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeStats {
    pub name: &'static str,
    pub depth: u16,
    pub median_ns: u64,
    pub p99_ns: u64,
    pub max_ns: u64,
    /// Share of total tick wall time in tenths of a percent (`0..=1000`, so `125` is `12.5%`).
    pub share_per_mille: u16,
}

/// Headless summary of the slowest scopes over recent ticks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfilerSummary {
    pub ticks: usize,
    pub tick_median_ns: u64,
    pub tick_p99_ns: u64,
    pub scopes: Vec<ScopeStats>,
    pub dropped_scopes: u64,
}

impl ProfilerSummary {
    /// Header line followed by one indented line per scope (or a notice when none were recorded).
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.scopes.len().max(1) + 1);
        let dropped = if self.dropped_scopes > 0 {
            format!(", {} dropped", self.dropped_scopes)
        } else {
            String::new()
        };
        out.push(format!(
            "profiler: {} ticks, median {} ms, p99 {} ms{dropped}",
            self.ticks,
            ms(self.tick_median_ns),
            ms(self.tick_p99_ns),
        ));
        if self.scopes.is_empty() {
            out.push("no profile scopes recorded".to_string());
            return out;
        }
        for s in &self.scopes {
            let indent = "  ".repeat(usize::from(s.depth));
            out.push(format!(
                "{indent}{}: {} ms, p99 {} ms ({}.{}%)",
                s.name,
                ms(s.median_ns),
                ms(s.p99_ns),
                s.share_per_mille / 10,
                s.share_per_mille % 10,
            ));
        }
        out
    }

    /// All summary lines joined on one line by `; `.
    pub fn describe(&self) -> String {
        self.lines().join("; ")
    }

    /// Appends the profiler panel to `out` in screen space at the top-left corner, capping the
    /// displayed scope rows to [`MAX_PANEL_SCOPES`].
    pub fn draw(&self, out: &mut DrawList) {
        let mut lines = self.lines();
        if self.scopes.len() > MAX_PANEL_SCOPES {
            let hidden = self.scopes.len() - MAX_PANEL_SCOPES;
            lines.truncate(1 + MAX_PANEL_SCOPES);
            lines.push(format!("... (+{hidden} more)"));
        }
        draw_panel(out, &lines, MARGIN, MARGIN, PROFILER_DRAW_ID);
    }
}

/// One tick's recorded wall time and out-of-band scope samples.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedTick {
    pub tick: u32,
    pub total_ns: u64,
    pub profile: TickProfile,
}

/// Rolling ring buffer of recorded tick profiles for the profiler panel and trace export.
pub struct Profiler {
    window: usize,
    ticks: VecDeque<RecordedTick>,
    spare: Option<TickProfile>,
    revision: u64,
    cached_summary: Option<(u64, ProfilerSummary)>,
    summary_frames: u32,
}

impl Default for Profiler {
    fn default() -> Profiler {
        Profiler::with_window(DEFAULT_WINDOW)
    }
}

impl Profiler {
    pub fn new() -> Profiler {
        Profiler::default()
    }

    /// A profiler retaining the most recent `window` ticks (at least 1).
    pub fn with_window(window: usize) -> Profiler {
        Profiler {
            window: window.max(1),
            ticks: VecDeque::new(),
            spare: None,
            revision: 0,
            cached_summary: None,
            summary_frames: 0,
        }
    }

    pub fn record_tick(&mut self, tick: u32, total_ns: u64, profile: TickProfile) {
        if self.ticks.len() == self.window {
            self.ticks.pop_front();
        }
        self.ticks.push_back(RecordedTick {
            tick,
            total_ns,
            profile,
        });
        self.revision = self.revision.wrapping_add(1);
    }

    /// Records the scopes currently held in `recorder` and swaps the evicted tick's `Vec` buffer
    /// back into `recorder` so steady-state profiling performs zero per-tick heap allocations.
    pub fn record_from(&mut self, tick: u32, total_ns: u64, recorder: &mut ScopeRecorder) {
        let recycle = if self.ticks.len() == self.window {
            self.ticks
                .pop_front()
                .map(|old| old.profile)
                .unwrap_or_default()
        } else {
            self.spare.take().unwrap_or_default()
        };
        let profile = recorder.take_profile_with(recycle);
        self.ticks.push_back(RecordedTick {
            tick,
            total_ns,
            profile,
        });
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn clear(&mut self) {
        if self.spare.is_none()
            && let Some(mut old) = self.ticks.pop_front().map(|r| r.profile)
        {
            old.scopes.clear();
            old.dropped = 0;
            self.spare = Some(old);
        }
        self.ticks.clear();
        self.revision = self.revision.wrapping_add(1);
        self.cached_summary = None;
        self.summary_frames = 0;
    }

    /// Discards any cached on-screen summary so the next [`Profiler::cached_summary`] call
    /// recomputes immediately (for example after hiding and reopening the profiler overlay view).
    pub fn invalidate_cache(&mut self) {
        self.cached_summary = None;
        self.summary_frames = 0;
    }

    /// Returns a cached [`ProfilerSummary`] for on-screen rendering, recomputing at most once
    /// every [`SUMMARY_REFRESH_FRAMES`] calls (or immediately when transitioning from empty to
    /// recorded ticks) and skipping recomputation when no new ticks arrived.
    pub fn cached_summary(&mut self) -> &ProfilerSummary {
        let recompute = match &self.cached_summary {
            None => true,
            Some((rev, summary)) => {
                if summary.ticks == 0 && !self.ticks.is_empty() {
                    true
                } else {
                    self.summary_frames = self.summary_frames.saturating_add(1);
                    self.summary_frames >= SUMMARY_REFRESH_FRAMES && *rev != self.revision
                }
            }
        };
        if recompute {
            let summary = self.summary();
            self.cached_summary = Some((self.revision, summary));
            self.summary_frames = 0;
        }
        &self
            .cached_summary
            .as_ref()
            .expect("cached summary populated")
            .1
    }

    pub fn recorded_ticks(&self) -> usize {
        self.ticks.len()
    }

    /// Iterates over up to the last `max` recorded ticks, oldest first.
    pub fn recent_ticks(&self, max: usize) -> std::collections::vec_deque::Iter<'_, RecordedTick> {
        self.ticks.range(self.ticks.len().saturating_sub(max)..)
    }

    /// Computes nested median, p99, max and tick share across the recorded window.
    pub fn summary(&self) -> ProfilerSummary {
        let n = self.ticks.len();
        if n == 0 {
            return ProfilerSummary::default();
        }
        let mut tick_times: Vec<u64> = Vec::with_capacity(n);
        let (mut total_tick_ns, mut dropped_scopes) = (0u128, 0u64);
        let mut roots: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut nodes: Vec<ScopeNode> = Vec::new();
        for (tick_idx, rec) in self.ticks.iter().enumerate() {
            tick_times.push(rec.total_ns);
            total_tick_ns = total_tick_ns.saturating_add(u128::from(rec.total_ns));
            dropped_scopes = dropped_scopes.saturating_add(u64::from(rec.profile.dropped));
            let mut sample_nodes: Vec<usize> = Vec::with_capacity(rec.profile.scopes.len());
            for sample in &rec.profile.scopes {
                let parent = sample
                    .parent
                    .and_then(|p| sample_nodes.get(usize::from(p)).copied());
                let id = intern_node(&mut roots, &mut nodes, parent, sample.name, n);
                sample_nodes.push(id);
                let node = &mut nodes[id];
                node.per_tick[tick_idx] =
                    node.per_tick[tick_idx].saturating_add(sample.duration_ns);
                node.total_ns = node.total_ns.saturating_add(u128::from(sample.duration_ns));
            }
        }
        let denom = if total_tick_ns > 0 {
            total_tick_ns
        } else {
            roots
                .values()
                .fold(0u128, |acc, &id| acc.saturating_add(nodes[id].total_ns))
        };
        let (tick_median_ns, tick_p99_ns, _) = percentiles(&mut tick_times);
        let metrics: Vec<(u64, u64, u64, u16)> = nodes
            .iter_mut()
            .map(|node| {
                let (med, p99, max) = percentiles(&mut node.per_tick);
                (med, p99, max, share_per_mille(node.total_ns, denom))
            })
            .collect();
        let mut scopes = Vec::with_capacity(nodes.len());
        let root_ids: Vec<usize> = roots.values().copied().collect();
        emit_sorted(&root_ids, &nodes, &metrics, &mut scopes);
        ProfilerSummary {
            ticks: n,
            tick_median_ns,
            tick_p99_ns,
            scopes,
            dropped_scopes,
        }
    }
}

struct ScopeNode {
    name: &'static str,
    depth: u16,
    children: BTreeMap<&'static str, usize>,
    per_tick: Vec<u64>,
    total_ns: u128,
}

fn intern_node(
    roots: &mut BTreeMap<&'static str, usize>,
    nodes: &mut Vec<ScopeNode>,
    parent: Option<usize>,
    name: &'static str,
    ticks: usize,
) -> usize {
    let existing = match parent {
        None => roots.get(name).copied(),
        Some(pid) => nodes[pid].children.get(name).copied(),
    };
    if let Some(id) = existing {
        return id;
    }
    let depth = parent.map_or(0, |pid| nodes[pid].depth.saturating_add(1));
    let id = nodes.len();
    nodes.push(ScopeNode {
        name,
        depth,
        children: BTreeMap::new(),
        per_tick: vec![0; ticks],
        total_ns: 0,
    });
    match parent {
        None => roots.insert(name, id),
        Some(pid) => nodes[pid].children.insert(name, id),
    };
    id
}

fn percentiles(values: &mut [u64]) -> (u64, u64, u64) {
    values.sort_unstable();
    let n = values.len();
    if n == 0 {
        return (0, 0, 0);
    }
    let rank = |pct: usize| values[(n * pct).div_ceil(100).max(1) - 1];
    (rank(50), rank(99), values[n - 1])
}

fn share_per_mille(part: u128, total: u128) -> u16 {
    if total == 0 {
        return 0;
    }
    (part.saturating_mul(1000).saturating_add(total / 2) / total).min(1000) as u16
}

fn emit_sorted(
    ids: &[usize],
    nodes: &[ScopeNode],
    metrics: &[(u64, u64, u64, u16)],
    out: &mut Vec<ScopeStats>,
) {
    let mut order = ids.to_vec();
    order.sort_by_key(|&id| {
        let (med, p99, _, _) = metrics[id];
        (Reverse((med, p99, nodes[id].total_ns)), nodes[id].name)
    });
    for id in order {
        let (median_ns, p99_ns, max_ns, share_per_mille) = metrics[id];
        out.push(ScopeStats {
            name: nodes[id].name,
            depth: nodes[id].depth,
            median_ns,
            p99_ns,
            max_ns,
            share_per_mille,
        });
        let children: Vec<usize> = nodes[id].children.values().copied().collect();
        emit_sorted(&children, nodes, metrics, out);
    }
}
