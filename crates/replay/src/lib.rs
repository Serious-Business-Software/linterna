#![forbid(unsafe_code)]
//! Recording, loading and verifying replays: a scenario, the inputs applied each tick and the
//! state hash after each one.

use fixed::StateHash;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sim::{Scenario, ScenarioError, Simulator};

pub const VERSION: u32 = 1;

/// `hashes[t]` is the state hash after applying `inputs[t]` to tick `t`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Replay {
    pub version: u32,
    pub scenario: Scenario,
    pub inputs: Vec<[i8; 2]>,
    pub hashes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    pub tick: u32,
    pub expected: String,
    pub actual: String,
}

fn bad<T>(path: &str, message: impl Into<String>) -> Result<T, ScenarioError> {
    Err(ScenarioError {
        path: path.to_string(),
        message: message.into(),
    })
}

/// Runs `ticks` ticks of `scenario` on `sim` (which must be fresh) and records them.
pub fn record(scenario: &Scenario, sim: &mut dyn Simulator, ticks: u32) -> Replay {
    let (mut inputs, mut hashes) = (Vec::new(), Vec::new());
    for _ in 0..ticks {
        let input = scenario.input_at(sim.tick_index());
        inputs.push(input);
        hashes.push(sim.tick(input).to_hex());
    }
    Replay {
        version: VERSION,
        scenario: scenario.clone(),
        inputs,
        hashes,
    }
}

/// Parses a replay and checks the version, the embedded scenario, the lengths and every hash.
pub fn load_replay(json: &str) -> Result<Replay, ScenarioError> {
    let r: Replay = serde_json::from_str(json).map_err(|e| ScenarioError {
        path: "$".to_string(),
        message: format!("{} (line {}, column {})", e, e.line(), e.column()),
    })?;
    if r.version != VERSION {
        return bad(
            "$.version",
            format!("{} is not supported, expected {VERSION}", r.version),
        );
    }
    if let Err(e) = r.scenario.validate() {
        return bad(&format!("$.scenario.{}", e.path), e.message);
    }
    if r.inputs.len() != r.hashes.len() {
        return bad(
            "$.inputs",
            format!("{} inputs but {} hashes", r.inputs.len(), r.hashes.len()),
        );
    }
    if let Some(i) = r
        .hashes
        .iter()
        .position(|h| StateHash::from_hex(h).is_none())
    {
        return bad(&format!("$.hashes[{i}]"), "not sixteen hex digits");
    }
    Ok(r)
}

/// Why a replay could not be verified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyError {
    /// The simulator is not at tick 0, so the replay cannot start from its state.
    NotFresh { tick: u32 },
    /// `hashes[index]` is not sixteen hex digits.
    BadHash { index: usize },
}

/// Replays the inputs on a fresh `sim` (tick 0) and reports the first tick whose hash differs.
/// Hashes are compared as values, so upper and lower case hex both match.
pub fn verify(replay: &Replay, sim: &mut dyn Simulator) -> Result<Option<Divergence>, VerifyError> {
    if sim.tick_index() != 0 {
        return Err(VerifyError::NotFresh {
            tick: sim.tick_index(),
        });
    }
    for (t, (input, text)) in replay.inputs.iter().zip(&replay.hashes).enumerate() {
        let expected = StateHash::from_hex(text).ok_or(VerifyError::BadHash { index: t })?;
        let actual = sim.tick(*input);
        if actual != expected {
            return Ok(Some(Divergence {
                tick: t as u32,
                expected: expected.to_hex(),
                actual: actual.to_hex(),
            }));
        }
    }
    Ok(None)
}

/// First differing index, or the shorter length when one is a prefix of the other.
pub fn first_divergence(a: &[StateHash], b: &[StateHash]) -> Option<u32> {
    let n = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    (n < a.len() || n < b.len()).then_some(n as u32)
}
