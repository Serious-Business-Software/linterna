//! Sound captions (QW-4): short text for the sounds a frame plays, with the side they come from, for players who
//! cannot hear them. Each `EventSound` with a `caption` adds a line when its event plays and is audible.
//!
//! Presentation only: [`Captions::hear`] reads the events a tick emitted after the step, as the audio player does,
//! and keeps nothing a session or replay sees. Lines last [`CAPTION_NS`] of wall time.

use crate::events::{AudioConfig, EventSound};
pub use game::a11y::SoundSide as Side;
use game::{Event, EventPositions, WorldPos};
use std::collections::{BTreeMap, BTreeSet};

/// How long a caption stays, in nanoseconds of wall time.
pub const CAPTION_NS: u64 = 3_000_000_000;
/// The most captions shown at once; the oldest goes first.
pub const MAX_CAPTIONS: usize = 3;
/// How far off centre a sound's pan must be (of 1) to be called left or right.
pub const SIDE_PAN: f32 = 0.34;

/// Converts a pan value (`-1..=1`) into a left/right [`Side`] using [`SIDE_PAN`].
pub fn side_for_pan(pan: f32) -> Option<Side> {
    match pan {
        p if p <= -SIDE_PAN => Some(Side::Left),
        p if p >= SIDE_PAN => Some(Side::Right),
        _ => None,
    }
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
    skip: BTreeSet<String>,
    shown: Vec<Caption>,
}

impl Captions {
    /// Captions for the event sounds of `config` that define `caption` or `caption_key`.
    pub fn new(config: &AudioConfig) -> Captions {
        let sounds = config
            .events
            .iter()
            .filter(|(_, sound)| sound.caption.is_some() || sound.caption_key.is_some())
            .map(|(kind, sound)| (kind.clone(), sound.clone()))
            .collect();
        Captions {
            sounds,
            skip: BTreeSet::new(),
            shown: Vec::new(),
        }
    }

    /// Marks event kinds already owned by an announcer so `hear` and `hear_with` do not duplicate them.
    pub fn skip_events(&mut self, kinds: BTreeSet<String>) {
        self.skip = kinds;
    }

    /// Adds a resolved caption line, refreshing its timer when the same `(text, side)` is already shown.
    pub fn push_line(&mut self, text: String, side: Option<Side>) {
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

    /// Adds a caption for each of a tick's `events` whose sound has a plain-text `caption` and is audible.
    /// Skips `caption_key`-only entries and kinds listed in [`Captions::skip_events`].
    pub fn hear(
        &mut self,
        events: &[Event],
        positions: &EventPositions,
        listener: WorldPos,
        half_width: f32,
    ) {
        for (i, event) in events.iter().enumerate() {
            if self.skip.contains(event.kind) {
                continue;
            }
            let Some(sound) = self.sounds.get(event.kind) else {
                continue;
            };
            let Some(text) = sound.caption.clone() else {
                continue;
            };
            let Some(pan) = sound.pan_for(event.id, positions.get(&i), listener, half_width) else {
                continue;
            };
            self.push_line(text, side_for_pan(pan));
        }
    }

    /// Like [`Captions::hear`], resolving `caption_key` via `resolve_key` (falling back to plain `caption` when
    /// no key is configured). Skips kinds listed in [`Captions::skip_events`].
    pub fn hear_with(
        &mut self,
        events: &[Event],
        positions: &EventPositions,
        listener: WorldPos,
        half_width: f32,
        mut resolve_key: impl FnMut(&str, &Event) -> Option<String>,
    ) {
        for (i, event) in events.iter().enumerate() {
            if self.skip.contains(event.kind) {
                continue;
            }
            let Some(sound) = self.sounds.get(event.kind) else {
                continue;
            };
            let Some(pan) = sound.pan_for(event.id, positions.get(&i), listener, half_width) else {
                continue;
            };
            let text = match sound.caption_key.as_deref() {
                Some(key) => resolve_key(key, event).unwrap_or_else(|| format!("[missing: {key}]")),
                None => match sound.caption.clone() {
                    Some(c) => c,
                    None => continue,
                },
            };
            self.push_line(text, side_for_pan(pan));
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
