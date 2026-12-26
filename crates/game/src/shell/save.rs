//! Replay-based saves for the whole shell, including its menu transitions.

use super::Shell;
use crate::prelude::*;
use crate::session::{Session, SessionError};
use crate::{ConfigError, Game, Inputs, StateHasher};
use alloc::sync::Arc;
use content::{ContentLibrary, ContentManifest, ContentSet, Limits, Mismatch};
use fixed::StateHash;
use serde::{Deserialize, Serialize};
use serde_json::Value;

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
    /// The content packs the shell ran with (mods and runtime content, rule 16a), written only when there are some,
    /// so an older reader refuses such a slot as an unknown field and a slot without content is unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentManifest>,
}

impl SaveSlot {
    /// Parses a replay-based save slot from JSON text.
    pub fn from_json(json: &str) -> Result<Self, SessionError> {
        serde_json::from_str(json).map_err(|e| SessionError::Parse(e.to_string()))
    }

    /// Serializes this save slot to JSON text.
    pub fn to_json(&self) -> Result<String, SessionError> {
        serde_json::to_string(self).map_err(|e| SessionError::Parse(e.to_string()))
    }
}

const CHUNK_TICKS: usize = 256;

/// Chunked input buffer so cloning shell snapshots shares completed chunks.
#[derive(Clone, Default)]
pub(super) struct InputLog {
    chunks: Vec<Arc<[Inputs]>>,
    pending: Vec<Inputs>,
}

impl InputLog {
    pub(super) fn push(&mut self, inputs: Inputs) {
        self.pending.push(inputs);
        if self.pending.len() == CHUNK_TICKS {
            self.chunks.push(core::mem::take(&mut self.pending).into());
        }
    }

    pub(super) fn clear(&mut self) {
        self.chunks.clear();
        self.pending.clear();
    }

    pub(super) fn len(&self) -> usize {
        self.chunks.len() * CHUNK_TICKS + self.pending.len()
    }

    pub(super) fn get(&self, index: u32) -> Option<Inputs> {
        let index = index as usize;
        let chunk = index / CHUNK_TICKS;
        let offset = index % CHUNK_TICKS;
        if chunk < self.chunks.len() {
            Some(self.chunks[chunk][offset])
        } else {
            self.pending.get(offset).copied()
        }
    }

    pub(super) fn to_vec(&self) -> Vec<Inputs> {
        let mut inputs = Vec::with_capacity(self.len());
        for chunk in &self.chunks {
            inputs.extend_from_slice(chunk);
        }
        inputs.extend_from_slice(&self.pending);
        inputs
    }
}

/// Session snapshots share completed chunks and copy only the current input buffer.
#[derive(Clone)]
pub(super) struct SaveHistory {
    seed: u32,
    config: Arc<Value>,
    log: InputLog,
    /// The session's content manifest when it has packs; never serialized or hashed, like the seed and config.
    content: Option<Arc<ContentManifest>>,
}

impl SaveHistory {
    pub(super) fn new<G: Game>(config: &G::Config, seed: u32) -> Result<Self, ConfigError> {
        Self::with_content::<G>(config, seed, ContentSet::empty_ref())
    }

    pub(super) fn with_content<G: Game>(
        config: &G::Config,
        seed: u32,
        content: &ContentSet,
    ) -> Result<Self, ConfigError> {
        let config = serde_json::to_value(config).map_err(|err| ConfigError::Invalid {
            field: "config".into(),
            problem: err.to_string(),
        })?;
        Ok(Self {
            seed,
            config: Arc::new(config),
            log: InputLog::default(),
            content: (!content.is_empty()).then(|| Arc::new(content.manifest())),
        })
    }

    pub(super) fn config_value(&self) -> &Value {
        &self.config
    }

    /// Takes `config` for later runs; `false` if it cannot be written as JSON.
    pub(super) fn set_config<G: Game>(&mut self, config: &G::Config) -> bool {
        let json = serde_json::to_value(config).map(Arc::new);
        json.map(|json| self.config = json).is_ok()
    }

    pub(super) fn push(&mut self, inputs: Inputs) {
        self.log.push(inputs);
    }

    fn inputs(&self) -> Vec<Inputs> {
        self.log.to_vec()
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
            content: self.history.content.as_deref().cloned(),
        }
    }

    /// Loads and verifies a saved shell by replaying from its title screen. A slot with content is refused.
    pub fn load(slot: SaveSlot) -> Result<Self, SessionError> {
        Self::load_session(slot, u32::MAX).map(Session::into_state)
    }

    /// Loads into a session that can continue ticking and seeking from the restored history. A slot with content
    /// is refused with the needs-content error; [`Shell::load_session_in`] resolves it.
    pub fn load_session(
        slot: SaveSlot,
        snapshot_every: u32,
    ) -> Result<Session<Self>, SessionError> {
        if let Some(first) = slot.content.as_ref().and_then(|c| c.packs.first()) {
            return Err(SessionError::Content(Mismatch::Missing {
                id: first.id.clone(),
                version: first.version.clone(),
                hash: first.hash.clone(),
            }));
        }
        Self::load_with(slot, ContentSet::empty(), snapshot_every)
    }

    /// [`Shell::load_session`] for a slot with content, whose packs are resolved in `library` (rule 13).
    pub fn load_session_in(
        slot: SaveSlot,
        library: &ContentLibrary,
        snapshot_every: u32,
    ) -> Result<Session<Self>, SessionError> {
        let content = match &slot.content {
            Some(manifest) => library
                .resolve(G::NAME, manifest, &Limits::DEFAULT)
                .map_err(SessionError::Content)?,
            None => ContentSet::empty(),
        };
        Self::load_with(slot, content, snapshot_every)
    }

    fn load_with(
        slot: SaveSlot,
        content: ContentSet,
        snapshot_every: u32,
    ) -> Result<Session<Self>, SessionError> {
        if slot.content.as_ref().is_some_and(|c| c.packs.is_empty()) {
            return Err(SessionError::Parse(
                "the save names content but no packs".into(),
            ));
        }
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
        let mut session =
            Session::<Self>::from_json_in(slot.config, slot.seed, None, content, snapshot_every)?;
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
