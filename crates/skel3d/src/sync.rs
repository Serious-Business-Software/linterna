//! Cycle phase synchronization and marker-based time warping for blended clips.

use crate::anim::{FiredEvent3d, Pose3dEval};
use crate::blend::{BlendSample3d, sample_weighted_clips};
use crate::data::{Clip3dId, SkeletonData3d};
use crate::timeline::{ClipData3d, Event3dId};
use fixed::Fx;
use game::StateHasher;
use serde::{Deserialize, Serialize};

/// Normalized cycle phase in Q0.32 (`0` = cycle start, `1 << 31` = half cycle, wraps at `2^32`).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct SyncPhase3d(pub u32);

impl SyncPhase3d {
    pub const ZERO: Self = Self(0);
    pub const HALF: Self = Self(1 << 31);

    pub fn from_fx(fraction: Fx) -> Self {
        Self((fraction.0.rem_euclid(Fx::ONE.0) as u32) << 16)
    }

    pub const fn to_fx(self) -> Fx {
        Fx((self.0 >> 16) as i32)
    }
}

/// Which active clips in a synchronized blend emit animation events.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncEventMode3d {
    /// Only the highest-weight active clip fires events (prevents double footsteps).
    #[default]
    Leader,
    /// Every active clip fires its events.
    All,
}

/// One active clip's time interval during a synchronized tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncClipStep3d {
    pub clip: Clip3dId,
    pub weight: Fx,
    pub prev_time_us: u64,
    pub next_time_us: u64,
    pub wraps: u32,
}

/// The result of advancing a [`SyncClock3d`] by one tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncStep3d {
    pub prev_phase: SyncPhase3d,
    pub next_phase: SyncPhase3d,
    pub effective_duration_us: u64,
    pub clips: Vec<SyncClipStep3d>,
}

/// Per-character cycle clock that keeps blended clips of different lengths in step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncClock3d {
    phase: SyncPhase3d,
    start_pending: bool,
}

impl Default for SyncClock3d {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncClock3d {
    pub const fn new() -> Self {
        Self {
            phase: SyncPhase3d::ZERO,
            start_pending: true,
        }
    }

    pub const fn at_phase(phase: SyncPhase3d) -> Self {
        Self {
            phase,
            start_pending: true,
        }
    }

    pub const fn phase(&self) -> SyncPhase3d {
        self.phase
    }

