//! The animation state (rules 12, 13): entries on tracks, each playhead in closed form from integer ticks, and how
//! `set`, `queue`, `clear` and `update` move entries. Nothing is accumulated, so nothing drifts, and every start,
//! end and mix boundary is a function of entries' own ticks.

use crate::data::SkeletonData;
use crate::ids::AnimId;
use fixed::Fx;
use std::collections::VecDeque;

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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub current: Option<Entry>,
    pub previous: Option<Entry>,
    pub queue: VecDeque<Entry>,
    pub mix_start: u32,
    pub mix_ticks: u32,
}

impl Track {
    /// Makes `entry` current at tick `at`, as `set` does (rule 13): the old current entry mixes out when the new
    /// one has a mix; without one it is dropped, and so is any older entry still mixing out (a cut). A `previous`
    /// whose mix has ended is dropped first.
    fn start(&mut self, mut entry: Entry, at: u32) {
        let mixing = entry.mix_ticks > 0;
        if !mixing || at >= self.mix_start.saturating_add(self.mix_ticks) {
            self.previous = None;
        }
        entry.start = at;
        if let Some(old) = self.current.take().filter(|_| mixing) {
            self.previous = Some(old);
        }
        if mixing && self.previous.is_some() {
            self.mix_start = at;
            self.mix_ticks = entry.mix_ticks;
        }
        self.current = Some(entry);
    }

    /// The tick the first queued entry starts (rule 13), or `None` when it never does.
    fn promotion(&self, data: &SkeletonData, tick_rate: u32) -> Option<u32> {
        let next = self.queue.front()?;
        let rule = match &self.current {
            None => next.queued_at.saturating_add(next.delay),
            Some(c) if c.looping => c.start.saturating_add(next.delay),
            Some(c) => {
                let duration = data.animations.get(c.animation.index())?.duration_us;
                c.end_tick(duration, tick_rate)?.saturating_add(next.delay)
            }
        };
        Some(rule.max(next.queued_at))
    }
}

/// The tracks and the tick of the last `update`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnimState {
    pub now: u32,
    pub tracks: Vec<Track>,
}

impl AnimState {
    fn track(&mut self, track: usize) -> &mut Track {
        if self.tracks.len() <= track {
            self.tracks.resize_with(track + 1, Track::default);
        }
        &mut self.tracks[track]
    }

    /// Clears the track's queue and starts `entry` now.
    pub fn set(&mut self, track: usize, entry: Entry) {
        let now = self.now;
        let t = self.track(track);
        t.queue.clear();
        t.start(entry, now);
    }

    /// Appends `entry`; if it is first and its promotion tick is now, it starts at once, owing its start events.
    pub fn queue(&mut self, track: usize, entry: Entry, data: &SkeletonData, tick_rate: u32) {
        let now = self.now;
        let t = self.track(track);
        t.queue.push_back(entry);
        if t.queue.len() == 1 && t.promotion(data, tick_rate) == Some(now) {
            let entry = t.queue.pop_front().expect("one entry");
            t.start(entry, now);
        }
    }

    /// Mixes the current entry out to nothing over `mix_ticks` and empties the queue. For 0 it drops the current
    /// entry and any older one still mixing out at once.
    pub fn clear(&mut self, track: usize, mix_ticks: u32) {
        let now = self.now;
        let t = self.track(track);
        t.queue.clear();
        if mix_ticks == 0 {
            t.previous = None;
        }
        if let Some(old) = t.current.take().filter(|_| mix_ticks > 0) {
            t.previous = Some(old);
            t.mix_start = now;
            t.mix_ticks = mix_ticks;
        }
    }

    /// Moves to tick `n`: starts every queued entry whose promotion tick has come, each at its own tick, and drops
    /// a `previous` whose mix has ended. Returns the ticks each entry owned events for on the way (rule 16).
    pub fn update(&mut self, n: u32, data: &SkeletonData, tick_rate: u32) -> Vec<Span> {
        let mut spans = Vec::new();
        // Every tick through `now` has had its events; at `u32::MAX` only owed start ticks remain.
        let spent = self.now == u32::MAX;
        let from = self.now.saturating_add(1);
        for (track, t) in self.tracks.iter_mut().enumerate() {
            let mut close = |open: Option<Open>, to: u32| {
                if let Some((entry, from, order)) = open.filter(|o| o.1 <= to) {
                    spans.push(Span {
                        track,
                        order,
                        entry,
                        from,
                        to,
                    });
                }
            };
            let mut previous = t.previous.as_mut().and_then(|e| opened(e, from, 0, spent));
            let mut current = t.current.as_mut().and_then(|e| opened(e, from, 1, spent));
            let mut half = half_end(t);
            let mut order = 2;
            while let Some(at) = t.promotion(data, tick_rate).filter(|at| *at <= n) {
                let mut entry = t.queue.pop_front().expect("a queued entry");
                entry.start_events_owed = false;
                let mixing = entry.mix_ticks > 0;
                t.start(entry, at);
                match (current.take(), mixing) {
                    (Some(old), true) => {
                        close(previous.take(), at.min(half));
                        previous = Some(old);
                    }
                    (Some(old), false) => {
                        close(previous.take(), at.min(half));
                        close(Some(old), at);
                    }
                    (None, true) => {
                        let old = previous.take();
                        close(old.clone(), at.min(half));
                        let kept = old.filter(|_| t.previous.is_some() && at < u32::MAX);
                        previous = kept.map(|(e, _, o)| (e, at.saturating_add(1), o));
                    }
                    (None, false) => close(previous.take(), at.min(half)),
                }
                half = half_end(t);
                current = t.current.clone().map(|e| (e, at, order));
                order += 1;
            }
            close(previous, n.min(half));
            close(current, n);
            if n >= t.mix_start.saturating_add(t.mix_ticks) {
                t.previous = None;
            }
        }
        self.now = self.now.max(n);
        spans
    }
}

/// An entry, the first tick it owns in this update and the order it became current on its track.
type Open = (Entry, u32, usize);

/// The ticks an entry owned events for during one `update` (rule 16): `from..=to`, and the order it became current
/// on its track in that update, which sorts entries that started on one tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub track: usize,
    pub order: usize,
    pub entry: Entry,
    pub from: u32,
    pub to: u32,
}

/// An entry's span opens at `from`, or at its start when it still owes its start tick's events (then cleared);
/// with every tick `spent`, only an owed one opens.
fn opened(entry: &mut Entry, from: u32, order: usize, spent: bool) -> Option<Open> {
    let owed = std::mem::take(&mut entry.start_events_owed);
    match (owed, spent) {
        (true, _) => Some((entry.clone(), entry.start, order)),
        (false, false) => Some((entry.clone(), from, order)),
        (false, true) => None,
    }
}

/// The last tick a mixing-out entry owns events: while `r < 1/2`, so before `mix_start + ceil(mix_ticks / 2)`.
fn half_end(t: &Track) -> u32 {
    let h = t.mix_ticks.div_ceil(2);
    t.mix_start.saturating_add(h).saturating_sub(1)
}
