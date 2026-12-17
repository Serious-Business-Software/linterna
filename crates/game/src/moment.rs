//! Moment links: a recorded run and a tick to open it at, carried in a URL fragment
//! (`docs/superpowers/specs/2026-12-17-moment-links-and-rewind-design.md`).
//!
//! `moment=1&tick=<u32>&end=<16 hex>&run=<base64url DEFLATE>` holds the run itself; `..&file=<reference>` names a
//! file holding it. Every limit is checked before the work it guards, so a hostile link or file is refused
//! before it is expanded past the limits and never panics.

mod b64;
mod open;

pub use open::{Opened, ReplayStore, SameOrigin, Verdict, link, open, reference_for, run_of};

use crate::Inputs;
use crate::launch::LaunchContext;
use crate::replay::{GameReplay, supported_version};
use fixed::StateHash;
use serde::{Deserialize, Serialize};

/// The longest link fragment written or read.
pub const MAX_LINK_CHARS: usize = 8000;
/// The most bytes an inline run inflates to.
pub const MAX_RUN_BYTES: usize = 4 << 20;
/// The largest referenced file read.
pub const MAX_FILE_BYTES: usize = 16 << 20;
/// The most ticks a run may hold (an hour at 60 ticks a second).
pub const MAX_RUN_TICKS: u32 = 216_000;
/// The longest file reference.
pub const MAX_REFERENCE_CHARS: usize = 160;

/// Why a link, run or reference was refused.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum MomentError {
    #[error("not a moment link of a version this player reads")]
    Version,
    #[error("malformed moment: {0}")]
    Malformed(String),
    #[error("the {what} is larger than {limit}")]
    TooLarge { what: &'static str, limit: usize },
    #[error("this run carries a saved profile, which never goes into a link")]
    PersonalData,
    #[error("bad replay reference: {0}")]
    Reference(String),
    #[error("tick {tick} is past the end of the run at tick {last}")]
    PastEnd { tick: u32, last: u32 },
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    Session(String),
}

fn malformed(why: impl Into<String>) -> MomentError {
    MomentError::Malformed(why.into())
}

/// A run without its per-tick hashes and events: everything needed to re-simulate it.
#[derive(Clone, Debug, PartialEq)]
pub struct MomentRun {
    pub game: String,
    pub config: serde_json::Value,
    pub seed: u32,
    pub launch: Option<LaunchContext>,
    pub inputs: Vec<Inputs>,
}

/// A full replay file read as a run: its per-tick hashes, events and event positions are skipped unread, and its
/// inputs stop at `MAX_RUN_TICKS` while they are read, so a large file never builds those arrays in memory.
#[derive(Deserialize)]
struct ReplayRun {
    version: u32,
    game: String,
    config: serde_json::Value,
    seed: u32,
    #[serde(deserialize_with = "at_most_max_ticks")]
    inputs: Vec<Inputs>,
    #[serde(rename = "hashes")]
    _hashes: serde::de::IgnoredAny,
    #[serde(rename = "events")]
    _events: serde::de::IgnoredAny,
    #[serde(default, rename = "event_positions")]
    _event_positions: Option<serde::de::IgnoredAny>,
    #[serde(default)]
    launch: Option<LaunchContext>,
}

impl ReplayRun {
    fn into_run(self) -> Result<MomentRun, MomentError> {
        let replay = GameReplay {
            version: self.version,
            game: self.game,
            config: self.config,
            seed: self.seed,
            inputs: self.inputs,
            hashes: Vec::new(),
            events: Vec::new(),
            event_positions: Default::default(),
            launch: self.launch,
        };
        supported_version(&replay).map_err(|e| malformed(e.to_string()))?;
        Ok(MomentRun::from_replay(&replay))
    }
}

/// The start of the error a replay's inputs give past `MAX_RUN_TICKS`.
const TOO_MANY_TICKS: &str = "more than MAX_RUN_TICKS inputs";

/// A replay's inputs, refused as soon as they pass `MAX_RUN_TICKS`.
fn at_most_max_ticks<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Inputs>, D::Error> {
    struct Bounded;
    impl<'de> serde::de::Visitor<'de> for Bounded {
        type Value = Vec<Inputs>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an array of inputs")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Vec<Inputs>, A::Error> {
            let mut inputs = Vec::new();
            while let Some(input) = seq.next_element()? {
                if inputs.len() == MAX_RUN_TICKS as usize {
                    return Err(serde::de::Error::custom(TOO_MANY_TICKS));
                }
                inputs.push(input);
            }
            Ok(inputs)
        }
    }
    d.deserialize_seq(Bounded)
}