    pub fn set_phase(&mut self, phase: SyncPhase3d) {
        self.phase = phase;
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Weighted effective cycle duration in microseconds across active moving clips.
    pub fn effective_duration_us(rig: &SkeletonData3d, samples: &[BlendSample3d]) -> u64 {
        let (mut num, mut den) = (0u128, 0u128);
        for s in samples {
            if s.weight.0 <= 0 || s.speed.0 <= 0 {
                continue;
            }
            let Some(dur) = rig.clip(s.clip).map(|c| c.duration_us).filter(|&d| d > 0) else {
                continue;
            };
            let w = u128::from(s.weight.0 as u32);
            num += w * ((u128::from(dur) << 16) / u128::from(s.speed.0 as u32));
            den += w;
        }
        (num + den / 2).checked_div(den).unwrap_or(0) as u64
    }

    /// Maps a normalized phase to a clip timestamp, warping between `markers` when present.
    pub fn phase_to_time_us(clip: &ClipData3d, phase: SyncPhase3d, markers: &[Event3dId]) -> u64 {
        let dur = clip.duration_us;
        if dur == 0 {
            return 0;
        }
        if let Some(times) = marker_times(clip, markers) {
            let scaled = u64::from(phase.0) * (times.len() as u64);
            let seg = (scaled >> 32) as usize;
            let t0 = times[seg];
            let t1 = times.get(seg + 1).copied().unwrap_or(times[0] + dur);
            let off = ((u128::from(t1 - t0) * u128::from(scaled & 0xFFFF_FFFF)) >> 32) as u64;
            return (t0 + off) % dur;
        }
        ((u128::from(phase.0) * u128::from(dur)) >> 32) as u64
    }

    /// Advances the shared cycle phase by one tick and emits crossed animation events.
    #[allow(clippy::too_many_arguments)]
    pub fn advance(
        &mut self,
        rig: &SkeletonData3d,
        samples: &[BlendSample3d],
        markers: &[Event3dId],
        tick_rate: u32,
        event_mode: SyncEventMode3d,
        track: u8,
        out_events: &mut Vec<FiredEvent3d>,
    ) -> SyncStep3d {
        let eff_dur = Self::effective_duration_us(rig, samples);
        let delta: u128 = if eff_dur == 0 {
            0
        } else {
            let denom = u128::from(tick_rate.max(1)) * u128::from(eff_dur);
            ((1_000_000u128 << 32) + denom / 2) / denom
        };
        let prev_phase = self.phase;
        let next_phase = SyncPhase3d((u128::from(prev_phase.0) + delta) as u32);
        let start_ok = std::mem::replace(&mut self.start_pending, false);
        self.phase = next_phase;

        let leader = samples
            .iter()
            .enumerate()
            .max_by_key(|x| x.1.weight.0)
            .map(|x| x.0);
        let full_wraps = (delta >> 32) as u32;
        let mut clips = Vec::with_capacity(samples.len());
        for (i, s) in samples.iter().enumerate() {
            let Some(clip) = (s.weight.0 > 0).then(|| rig.clip(s.clip)).flatten() else {
                continue;
            };
            let prev_us = Self::phase_to_time_us(clip, prev_phase, markers);
            let next_us = Self::phase_to_time_us(clip, next_phase, markers);
            let wraps = if clip.duration_us == 0 || delta == 0 {
                0
            } else {
                full_wraps + u32::from(next_us < prev_us)
            };
            if event_mode == SyncEventMode3d::All || Some(i) == leader {
                fire_events(
                    clip, s.clip, track, start_ok, prev_us, next_us, wraps, out_events,
                );
            }
            clips.push(SyncClipStep3d {
                clip: s.clip,
                weight: s.weight,
                prev_time_us: prev_us,
                next_time_us: next_us,
                wraps,
            });
        }
        SyncStep3d {
            prev_phase,
            next_phase,
            effective_duration_us: eff_dur,
            clips,
        }
    }

    /// Samples and blends all active clips at the clock's current synchronized phase.
    pub fn sample_pose(
        &self,
        rig: &SkeletonData3d,
        samples: &[BlendSample3d],
        markers: &[Event3dId],
    ) -> Pose3dEval {
        let mut entries = Vec::with_capacity(samples.len());
        for s in samples {
            if let Some(clip) = rig.clip(s.clip) {
                entries.push((
                    s.clip,
                    Self::phase_to_time_us(clip, self.phase, markers),
                    s.weight,
                ));
            }
        }
        sample_weighted_clips(rig, &entries)
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(self.phase.0);
        h.write_u32(u32::from(self.start_pending));
    }
}

fn marker_times(clip: &ClipData3d, markers: &[Event3dId]) -> Option<Vec<u64>> {
    if markers.is_empty() || clip.duration_us == 0 {
        return None;
    }
    let dur = clip.duration_us;
    let mut times = Vec::with_capacity(markers.len());
    for &id in markers {
        let mut t = clip.events.iter().find(|e| e.event == id)?.time_us % dur;
        if let Some(&prev) = times.last() {
            while t <= prev {
                t += dur;
            }
        }
        times.push(t);
    }
    (times[times.len() - 1] - times[0] < dur).then_some(times)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_events(
    clip: &ClipData3d,
    id: Clip3dId,
    track: u8,
    start_ok: bool,
    prev_us: u64,
    next_us: u64,
    wraps: u32,
    out: &mut Vec<FiredEvent3d>,
) {
    let mut emit = |e: &crate::timeline::EventKey3d| {
        out.push(FiredEvent3d {
            event: e.event,
            track,
            clip: id,
            time_us: e.time_us,
        });
    };
    if start_ok {
        clip.events
            .iter()
            .filter(|e| e.time_us == prev_us)
            .for_each(&mut emit);
    }
    if wraps == 0 {
        clip.events
            .iter()
            .filter(|e| e.time_us > prev_us && e.time_us <= next_us)
            .for_each(&mut emit);
        return;
    }
    clip.events
        .iter()
        .filter(|e| e.time_us > prev_us && e.time_us <= clip.duration_us)
        .for_each(&mut emit);
    for _ in 1..wraps {
        clip.events.iter().for_each(&mut emit);
    }
    clip.events
        .iter()
        .filter(|e| e.time_us <= next_us)
        .for_each(&mut emit);
}
