//! Launch contexts (E4): what a host fixes when a session starts (the local date, what the device offers, where the
//! game starts and the game's saved profile), stored in the session and its replay. See
//! `docs/superpowers/specs/2026-12-12-launch-context-contract.md`.

use crate::TickCtx;
use crate::prelude::*;
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The largest time zone offset accepted, in seconds either side of UTC (18 hours).
pub const MAX_OFFSET_SECS: i32 = 18 * 3600;

/// A calendar date in the device's local time zone, from year 1 to 9999.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "DateFields", into = "DateFields")]
pub struct LocalDate {
    year: u16,
    month: u8,
    day: u8,
}

/// `LocalDate` as written in JSON, checked when read.
#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "LocalDate")]
struct DateFields {
    year: u16,
    month: u8,
    day: u8,
}

impl TryFrom<DateFields> for LocalDate {
    type Error = String;
    fn try_from(f: DateFields) -> Result<LocalDate, String> {
        LocalDate::new(f.year, f.month, f.day)
            .ok_or_else(|| format!("{:04}-{:02}-{:02} is not a date", f.year, f.month, f.day))
    }
}

impl From<LocalDate> for DateFields {
    fn from(d: LocalDate) -> DateFields {
        DateFields {
            year: d.year,
            month: d.month,
            day: d.day,
        }
    }
}

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i64, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The civil date `days` days after 1970-01-01 (H. Hinnant's algorithm, proleptic Gregorian).
fn civil_from_days(days: i64) -> (i64, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

impl LocalDate {
    /// The date, or `None` unless `year` is 1 to 9999 and the day exists in that month (leap years included).
    pub fn new(year: u16, month: u8, day: u8) -> Option<LocalDate> {
        let ok = (1..=9999).contains(&year)
            && (1..=12).contains(&month)
            && day >= 1
            && day <= days_in_month(i64::from(year), month);
        ok.then_some(LocalDate { year, month, day })
    }

    pub fn year(self) -> u16 {
        self.year
    }

    pub fn month(self) -> u8 {
        self.month
    }

    pub fn day(self) -> u8 {
        self.day
    }

    /// The date as one number: 2026-12-12 is 20261212.
    pub fn yyyymmdd(self) -> u32 {
        u32::from(self.year) * 10_000 + u32::from(self.month) * 100 + u32::from(self.day)
    }

    /// The local date at `unix_secs` (seconds since 1970-01-01 00:00 UTC) in a zone `offset_secs` east of UTC.
    /// `None` for an offset beyond 18 hours either way or a date outside years 1 to 9999.
    pub fn from_unix(unix_secs: i64, offset_secs: i32) -> Option<LocalDate> {
        if offset_secs.unsigned_abs() > MAX_OFFSET_SECS.unsigned_abs() {
            return None;
        }
        let local = unix_secs.checked_add(i64::from(offset_secs))?;
        let (year, month, day) = civil_from_days(local.div_euclid(86_400));
        LocalDate::new(u16::try_from(year).ok()?, month, day)
    }
}

/// The microphone as the host sees it. Every host reports `Absent` until E3 reads microphones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum Microphone {
    /// No microphone the engine can read.
    #[default]
    Absent,
    /// A microphone the game has not asked to use yet.
    NotAsked,
    /// The player refused it.
    Denied,
    /// The game may use it.
    Granted,
}

/// What the device offers the game, as the host reports it. Touch is always present and not listed. Every host
/// reports [`Capabilities::none`] until E3 reads sensors; E3 adds fields only with defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Capabilities {
    /// An accelerometer the host reads.
    pub motion: bool,
    /// Patterned haptics the host can play.
    pub haptic_patterns: bool,
    pub microphone: Microphone,
}

impl Capabilities {
    /// Nothing beyond touch: what every host reports today.
    pub fn none() -> Capabilities {
        Capabilities::default()
    }

    /// Whether the game may listen: the microphone is granted.
    pub fn microphone_usable(&self) -> bool {
        self.microphone == Microphone::Granted
    }
}

