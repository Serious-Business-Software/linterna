//! Tick-indexed playback for clips of atlas sprites.

use crate::SpriteId;
use crate::prelude::*;

/// How a clip advances after its last frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    Loop,
    Once,
    PingPong,
}

/// One frame of a clip: a sprite, which of its atlas frames to show, and for how many ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipFrame {
    pub sprite: SpriteId,
    pub frame: u16,
    pub ticks: u32,
}

/// A nonempty sequence of sprite frames, each with its own duration in ticks.
#[derive(Clone, Debug)]
pub struct Clip {
    frames: Vec<ClipFrame>,
    playback: Playback,
    /// The frame index of each step of one cycle: the frames in order, then for ping-pong back without repeating
    /// the end frames.
    steps: Vec<usize>,
    /// The tick at which each step ends, counted from the start of the cycle.
    ends: Vec<u64>,
}

impl Clip {
    /// Creates a clip of frame zero of each sprite, each shown for `ticks_per_frame`. Empty frame lists and zero
    /// ticks per frame return `None`.
    pub fn new(frames: Vec<SpriteId>, ticks_per_frame: u32, playback: Playback) -> Option<Self> {
        let frames = frames.into_iter().map(|sprite| ClipFrame {
            sprite,
            frame: 0,
            ticks: ticks_per_frame,
        });
        Self::from_frames(frames.collect(), playback)
    }

    /// Creates a clip whose frames may differ in duration. An empty list or a frame of zero ticks returns `None`.
    pub fn from_frames(frames: Vec<ClipFrame>, playback: Playback) -> Option<Self> {
        if frames.is_empty() || frames.iter().any(|f| f.ticks == 0) {
            return None;
        }
        let n = frames.len();
        let mut steps: Vec<usize> = (0..n).collect();
        if playback == Playback::PingPong {
            steps.extend((1..n.saturating_sub(1)).rev());
        }
        let mut end = 0;
        let ends = steps
            .iter()
            .map(|&i| {
                end += u64::from(frames[i].ticks);
                end
            })
            .collect();
        Some(Self {
            frames,
            playback,
            steps,
            ends,
        })
    }

    /// Creates a clip of `sprite`'s atlas frames, each given as `(frame, milliseconds)`, at `tick_rate` ticks per
    /// second; durations become ticks by [`millis_to_ticks`]. An empty list or a zero tick rate returns `None`.
    pub fn from_millis(
        sprite: SpriteId,
        frames: &[(u16, u32)],
        tick_rate: u32,
        playback: Playback,
    ) -> Option<Self> {
        if tick_rate == 0 {
            return None;
        }
        let millis: Vec<u32> = frames.iter().map(|&(_, ms)| ms).collect();
        let ticks = millis_to_ticks(&millis, tick_rate);
        let frames = frames
            .iter()
            .zip(ticks)
            .map(|(&(frame, _), ticks)| ClipFrame {
                sprite,
                frame,
                ticks,
            });
        Self::from_frames(frames.collect(), playback)
    }

    /// The clip's frames in order.
    pub fn frames(&self) -> &[ClipFrame] {
        &self.frames
    }

    /// Returns the sprite for the elapsed tick, starting at frame zero.
    /// A once clip holds its last frame after completion.
    pub fn frame_at(&self, ticks_since_start: u64) -> SpriteId {
        self.frames[self.frame_index(ticks_since_start)].sprite
    }

    /// Returns the sprite and which of its atlas frames to draw for the elapsed tick.
    pub fn sprite_frame_at(&self, ticks_since_start: u64) -> (SpriteId, u16) {
        let f = self.frames[self.frame_index(ticks_since_start)];
        (f.sprite, f.frame)
    }

    /// True for a once clip after every frame has had its full duration.
    pub fn finished(&self, ticks_since_start: u64) -> bool {
        self.playback == Playback::Once && ticks_since_start >= self.cycle()
    }

    /// Returns the new zero-based frame index if the two samples differ.
    /// Sample every tick to observe each change, including changes between
    /// positions that repeat the same sprite.
    pub fn frame_index_changed(&self, prev_ticks: u64, ticks: u64) -> Option<usize> {
        let index = self.frame_index(ticks);
        (self.frame_index(prev_ticks) != index).then_some(index)
    }

    fn cycle(&self) -> u64 {
        self.ends[self.ends.len() - 1]
    }

    fn frame_index(&self, ticks: u64) -> usize {
        if self.playback == Playback::Once && ticks >= self.cycle() {
            return self.frames.len() - 1;
        }
        let t = ticks % self.cycle();
        self.steps[self.ends.partition_point(|&end| end <= t)]
    }
}

/// Turns frame durations in milliseconds into ticks at `tick_rate` ticks per second. Each frame ends at its
/// running total of milliseconds rounded to the nearest tick (halves up), so rounding never drifts over a clip;
/// a frame that would get no ticks gets one, and the frames after it are measured from there.
pub fn millis_to_ticks(millis: &[u32], tick_rate: u32) -> Vec<u32> {
    let (mut total_ms, mut at) = (0u64, 0u64);
    millis
        .iter()
        .map(|&ms| {
            total_ms += u64::from(ms);
            let end = (total_ms * u64::from(tick_rate) + 500) / 1000;
            let ticks = end.saturating_sub(at).max(1);
            at += ticks;
            u32::try_from(ticks).unwrap_or(u32::MAX)
        })
        .collect()
}
