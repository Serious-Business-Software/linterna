//! Replay-based saves for the whole shell, including its menu transitions.

use super::Shell;
use crate::session::{Session, SessionError};
use crate::{ConfigError, Game, Inputs, StateHasher};
use fixed::StateHash;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

/// Enough to replay a shell from its title screen and verify the saved state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveSlot {
    pub game: String,
    pub seed: u32,
    pub config: Value,
    pub inputs: Vec<Inputs>,
    pub tick: u32,
    pub hash: String,
}

const CHUNK_TICKS: usize = 256;

/// Session snapshots share completed chunks and copy only the current input buffer.
#[derive(Clone)]
pub(super) struct SaveHistory {
    seed: u32,
    config: Arc<Value>,
    chunks: Vec<Arc<[Inputs]>>,
    pending: Vec<Inputs>,
}

impl SaveHistory {
    pub(super) fn new<G: Game>(config: &G::Config, seed: u32) -> Result<Self, ConfigError> {
        let config = serde_json::to_value(config).map_err(|err| ConfigError::Invalid {
            field: "config".into(),
            problem: err.to_string(),
        })?;
        Ok(Self {
            seed,
            config: Arc::new(config),
            chunks: Vec::new(),
            pending: Vec::new(),
        })
    }

    pub(super) fn push(&mut self, inputs: Inputs) {
        self.pending.push(inputs);
        if self.pending.len() == CHUNK_TICKS {
            self.chunks.push(std::mem::take(&mut self.pending).into());
        }
    }

    fn inputs(&self) -> Vec<Inputs> {
        let mut inputs = Vec::with_capacity(self.chunks.len() * CHUNK_TICKS + self.pending.len());
        for chunk in &self.chunks {
            inputs.extend_from_slice(chunk);
        }
        inputs.extend_from_slice(&self.pending);
        inputs
    }
}

impl<G: Game> Shell<G> {
    /// Records the shell at its current tick. After seeking, the slot ends at the seek position.
    pub fn save(&self) -> SaveSlot {
        let mut hasher = StateHasher::new();
        Self::hash(self, &mut hasher);
        let inputs = self.history.inputs();
        SaveSlot {
            game: G::NAME.to_owned(),
            seed: self.history.seed,
            config: (*self.history.config).clone(),
            tick: inputs.len() as u32,
            inputs,
            hash: hasher.finish().to_hex(),
        }
    }

    /// Loads and verifies a saved shell by replaying from its title screen.
    pub fn load(slot: SaveSlot) -> Result<Self, SessionError> {
        Self::load_session(slot, u32::MAX).map(Session::into_state)
    }

    /// Loads into a session that can continue ticking and seeking from the restored history.
    pub fn load_session(
        slot: SaveSlot,
        snapshot_every: u32,
    ) -> Result<Session<Self>, SessionError> {
        if slot.game != G::NAME {
            return Err(SessionError::WrongGame {
                expected: G::NAME.to_owned(),
                found: slot.game,
            });
        }
        if slot.inputs.len() != slot.tick as usize {
            return Err(SessionError::Parse(format!(
                "save tick {} does not match {} recorded inputs",
                slot.tick,
                slot.inputs.len()
            )));
        }
        let expected = StateHash::from_hex(&slot.hash)
            .ok_or_else(|| SessionError::Parse("save hash is not 16 hex digits".into()))?;
        let mut session = Session::<Self>::from_json(slot.config, slot.seed, snapshot_every)?;
        for input in &slot.inputs {
            session.step(input);
        }
        let actual = session.hash();
        if actual != expected {
            return Err(SessionError::Parse(format!(
                "save hash at tick {} differs: expected {}, got {}",
                slot.tick,
                expected.to_hex(),
                actual.to_hex()
            )));
        }
        Ok(session)
    }
}
