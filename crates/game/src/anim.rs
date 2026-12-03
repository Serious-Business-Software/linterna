//! Tick-indexed playback for clips of atlas sprites.

use crate::SpriteId;

/// How a clip advances after its last frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    Loop,
    Once,
    PingPong,
}

/// A nonempty sequence of sprites with a uniform duration per frame.
#[derive(Clone, Debug)]
pub struct Clip {
    frames: Vec<SpriteId>,
    ticks_per_frame: u32,
    playback: Playback,
}

impl Clip {
    /// Creates a clip. Empty frame lists and zero ticks per frame return `None`.
    pub fn new(frames: Vec<SpriteId>, ticks_per_frame: u32, playback: Playback) -> Option<Self> {
        if frames.is_empty() || ticks_per_frame == 0 {
            return None;
        }
        Some(Self {
            frames,
            ticks_per_frame,
            playback,
        })
    }

    /// Returns the sprite for the elapsed tick, starting at frame zero.
    /// A once clip holds its last frame after completion.
    pub fn frame_at(&self, ticks_since_start: u64) -> SpriteId {
        self.frames[self.frame_index(ticks_since_start)]
    }

    /// True for a once clip after every frame has had its full duration.
    pub fn finished(&self, ticks_since_start: u64) -> bool {
        self.playback == Playback::Once
            && self.elapsed_frames(ticks_since_start) >= self.frames.len() as u64
    }

    /// Returns the new zero-based frame index if the two samples differ.
    /// Sample every tick to observe each change, including changes between
    /// positions that repeat the same sprite.
    pub fn frame_index_changed(&self, prev_ticks: u64, ticks: u64) -> Option<usize> {
        let index = self.frame_index(ticks);
        (self.frame_index(prev_ticks) != index).then_some(index)
    }

    fn elapsed_frames(&self, ticks: u64) -> u64 {
        ticks / u64::from(self.ticks_per_frame)
    }

    fn frame_index(&self, ticks: u64) -> usize {
        let elapsed = self.elapsed_frames(ticks);
        let count = self.frames.len() as u64;
        let last = count - 1;
        let index = match self.playback {
            Playback::Loop => elapsed % count,
            Playback::Once => elapsed.min(last),
            Playback::PingPong => {
                let period = last * 2;
                let phase = elapsed % period.max(1);
                phase.min(period - phase)
            }
        };
        index as usize
    }
}
