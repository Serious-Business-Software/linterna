//! Localized, spatially aware screen-reader announcements decoupled from audio hardware.
//! Feeds `LiveEntry` nodes to `A11yTree` and base non-directional lines to visual captions.

use crate::Strings;
use crate::a11y::{A11yId, LiveEntry};
use game::a11y::{Announcement, Politeness, SoundSide, SpatialRange, spatial_side};
use game::{Event, EventPositions, Fx, WorldPos};
use locale::Args;
use std::collections::{BTreeMap, VecDeque};

const MAX_CAPTIONS: usize = 3;

/// Runtime rule mapping a simulation event kind to a localized announcement and optional caption.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnnouncementSpec {
    pub event: String,
    pub politeness: Politeness,
    pub key: String,
    pub key_left: Option<String>,
    pub key_right: Option<String>,
    pub fallback_text: Option<String>,
    /// `None` uses the default window (3000 ms polite, 500 ms assertive); `Some(0)` disables suppression.
    pub cooldown_ms: Option<u32>,
    pub range: Option<SpatialRange>,
    /// Whether accepted entries should also be buffered for visual captions when captions are on.
    pub emit_caption: bool,
}

impl From<&Announcement> for AnnouncementSpec {
    fn from(a: &Announcement) -> Self {
        Self {
            event: a.event.to_string(),
            politeness: a.politeness,
            key: a.key.to_string(),
            key_left: a.key_left.map(str::to_string),
            key_right: a.key_right.map(str::to_string),
            fallback_text: None,
            cooldown_ms: a.cooldown_ms,
            range: a.range,
            emit_caption: a.emit_caption,
        }
    }
}

type CooldownKey = (String, String, u8);

fn side_tag(side: Option<SoundSide>) -> u8 {
    match side {
        None => 0,
        Some(SoundSide::Left) => 1,
        Some(SoundSide::Right) => 2,
    }
}

/// Tracks announcement rules, cooldowns, preemption queue, active live nodes, and caption drain buffer.
#[derive(Clone, Debug, Default)]
pub struct Announcer {
    rules: BTreeMap<String, AnnouncementSpec>,
    queue: VecDeque<LiveEntry>,
    active: Vec<LiveEntry>,
    cooldowns: BTreeMap<CooldownKey, u32>,
    captions: Vec<(String, Option<SoundSide>)>,
    seq: u64,
}

impl Announcer {
    pub const MAX_QUEUE: usize = 16;
    pub const MAX_ACTIVE: usize = 8;
    pub const DEFAULT_POLITE_DEDUPE_MS: u32 = 3000;
    pub const DEFAULT_ASSERTIVE_FLOOR_MS: u32 = 500;
    pub const LIVE_TTL_MS: u32 = 3000;

    /// Creates an announcer from `rules`; for duplicate event kinds, the last entry wins.
    pub fn new(rules: impl IntoIterator<Item = AnnouncementSpec>) -> Announcer {
        let mut map = BTreeMap::new();
        for rule in rules {
            map.insert(rule.event.clone(), rule);
        }
        Announcer {
            rules: map,
            queue: VecDeque::new(),
            active: Vec::new(),
            cooldowns: BTreeMap::new(),
            captions: Vec::new(),
            seq: 1,
        }
    }

    /// Whether `event` is governed by a registered rule (used to populate `Captions::skip_events`).
    pub fn handles(&self, event: &str) -> bool {
        self.rules.contains_key(event)
    }

