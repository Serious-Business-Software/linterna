//! Accessibility declarations that games expose without touching simulation state or hashes:
//! announcement priority, semantic role overrides, spatial range cutoffs, and event-to-announcement rules.

use fixed::Fx;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Priority for screen-reader announcements, matching ARIA live-region politeness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Politeness {
    /// Queued after current speech finishes (for example "Door unlocked").
    Polite,
    /// Interrupts current speech for urgent events (for example "Health low").
    Assertive,
}

/// Semantic role override for widgets and game-defined focusable elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum A11yRole {
    Window,
    Dialog,
    Group,
    Region,
    List,
    ListItem,
    ScrollView,
    Label,
    Heading,
    Image,
    Button,
    CheckBox,
    Slider,
    ProgressIndicator,
    TabList,
    Tab,
    Grid,
    GridCell,
    TextInput,
    Status,
    Alert,
    Generic,
}

/// Spatial cutoff on a non-audio announcement rule, in whole world units (matching `audio::spatial::Falloff`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpatialRange {
    pub inner: u32,
    pub outer: u32,
}

/// Direction relative to the listener camera for spatial cues (audio, captions, announcements).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundSide {
    Left,
    Right,
}

/// Maps a simulation event kind emitted via `TickCtx::emit` / `emit_at` to a localized announcement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Announcement {
    pub event: &'static str,
    pub politeness: Politeness,
    pub key: &'static str,
    pub key_left: Option<&'static str>,
    pub key_right: Option<&'static str>,
    /// `None` uses the default dedupe window (3000 ms polite, 500 ms assertive); `Some(0)` disables suppression.
    pub cooldown_ms: Option<u32>,
    pub range: Option<SpatialRange>,
    /// Whether accepted entries should also be emitted to visual captions when captions are on.
    pub emit_caption: bool,
}

impl Announcement {
    pub const fn polite(event: &'static str, key: &'static str) -> Self {
        Self {
            event,
            politeness: Politeness::Polite,
            key,
            key_left: None,
            key_right: None,
            cooldown_ms: None,
            range: None,
            emit_caption: false,
        }
    }

    pub const fn assertive(event: &'static str, key: &'static str) -> Self {
        Self {
            event,
            politeness: Politeness::Assertive,
            key,
            key_left: None,
            key_right: None,
            cooldown_ms: None,
            range: None,
            emit_caption: false,
        }
    }

    /// Optional localized templates when the event sounds to the player's left or right.
    pub const fn sides(mut self, left: &'static str, right: &'static str) -> Self {
        self.key_left = Some(left);
        self.key_right = Some(right);
        self
    }

    /// Overrides the repeat-suppression window for the same `(event, text, side)`. `0` disables suppression.
    pub const fn cooldown_ms(mut self, ms: u32) -> Self {
        self.cooldown_ms = Some(ms);
        self
    }

    /// Drops announcements at or beyond `outer` world units from the listener (integer `u128` distance check).
    pub const fn range(mut self, inner: u32, outer: u32) -> Self {
        self.range = Some(SpatialRange { inner, outer });
        self
    }

    /// Also emits accepted entries to visual captions when captions are enabled.
    pub const fn with_caption(mut self) -> Self {
        self.emit_caption = true;
        self
    }
}

/// Returned by [`spatial_side`] when an event lies outside its [`SpatialRange`] (or the range is invalid).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfRange;

/// Returns `Ok(side)` when `offset` (Q16.16 `[dx, dy]`) is inside `range` (or `range` is `None`), else
/// `Err(OutOfRange)`. Checks `range` before `half_width <= 0`, uses `unsigned_abs()` in `u128` so `i64::MIN`
/// cannot overflow, and matches `SIDE_PAN = 0.34` using the exact integer ratio `34 / 100`.
pub fn spatial_side(
    offset: [i64; 2],
    half_width: Fx,
    range: Option<SpatialRange>,
) -> Result<Option<SoundSide>, OutOfRange> {
    let dx = u128::from(offset[0].unsigned_abs());
    let dy = u128::from(offset[1].unsigned_abs());
    if let Some(r) = range {
        if r.outer == 0 || r.inner > r.outer {
            return Err(OutOfRange);
        }
        let dist_sq = dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy));
        let outer = u128::from(r.outer) * u128::from(Fx::ONE.raw() as u32);
        if dist_sq >= outer * outer {
            return Err(OutOfRange);
        }
    }
    if half_width.raw() <= 0 {
        return Ok(None);
    }
    let hw = u128::from(half_width.raw().unsigned_abs());
    if dx.saturating_mul(100) >= hw * 34 {
        if offset[0] < 0 {
            Ok(Some(SoundSide::Left))
        } else {
            Ok(Some(SoundSide::Right))
        }
    } else {
        Ok(None)
    }
}
