//! The animation state (rules 12, 13): entries on tracks, each playhead in closed form from integer ticks.
//! Nothing is accumulated, so nothing drifts.

use crate::ids::AnimId;
use fixed::Fx;

/// Tracks apply in index order; at most this many.
pub const MAX_TRACKS: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Blend {
    #[default]
    Replace,
    Add,
}

/// How an entry plays. The default plays once at authored speed and full weight, with no mix and no delay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackPlay {
    pub looping: bool,
    pub speed: Fx,
    pub weight: Fx,
    pub blend: Blend,
    pub mix_ticks: u32,
    pub delay: u32,
}

impl Default for TrackPlay {
    fn default() -> TrackPlay {
        TrackPlay {
            looping: false,
            speed: Fx::ONE,
            weight: Fx::ONE,
            blend: Blend::Replace,
            mix_ticks: 0,
            delay: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub animation: AnimId,
    pub start: u32,
    pub speed: Fx,
    pub looping: bool,
    pub weight: Fx,
    pub blend: Blend,
    pub mix_ticks: u32,
    pub delay: u32,
    pub queued_at: u32,
    pub start_events_owed: bool,
}

impl Entry {
    /// An entry queued or set at `now`; a negative speed becomes 0 and the weight is clamped to 0..=1.
    pub fn new(animation: AnimId, play: TrackPlay, now: u32) -> Entry {
        Entry {
            animation,
            start: now,
            speed: Fx(play.speed.raw().max(0)),
            looping: play.looping,
            weight: Fx(play.weight.raw().clamp(0, Fx::ONE.raw())),
            blend: play.blend,
            mix_ticks: play.mix_ticks,
            delay: play.delay,
            queued_at: now,
            start_events_owed: true,
        }
    }

    /// `floor((n - start) * 1_000_000 * speed_raw / (65536 * tick_rate))`, in `i128` from the tick count (rule 12).
    pub fn elapsed_us(&self, n: u32, tick_rate: u32) -> u64 {
        let ticks = i128::from(n.saturating_sub(self.start));
        let v = ticks * 1_000_000 * i128::from(self.speed.raw().max(0));
        let v = v / (65536 * i128::from(tick_rate.max(1)));
        v.min(i128::from(u64::MAX)) as u64
    }

    /// The animation time at tick `n`: wrapped when looping (0 for a duration of 0), held at the end otherwise.
    pub fn time_us(&self, n: u32, duration_us: u32, tick_rate: u32) -> u32 {
        let e = self.elapsed_us(n, tick_rate);
        match (self.looping, u64::from(duration_us)) {
            (true, 0) => 0,
            (true, d) => (e % d) as u32,
            (false, d) => e.min(d) as u32,
        }
    }

    /// The first tick whose elapsed time reaches the duration, for a non-looping entry with a speed above 0; `None`
    /// when it never completes (or would after tick `u32::MAX`).
    pub fn end_tick(&self, duration_us: u32, tick_rate: u32) -> Option<u32> {
        let speed = i128::from(self.speed.raw());
        if self.looping || speed <= 0 {
            return None;
        }
        let need = i128::from(duration_us) * 65536 * i128::from(tick_rate.max(1));
        let per_tick = 1_000_000 * speed;
        let ticks = (need + per_tick - 1) / per_tick;
        u32::try_from(i128::from(self.start) + ticks).ok()
    }
}