    /// Processes one tick's events with the same pre-step listener camera used by audio and captions.
    /// `side_overrides[i]` applies when the winning rule came from `AudioConfig`.
    /// When `emit_live` is `false`, `queue`, `active`, `seq`, and TTS cooldowns are left untouched.
    /// When `capture_captions` is `false`, nothing is pushed into the caption drain buffer.
    #[allow(clippy::too_many_arguments)]
    pub fn observe(
        &mut self,
        events: &[Event],
        positions: &EventPositions,
        listener: WorldPos,
        half_width: Fx,
        strings: &Strings,
        side_overrides: &[Option<Result<Option<SoundSide>, ()>>],
        emit_live: bool,
        capture_captions: bool,
    ) {
        if !emit_live && !capture_captions {
            return;
        }
        for (i, event) in events.iter().enumerate() {
            let Some(spec) = self.rules.get(event.kind).cloned() else {
                continue;
            };
            let side = match side_overrides.get(i).copied().flatten() {
                Some(Ok(s)) => s,
                Some(Err(())) => continue,
                None => match positions.get(&i) {
                    Some(pos) => {
                        match spatial_side(pos.offset_from(listener), half_width, spec.range) {
                            Ok(s) => s,
                            Err(_) => continue,
                        }
                    }
                    None => None,
                },
            };
            let mut args = Args::new();
            args.insert("value", i64::from(event.value));
            args.insert("id", i64::from(event.id));
            let base = if spec.key.is_empty() {
                spec.fallback_text.clone().unwrap_or_default()
            } else {
                strings.key(&spec.key, &args)
            };
            if capture_captions && spec.emit_caption {
                self.captions.push((base.clone(), side));
                if self.captions.len() > MAX_CAPTIONS {
                    self.captions.remove(0);
                }
            }
            if !emit_live {
                continue;
            }
            let spoken = format_spoken(&spec, &base, side, &mut args, strings);
            let window = spec.cooldown_ms.unwrap_or(match spec.politeness {
                Politeness::Polite => Self::DEFAULT_POLITE_DEDUPE_MS,
                Politeness::Assertive => Self::DEFAULT_ASSERTIVE_FLOOR_MS,
            });
            let ckey = (event.kind.to_string(), spoken.clone(), side_tag(side));
            if window > 0 && self.cooldowns.get(&ckey).copied().unwrap_or(0) > 0 {
                continue;
            }
            if self.queue.len() == Self::MAX_QUEUE {
                if spec.politeness == Politeness::Assertive {
                    let Some(idx) = self
                        .queue
                        .iter()
                        .position(|e| e.politeness == Politeness::Polite)
                    else {
                        continue;
                    };
                    self.queue.remove(idx);
                } else {
                    continue;
                }
            }
            let id = A11yId::announcement(self.seq);
            self.seq = self.seq.wrapping_add(1).max(1);
            if window > 0 {
                self.cooldowns.insert(ckey, window);
            }
            self.queue.push_back(LiveEntry {
                id,
                event: event.kind.to_string(),
                text: spoken,
                side,
                politeness: spec.politeness,
                remaining_ms: Self::LIVE_TTL_MS,
            });
        }
        if emit_live {
            while let Some(entry) = self.queue.pop_front() {
                if self.active.len() == Self::MAX_ACTIVE {
                    self.active.remove(0);
                }
                self.active.push(entry);
            }
        }
    }

    /// Advances cooldowns (pruning expired entries) and live-entry lifetimes by wall time `dt_ms`.
    pub fn advance(&mut self, dt_ms: u32) {
        if dt_ms == 0 {
            return;
        }
        for entry in &mut self.active {
            entry.remaining_ms = entry.remaining_ms.saturating_sub(dt_ms);
        }
        self.active.retain(|e| e.remaining_ms > 0);
        for rem in self.cooldowns.values_mut() {
            *rem = rem.saturating_sub(dt_ms);
        }
        self.cooldowns.retain(|_, rem| *rem > 0);
    }

    /// Currently active live entries exposed in `A11yTree`.
    pub fn active(&self) -> &[LiveEntry] {
        &self.active
    }

    /// Drains newly accepted base (non-directional) localized caption lines (capped at 3 newest).
    pub fn drain_captions(&mut self) -> Vec<(String, Option<SoundSide>)> {
        std::mem::take(&mut self.captions)
    }

    /// Clears queued/active entries, cooldowns, and buffered captions while keeping `seq` monotonic.
    pub fn clear(&mut self) {
        self.queue.clear();
        self.active.clear();
        self.cooldowns.clear();
        self.captions.clear();
    }
}

fn format_spoken(
    spec: &AnnouncementSpec,
    base: &str,
    side: Option<SoundSide>,
    args: &mut Args,
    strings: &Strings,
) -> String {
    let (override_key, dir_key, fallback_suffix) = match side {
        None => return base.to_string(),
        Some(SoundSide::Left) => (&spec.key_left, "a11y.dir.left", "to your left"),
        Some(SoundSide::Right) => (&spec.key_right, "a11y.dir.right", "to your right"),
    };
    if let Some(k) = override_key {
        return strings.key(k, args);
    }
    args.insert("text", base);
    strings
        .optional(dir_key, args)
        .unwrap_or_else(|| format!("{base} {fallback_suffix}"))
}