/// The JSON form of a run: its inputs as `[count, input]` runs of equal ticks, so held keys cost one entry.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    game: String,
    config: serde_json::Value,
    seed: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    launch: Option<LaunchContext>,
    inputs: Vec<(u32, Inputs)>,
}

impl MomentRun {
    pub fn from_replay(replay: &GameReplay) -> MomentRun {
        MomentRun {
            game: replay.game.clone(),
            config: replay.config.clone(),
            seed: replay.seed,
            launch: replay.launch.clone(),
            inputs: replay.inputs.clone(),
        }
    }

    /// The run's compact JSON.
    pub fn to_json(&self) -> String {
        let mut inputs: Vec<(u32, Inputs)> = Vec::new();
        for input in &self.inputs {
            match inputs.last_mut() {
                Some((count, last)) if last == input && *count < u32::MAX => *count += 1,
                _ => inputs.push((1, *input)),
            }
        }
        let wire = Wire {
            game: self.game.clone(),
            config: self.config.clone(),
            seed: self.seed,
            launch: self.launch.clone(),
            inputs,
        };
        serde_json::to_string(&wire).unwrap_or_default()
    }

    /// Reads a run's JSON, or a full game replay's, refusing more than [`MAX_FILE_BYTES`] or [`MAX_RUN_TICKS`].
    pub fn from_json(text: &str) -> Result<MomentRun, MomentError> {
        if text.len() > MAX_FILE_BYTES {
            return Err(MomentError::TooLarge {
                what: "replay file",
                limit: MAX_FILE_BYTES,
            });
        }
        let too_long = MomentError::TooLarge {
            what: "run",
            limit: MAX_RUN_TICKS as usize,
        };
        let wire = match serde_json::from_str::<Wire>(text) {
            Ok(wire) => wire,
            Err(e) => {
                return match serde_json::from_str::<ReplayRun>(text) {
                    Ok(replay) => replay.into_run(),
                    Err(r) if r.to_string().starts_with(TOO_MANY_TICKS) => Err(too_long),
                    Err(_) => Err(malformed(e.to_string())),
                };
            }
        };
        let mut total = 0u32;
        for (count, _) in &wire.inputs {
            if *count == 0 {
                return Err(malformed("an input run of zero ticks"));
            }
            total = total.saturating_add(*count);
            if total > MAX_RUN_TICKS {
                return Err(too_long);
            }
        }
        let mut inputs = Vec::with_capacity(total as usize);
        for (count, input) in wire.inputs {
            inputs.extend(std::iter::repeat_n(input, count as usize));
        }
        Ok(MomentRun {
            game: wire.game,
            config: wire.config,
            seed: wire.seed,
            launch: wire.launch,
            inputs,
        })
    }

    /// The last tick a moment of this run can open at.
    pub fn last_tick(&self) -> u32 {
        u32::try_from(self.inputs.len()).unwrap_or(u32::MAX)
    }
}

/// DEFLATE then base64url: the `run` value of a link for `bytes`.
pub fn pack(bytes: &[u8]) -> String {
    b64::encode(&miniz_oxide::deflate::compress_to_vec(bytes, 9))
}

/// The bytes of a `run` value, refusing anything that inflates past [`MAX_RUN_BYTES`].
pub fn unpack(text: &str) -> Result<Vec<u8>, MomentError> {
    let deflated = b64::decode(text).ok_or_else(|| malformed("run is not base64url"))?;
    miniz_oxide::inflate::decompress_to_vec_with_limit(&deflated, MAX_RUN_BYTES).map_err(
        |e| match e.status {
            miniz_oxide::inflate::TINFLStatus::HasMoreOutput => MomentError::TooLarge {
                what: "inflated run",
                limit: MAX_RUN_BYTES,
            },
            _ => malformed("run is not valid DEFLATE"),
        },
    )
}

/// Where a moment's run is: in the link, or in a file the link names.
#[derive(Clone, Debug, PartialEq)]
pub enum MomentSource {
    Run(MomentRun),
    File(String),
}

