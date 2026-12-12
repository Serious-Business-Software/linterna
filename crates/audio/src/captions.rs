//! Sound captions (QW-4): short text for the sounds a frame plays, with the side they come from, for players who
//! cannot hear them. Each `EventSound` with a `caption` adds a line when its event plays and is audible.
//!
//! Presentation only: [`Captions::hear`] reads the events a tick emitted after the step, as the audio player does,
//! and keeps nothing a session or replay sees. Lines last [`CAPTION_NS`] of wall time.

use crate::events::{AudioConfig, EventSound};
use game::{Event, EventPositions, WorldPos};
use std::collections::BTreeMap;

/// How long a caption stays, in nanoseconds of wall time.
pub const CAPTION_NS: u64 = 3_000_000_000;
/// The most captions shown at once; the oldest goes first.
pub const MAX_CAPTIONS: usize = 3;
/// How far off centre a sound's pan must be (of 1) to be called left or right.
pub const SIDE_PAN: f32 = 0.34;

/// The side a sound comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// One caption on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caption {
    pub text: String,
    pub side: Option<Side>,
    /// Wall time left, in nanoseconds.
    pub left_ns: u64,
}

impl Caption {
    /// The line shown: `< footsteps` from the left, `footsteps >` from the right, `footsteps` otherwise.
    pub fn line(&self) -> String {
        match self.side {
            Some(Side::Left) => format!("< {}", self.text),
            Some(Side::Right) => format!("{} >", self.text),
            None => self.text.clone(),
        }
    }
}

/// The captions on screen, oldest first.
#[derive(Clone, Debug, Default)]
pub struct Captions {
    sounds: BTreeMap<String, EventSound>,
    shown: Vec<Caption>,
}

impl Captions {
    /// Captions for the event sounds of `config` that have one.
    pub fn new(config: &AudioConfig) -> Captions {
        let sounds = config
            .events
            .iter()
            .filter(|(_, sound)| sound.caption.is_some())
            .map(|(kind, sound)| (kind.clone(), sound.clone()))
            .collect();
        Captions {
            sounds,
            shown: Vec::new(),
        }
    }

    /// Adds a caption for each of a tick's `events` whose sound has one and is audible, with its side from the
    /// pan the player uses (`listener` and `half_width` as given to `AudioPlayer::handle_events_at`). A caption
    /// already shown from the same side starts its time again instead of showing twice.
    pub fn hear(
        &mut self,
        events: &[Event],
        positions: &EventPositions,
        listener: WorldPos,
        half_width: f32,
    ) {
        for (i, event) in events.iter().enumerate() {
            let Some(sound) = self.sounds.get(event.kind) else {
                continue;
            };
            let Some(pan) = sound.pan_for(event.id, positions.get(&i), listener, half_width) else {
                continue;
            };
            let side = match pan {
                p if p <= -SIDE_PAN => Some(Side::Left),
                p if p >= SIDE_PAN => Some(Side::Right),
                _ => None,
            };
            let text = sound.caption.clone().unwrap_or_default();
            self.shown
                .retain(|c| (c.text.as_str(), c.side) != (text.as_str(), side));
            self.shown.push(Caption {
                text,
                side,
                left_ns: CAPTION_NS,
            });
            if self.shown.len() > MAX_CAPTIONS {
                self.shown.remove(0);
            }
        }
    }

    /// `ns` of wall time passes; captions whose time is up go.
    pub fn advance(&mut self, ns: u64) {
        for caption in &mut self.shown {
            caption.left_ns = caption.left_ns.saturating_sub(ns);
        }
        self.shown.retain(|c| c.left_ns > 0);
    }

    /// Removes every caption, as when captions are turned off.
    pub fn clear(&mut self) {
        self.shown.clear();
    }

    /// The captions shown, oldest first.
    pub fn shown(&self) -> &[Caption] {
        &self.shown
    }

    /// Their lines, oldest first.
    pub fn lines(&self) -> Vec<String> {
        self.shown.iter().map(Caption::line).collect()
    }
}
