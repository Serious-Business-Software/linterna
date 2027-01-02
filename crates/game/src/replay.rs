//! Game replays: a config, a seed and the inputs, with the hash and events of every tick.

use crate::launch::LaunchContext;
use crate::prelude::*;
use crate::session::{Session, SessionError};
use crate::{Event, EventPositions, EventPositions3d, Game, Inputs};
use alloc::collections::BTreeMap;
use content::{ContentLibrary, ContentManifest};
use fixed::StateHash;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The version of a replay without a launch context.
pub const GAME_REPLAY_VERSION: u32 = 1;
/// The version of a replay with a launch context (E4).
pub const GAME_REPLAY_LAUNCH_VERSION: u32 = 2;
/// The version of a replay with content packs, with or without a launch context (mods and runtime content, rule 15).
pub const GAME_REPLAY_CONTENT_VERSION: u32 = 3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameReplay {
    pub version: u32,
    pub game: String,
    pub config: serde_json::Value,
    pub seed: u32,
    pub inputs: Vec<Inputs>,
    pub hashes: Vec<String>,
    pub events: Vec<Vec<EventRecord>>,
    /// Optional presentation positions keyed by the zero-based input tick.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub event_positions: BTreeMap<u32, EventPositions>,
    /// Optional 3D presentation positions keyed by the zero-based input tick.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub event_positions_3d: BTreeMap<u32, EventPositions3d>,
    /// The launch context the session started with (version 2 only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<LaunchContext>,
    /// The content packs the session ran with, in load order (version 3 only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentManifest>,
}

/// Version 1 without a launch context, version 2 with one, or version 3 with content holding at least one pack (with
/// or without a launch context); anything else is `SessionError::Version`.
pub fn supported_version(r: &GameReplay) -> Result<(), SessionError> {
    let content = r.content.as_ref().map(|c| !c.packs.is_empty());
    match (r.version, r.launch.is_some(), content) {
        (GAME_REPLAY_VERSION, false, None)
        | (GAME_REPLAY_LAUNCH_VERSION, true, None)
        | (GAME_REPLAY_CONTENT_VERSION, _, Some(true)) => Ok(()),
        (version, _, _) => Err(SessionError::Version(version)),
    }
}

/// An `Event` as stored in a replay file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EventRecord {
    pub kind: String,
    pub id: u32,
    pub value: i32,
}

impl From<&Event> for EventRecord {
    fn from(e: &Event) -> EventRecord {
        EventRecord {
            kind: e.kind.to_string(),
            id: e.id,
            value: e.value,
        }
    }
}

impl PartialEq<EventRecord> for Event {
    fn eq(&self, o: &EventRecord) -> bool {
        self.kind == o.kind && self.id == o.id && self.value == o.value
    }
}

/// The first tick (0-based, the tick whose inputs were just applied) where a re-run differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameDivergence {
    pub tick: u32,
    /// `"hash"` or `"events"`.
    pub what: &'static str,
}

pub fn load_game_replay(json: &str) -> Result<GameReplay, SessionError> {
    serde_json::from_str(json).map_err(|e| SessionError::Parse(e.to_string()))
}

/// Re-runs the replay from tick 0 and reports the first tick whose hash or events differ. Never
/// panics on a malformed replay: a wrong game, version, config, hash or array length is an error.
pub fn verify<G: Game>(r: &GameReplay) -> Result<Option<GameDivergence>, SessionError> {
    Ok(verify_detailed::<G>(r)?.map(GameDivergence::from))
}

/// [`verify`] for a replay with content, whose packs are resolved in `library` (rule 13).
pub fn verify_in<G: Game>(
    r: &GameReplay,
    library: &ContentLibrary,
) -> Result<Option<GameDivergence>, SessionError> {
    Ok(verify_detailed_in::<G>(r, library)?.map(GameDivergence::from))
}

/// First difference for test runners. Both indices are zero-based. The tick identifies
/// the input just applied. The report omits the inputs, state and event payloads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "what", rename_all = "lowercase")]
pub enum ReplayMismatch {
    /// Recorded and computed state hashes as 16 hex digits.
    Hash {
        tick: u32,
        expected: String,
        actual: String,
    },
    /// First unequal event or the length of the shorter list if one is a prefix.
    Events { tick: u32, index: usize },
}

impl From<ReplayMismatch> for GameDivergence {
    fn from(detail: ReplayMismatch) -> Self {
        match detail {
            ReplayMismatch::Hash { tick, .. } => Self { tick, what: "hash" },
            ReplayMismatch::Events { tick, .. } => Self {
                tick,
                what: "events",
            },
        }
    }
}

/// Like [`verify`], with a serializable diagnostic on divergence. A hash
/// difference takes precedence over an event difference at the same tick.
pub fn verify_detailed<G: Game>(r: &GameReplay) -> Result<Option<ReplayMismatch>, SessionError> {
    verify_with(r, |r| Session::<G>::from_replay(r, u32::MAX))
}

/// Like [`verify_detailed`], resolving the recording's content packs in `library`.
pub fn verify_detailed_in<G: Game>(
    r: &GameReplay,
    library: &ContentLibrary,
) -> Result<Option<ReplayMismatch>, SessionError> {
    verify_with(r, |r| Session::<G>::from_replay_in(r, library, u32::MAX))
}

fn verify_with<G: Game>(
    r: &GameReplay,
    start: impl FnOnce(&GameReplay) -> Result<Session<G>, SessionError>,
) -> Result<Option<ReplayMismatch>, SessionError> {
    if r.game != G::NAME {
        return Err(SessionError::WrongGame {
            expected: G::NAME.to_string(),
            found: r.game.clone(),
        });
    }
    supported_version(r)?;
    if r.hashes.len() != r.inputs.len() || r.events.len() != r.inputs.len() {
        return Err(SessionError::Parse(
            "inputs, hashes and events have different lengths".to_string(),
        ));
    }
    let mut session = start(r)?;
    for (t, input) in r.inputs.iter().enumerate() {
        let expected = StateHash::from_hex(&r.hashes[t])
            .ok_or_else(|| SessionError::Parse(format!("hashes[{t}] is not 16 hex digits")))?;
        let tick = t as u32;
        let actual = session.step(input);
        if actual != expected {
            return Ok(Some(ReplayMismatch::Hash {
                tick,
                expected: expected.to_hex(),
                actual: actual.to_hex(),
            }));
        }
        let recorded = &r.events[t];
        let observed = session.events();
        let index = observed
            .iter()
            .zip(recorded)
            .take_while(|(a, b)| a == b)
            .count();
        if index != observed.len() || index != recorded.len() {
            return Ok(Some(ReplayMismatch::Events { tick, index }));
        }
    }
    Ok(None)
}