/// A run, the tick to open it at, and the claimed hash of the state after its last input.
#[derive(Clone, Debug, PartialEq)]
pub struct MomentLink {
    pub tick: u32,
    pub end: StateHash,
    pub source: MomentSource,
}

impl MomentLink {
    /// The link's fragment, without the `#`.
    pub fn to_fragment(&self) -> Result<String, MomentError> {
        let head = format!("moment=1&tick={}&end={}", self.tick, self.end.to_hex());
        let text = match &self.source {
            MomentSource::File(reference) => {
                check_reference(reference)?;
                format!("{head}&file={reference}")
            }
            MomentSource::Run(run) => {
                if run.launch.as_ref().is_some_and(|l| l.profile.is_some()) {
                    return Err(MomentError::PersonalData);
                }
                if run.inputs.len() > MAX_RUN_TICKS as usize {
                    return Err(MomentError::TooLarge {
                        what: "run",
                        limit: MAX_RUN_TICKS as usize,
                    });
                }
                check_tick(self.tick, run)?;
                format!("{head}&run={}", pack(run.to_json().as_bytes()))
            }
        };
        if text.len() > MAX_LINK_CHARS {
            return Err(MomentError::TooLarge {
                what: "link",
                limit: MAX_LINK_CHARS,
            });
        }
        Ok(text)
    }

    /// Reads a link fragment, with or without its `#`.
    pub fn parse(fragment: &str) -> Result<MomentLink, MomentError> {
        let text = fragment.strip_prefix('#').unwrap_or(fragment);
        if text.len() > MAX_LINK_CHARS {
            return Err(MomentError::TooLarge {
                what: "link",
                limit: MAX_LINK_CHARS,
            });
        }
        let mut parts = text
            .split('&')
            .map(|p| p.split_once('=').unwrap_or((p, "")));
        let mut next = |key: &str| match parts.next() {
            Some((k, v)) if k == key => Ok(v),
            _ => Err(malformed(format!("expected {key}"))),
        };
        if next("moment").map_err(|_| MomentError::Version)? != "1" {
            return Err(MomentError::Version);
        }
        let tick = next("tick")?;
        let canonical = !tick.is_empty()
            && tick.bytes().all(|b| b.is_ascii_digit())
            && (tick == "0" || !tick.starts_with('0'));
        let tick: u32 = match canonical {
            true => tick
                .parse()
                .map_err(|_| malformed("tick is out of range"))?,
            false => return Err(malformed("tick is not a plain number")),
        };
        let end = next("end")?;
        let end = match end.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            true => StateHash::from_hex(end),
            false => None,
        }
        .ok_or_else(|| malformed("end is not 16 lowercase hex digits"))?;
        let source = match parts.next() {
            Some(("run", value)) => {
                let bytes = unpack(value)?;
                let json = std::str::from_utf8(&bytes).map_err(|_| malformed("run is not text"))?;
                let run = MomentRun::from_json(json)?;
                check_tick(tick, &run)?;
                MomentSource::Run(run)
            }
            Some(("file", reference)) => {
                check_reference(reference)?;
                MomentSource::File(reference.to_string())
            }
            _ => return Err(malformed("expected run or file")),
        };
        if parts.next().is_some() {
            return Err(malformed("unexpected text after the run"));
        }
        Ok(MomentLink { tick, end, source })
    }
}

/// `PastEnd` when `tick` is past the run's last tick.
pub fn check_tick(tick: u32, run: &MomentRun) -> Result<(), MomentError> {
    match tick > run.last_tick() {
        true => Err(MomentError::PastEnd {
            tick,
            last: run.last_tick(),
        }),
        false => Ok(()),
    }
}

/// A file reference is 1 to [`MAX_REFERENCE_CHARS`] characters of `a-z`, `0-9`, `.`, `_` and `-`, ending in
/// `.json` and not starting with `.`: never a path, a scheme or another origin.
pub fn check_reference(reference: &str) -> Result<(), MomentError> {
    let bad = |why: &str| Err(MomentError::Reference(format!("{reference:?}: {why}")));
    if reference.len() > MAX_REFERENCE_CHARS {
        return bad("too long");
    }
    if !reference
        .bytes()
        .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'))
    {
        return bad("only a-z, 0-9, '.', '_' and '-' are allowed");
    }
    if reference.starts_with('.') || !reference.ends_with(".json") || reference.len() <= 5 {
        return bad("must be a name ending in .json");
    }
    Ok(())
}
