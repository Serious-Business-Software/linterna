//! Game replays: a config, a seed and the inputs, with the hash and events of every tick.

use crate::session::{Session, SessionError};
use crate::{Event, EventPositions, Game, Inputs};
use fixed::StateHash;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const GAME_REPLAY_VERSION: u32 = 1;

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
    if r.game != G::NAME {
        return Err(SessionError::WrongGame {
            expected: G::NAME.to_string(),
            found: r.game.clone(),
        });
    }
    if r.version != GAME_REPLAY_VERSION {
        return Err(SessionError::Version(r.version));
    }
    if r.hashes.len() != r.inputs.len() || r.events.len() != r.inputs.len() {
        return Err(SessionError::Parse(
            "inputs, hashes and events have different lengths".to_string(),
        ));
    }
    let mut session = Session::<G>::from_json(r.config.clone(), r.seed, u32::MAX)?;
    for (t, input) in r.inputs.iter().enumerate() {
        let expected = StateHash::from_hex(&r.hashes[t])
            .ok_or_else(|| SessionError::Parse(format!("hashes[{t}] is not 16 hex digits")))?;
        let tick = t as u32;
        if session.step(input) != expected {
            return Ok(Some(GameDivergence { tick, what: "hash" }));
        }
        if !session.events().iter().eq(r.events[t].iter()) {
            return Ok(Some(GameDivergence {
                tick,
                what: "events",
            }));
        }
    }
    Ok(None)
}
