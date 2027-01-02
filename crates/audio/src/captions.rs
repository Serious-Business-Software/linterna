//! Sound captions (QW-4): short text for the sounds a frame plays, with the side they come from, for players who
//! cannot hear them. Each `EventSound` with a `caption` adds a line when its event plays and is audible.
//!
//! Presentation only: [`Captions::hear`] reads the events a tick emitted after the step, as the audio player does,
//! and keeps nothing a session or replay sees. Lines last [`CAPTION_NS`] of wall time.

use crate::events::{AudioConfig, EventSound};
use fixed::{QuatFx, WorldPos3};
pub use game::a11y::SoundSide as Side;
use game::{Event, EventPositions, EventPositions3d, WorldPos};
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

/// One caption on screen. A video line has `side: None`, `left_ns: u64::MAX` (a sentinel `advance` skips, so
/// it never decays) and comes from `Captions::set_video` rather than a sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caption {
    pub text: String,
    pub side: Option<Side>,
    /// Wall time left, in nanoseconds.
    pub left_ns: u64,
    /// True for a video line, false for a sound caption.
    video: bool,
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

    /// Adds a resolved caption line, refreshing its timer when the same `(text, side)` is already shown. Sound
    /// captions stay oldest first at the front of `shown`, before any video lines.
    pub fn push_line(&mut self, text: String, side: Option<Side>) {
        self.shown
            .retain(|c| c.video || (c.text.as_str(), c.side) != (text.as_str(), side));
        let at = self
            .shown
            .iter()
            .position(|c| c.video)
            .unwrap_or(self.shown.len());
        self.shown.insert(
            at,
            Caption {
                text,
                side,
                left_ns: CAPTION_NS,
                video: false,
            },
        );
        self.trim();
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

    #[allow(clippy::too_many_arguments)]
    pub fn hear_3d(
        &mut self,
        events: &[Event],
        pos2: &EventPositions,
        pos3: &EventPositions3d,
        l2: WorldPos,
        hw: f32,
        l3: Option<(WorldPos3, QuatFx)>,
    ) {
        self.hear_3d_inner(events, pos2, pos3, l2, hw, l3, None);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn hear_3d_with(
        &mut self,
        events: &[Event],
        pos2: &EventPositions,
        pos3: &EventPositions3d,
        l2: WorldPos,
        hw: f32,
        l3: Option<(WorldPos3, QuatFx)>,
        mut resolve_key: impl FnMut(&str, &Event) -> Option<String>,
    ) {
        self.hear_3d_inner(events, pos2, pos3, l2, hw, l3, Some(&mut resolve_key));
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn hear_3d_inner(
        &mut self,
        events: &[Event],
        pos2: &EventPositions,
        pos3: &EventPositions3d,
        l2: WorldPos,
        hw: f32,
        l3: Option<(WorldPos3, QuatFx)>,
        mut resolve_key: Option<&mut dyn FnMut(&str, &Event) -> Option<String>>,
    ) {
        for (i, event) in events.iter().enumerate() {
            if self.skip.contains(event.kind) {
                continue;
            }
            let Some(sound) = self.sounds.get(event.kind) else {
                continue;
            };
            let Some(pan) = sound.pan_for_3d(event.id, pos2.get(&i), pos3.get(&i), l2, hw, l3)
            else {
                continue;
            };
            let text = match (resolve_key.as_deref_mut(), sound.caption_key.as_deref()) {
                (Some(f), Some(k)) => f(k, event).unwrap_or_else(|| format!("[missing: {k}]")),
                _ => match sound.caption.clone() {
                    Some(c) => c,
                    None => continue,
                },
            };
            self.push_line(text, side_for_pan(pan));
        }
    }

    /// Replaces the video caption block for this tick. The stored order is always `[sound captions, oldest
    /// first][video lines, in cue order]`: the old video block goes, empty lines are dropped, repeated lines
    /// within the video block are kept once (a video line with the same text as a sound caption still shows),
    /// and the remaining lines follow the sound block. Video lines have `side: None` and `left_ns: u64::MAX`,
    /// which `advance` skips so they never decay. `set_video(&[])` clears only the video lines.
    pub fn set_video(&mut self, lines: &[String]) {
        let sounds = self.shown.partition_point(|c| !c.video);
        if lines.is_empty() {
            self.shown.truncate(sounds);
            return;
        }
        // Keep the last visible first occurrences. Only an overflowing cue
        // needs to remember lines that have already scrolled off screen.
        let mut block = [""; MAX_CAPTIONS];
        let mut len = 0;
        let mut overflow = None;
        for text in lines {
            let line = text.as_str();
            if line.is_empty() {
                continue;
            }
            if len < MAX_CAPTIONS {
                if !block[..len].contains(&line) {
                    block[len] = line;
                    len += 1;
                }
            } else {
                let seen = overflow.get_or_insert_with(|| std::collections::HashSet::from(block));
                if seen.insert(line) {
                    block.rotate_left(1);
                    block[MAX_CAPTIONS - 1] = line;
                }
            }
        }

        let keep = sounds.min(MAX_CAPTIONS - len);
        self.shown.drain(..sounds - keep);
        self.shown.truncate(keep + len);
        for (i, &line) in block[..len].iter().enumerate() {
            if let Some(caption) = self.shown.get_mut(keep + i) {
                if caption.text != line {
                    caption.text.clear();
                    caption.text.push_str(line);
                }
            } else {
                self.shown.push(Caption {
                    text: line.to_owned(),
                    side: None,
                    left_ns: u64::MAX,
                    video: true,
                });
            }
        }
    }

    /// While more than `MAX_CAPTIONS` show, drops the oldest sound caption first, then the oldest video line.
    fn trim(&mut self) {
        while self.shown.len() > MAX_CAPTIONS {
            let oldest_sound = self.shown.iter().position(|c| !c.video);
            self.shown.remove(oldest_sound.unwrap_or(0));
        }
    }

    /// `ns` of wall time passes; captions whose time is up go. A video line (`left_ns` `u64::MAX`) never decays.
    pub fn advance(&mut self, ns: u64) {
        for caption in &mut self.shown {
            if caption.left_ns != u64::MAX {
                caption.left_ns = caption.left_ns.saturating_sub(ns);
            }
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
        self.lines_with_video(true)
    }

    /// The visible lines, optionally omitting the video block while a menu covers the clip.
    pub fn lines_with_video(&self, show_video: bool) -> Vec<String> {
        self.shown
            .iter()
            .filter(|caption| show_video || !caption.video)
            .map(Caption::line)
            .collect()
    }
}