/// Per-session data a host fixes when a session starts. It never changes during the session and is stored in the
/// session's replay.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LaunchContext {
    /// The local date when the session started; `None` where the host cannot tell.
    pub date: Option<LocalDate>,
    pub capabilities: Capabilities,
    /// Where the game starts, in the game's own numbering; 0 is its default start.
    pub entry: u32,
    /// The game's saved profile after `Game::read_profile`, or `None` when nothing is saved.
    pub profile: Option<serde_json::Value>,
    /// The game's save slots holding a save it can load when the session started, by index in
    /// `SaveGame::SLOTS` and in that order: what a title screen needs to offer "Continue". Empty for a game
    /// without saves, on a host that keeps none, and in a session loaded from a save. It never changes during the
    /// session; a game that saves or deletes later keeps its own note of that.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub saves: Vec<SavedSlot>,
}

/// One filled save slot in [`LaunchContext::saves`], as the host read it when the session started.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SavedSlot {
    /// The slot's index in `SaveGame::SLOTS`, as `TickCtx::save_to` and `TickCtx::load_from` name it.
    pub slot: u32,
    /// The tick the save was made at.
    pub tick: u32,
    /// When it was saved, in Unix milliseconds by the saving device's clock.
    pub saved_at_ms: u64,
    /// `SaveGame::label` of the saved state.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

impl LaunchContext {
    /// The save in the slot at `slot` in `SaveGame::SLOTS` when the session started, if there was one.
    pub fn saved(&self, slot: u32) -> Option<&SavedSlot> {
        self.saves.iter().find(|s| s.slot == slot)
    }

    /// The profile read as `P`: `None` without one, an error if it does not match `P`.
    pub fn profile_as<P: DeserializeOwned>(&self) -> Result<Option<P>, String> {
        self.profile
            .clone()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| e.to_string())
    }
}

/// What a live host knows of the game's profile when a save is loaded into it ([`crate::Game::adopt_profile`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HostProfile<'a> {
    /// The host's latest profile: it wins over the copy in the save, whatever device made the save.
    Latest(&'a serde_json::Value),
    /// The host has no profile: nothing was ever saved, it was set aside as unreadable, or the host has no store.
    Empty,
    /// The host could not read its stored profile, so the player's records are unknown. Saving is off until a
    /// later read succeeds, so nothing the game keeps is written meanwhile.
    Unknown,
}

/// The event kind [`TickCtx::save_profile`] emits (id 0, value 0): the host saves `Game::profile` after this tick.
pub const PROFILE: &str = "launch.profile";
/// The event kind [`TickCtx::end_session`] emits: `id` is the next session's entry point.
pub const END_SESSION: &str = "launch.end_session";

/// The entry point `name` stands for among `G::LAUNCH_ENTRIES`, for a host starting a session from a link. Refused,
/// with the reason and the valid names, for a game without `LAUNCH_CONTEXT` or a name it does not declare.
pub fn entry_named<G: crate::Game>(name: &str) -> Result<u32, String> {
    if !G::LAUNCH_CONTEXT {
        return Err(format!(
            "{} has no launch context, so it cannot start at entry {name:?}",
            G::NAME
        ));
    }
    if let Some(&(_, entry)) = G::LAUNCH_ENTRIES.iter().find(|(n, _)| *n == name) {
        return Ok(entry);
    }
    let names: Vec<&str> = G::LAUNCH_ENTRIES.iter().map(|(n, _)| *n).collect();
    Err(match names.is_empty() {
        true => format!(
            "unknown entry {name:?}: {} declares no entries (Game::LAUNCH_ENTRIES)",
            G::NAME
        ),
        false => format!(
            "unknown entry {name:?} for {}; valid entries: {}",
            G::NAME,
            names.join(", ")
        ),
    })
}

impl TickCtx {
    /// Asks the host to save `Game::profile(state)` after this tick. Replays and headless runs save nothing.
    pub fn save_profile(&mut self) {
        self.emit(PROFILE, 0, 0);
    }

    /// Marks a session boundary: a host that cycles sessions ends this one after this tick and starts a new one whose
    /// context has `entry`. Hosts that do not (headless runs, agent tools, replays) keep stepping this one, so the
    /// game must carry on the same way either way.
    pub fn end_session(&mut self, entry: u32) {
        self.emit(END_SESSION, entry, 0);
    }
}
