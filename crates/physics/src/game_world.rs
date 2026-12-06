//! The game-facing seam: a game owns one [`PhysicsWorld`], sends one batch per tick, reads committed
//! results, and keeps the world's checkpoint in its serializable game state.

use crate::*;
use game::StateHasher;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A lossless, versioned save of one world: the pinned backend identity, its validated profile and
/// the backend's own checkpoint bytes. Restoring validates every byte before replacing live state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicsCheckpoint {
    pub id: BackendId,
    pub config: PhysicsConfig,
    pub bytes: Vec<u8>,
}

/// A world plus the factory that created it, so a game state clone rebuilds the backend from the
/// checkpoint. Reads observe only the committed tick, and a rejected batch changes nothing.
pub struct PhysicsWorld {
    id: BackendId,
    config: PhysicsConfig,
    factory: Arc<dyn PhysicsFactory>,
    backend: Box<dyn PhysicsBackend>,
    tick: u64,
}

impl PhysicsWorld {
    /// Creates the exact registered identity at tick 0. A factory that hands back another identity is
    /// rejected, so a game never records a backend it did not select.
    pub fn new(
        factory: Arc<dyn PhysicsFactory>,
        id: BackendId,
        config: PhysicsConfig,
    ) -> Result<PhysicsWorld, PhysicsError> {
        let config = config.validate()?;
        let backend = factory.create(&id, &config)?;
        if backend.id() != &id {
            return Err(PhysicsError::UnsupportedBackend(id));
        }
        let tick = decode_checkpoint(&id, &config, &backend.snapshot())?.tick;
        Ok(PhysicsWorld {
            id,
            config,
            factory,
            backend,
            tick,
        })
    }

    /// Rebuilds a world from a saved checkpoint, validating identity, profile and payload.
    pub fn from_checkpoint(
        factory: Arc<dyn PhysicsFactory>,
        checkpoint: &PhysicsCheckpoint,
    ) -> Result<PhysicsWorld, PhysicsError> {
        let mut world =
            PhysicsWorld::new(factory, checkpoint.id.clone(), checkpoint.config.clone())?;
        world.restore(checkpoint)?;
        Ok(world)
    }

    pub fn id(&self) -> &BackendId {
        &self.id
    }

    pub fn config(&self) -> &PhysicsConfig {
        &self.config
    }

    /// The committed tick. A rejected batch leaves it unchanged.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Applies one ordered batch and returns the committed tick's results.
    pub fn step(&mut self, commands: &[PhysicsCommand]) -> Result<TickResult, PhysicsError> {
        let result = self.backend.step(commands)?;
        self.tick = result.tick;
        Ok(result)
    }

    pub fn body(&self, id: BodyId) -> Option<BodyState> {
        self.backend.body(id)
    }

    pub fn topology(&self) -> Option<&CommandState> {
        self.backend.topology()
    }

    pub fn raycast(
        &self,
        start: WorldPos,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<Hit>, PhysicsError> {
        self.backend.raycast(start, delta, filter)
    }

    pub fn shape_cast(
        &self,
        shape: &ConvexShape,
        start: Pose,
        delta: Vec2Fx,
        filter: QueryFilter,
    ) -> Result<Option<Hit>, PhysicsError> {
        self.backend.shape_cast(shape, start, delta, filter)
    }

    /// The backend's committed, versioned state bytes.
    pub fn snapshot(&self) -> Vec<u8> {
        self.backend.snapshot()
    }

    pub fn checkpoint(&self) -> PhysicsCheckpoint {
        PhysicsCheckpoint {
            id: self.id.clone(),
            config: self.config.clone(),
            bytes: self.snapshot(),
        }
    }

    /// Number of joint and contact warm rows in the restored solver, for checkpoint parity checks.
    pub fn warm_row_counts(&self) -> (u32, u32) {
        self.backend.warm_row_counts()
    }

    /// The canonical checkpoint digest: the same domain-tagged bytes every game folds into its hash.
    pub fn state_hash(&self) -> StateHash {
        hash_checkpoint(&self.snapshot())
    }

    /// Folds the checkpoint digest into a game's ordered state hash.
    pub fn hash_into(&self, hasher: &mut StateHasher) {
        let hash = self.state_hash();
        hasher.write_u32(hash.a);
        hasher.write_u32(hash.b);
    }

    /// Restores a checkpoint only when its identity and profile match this world. Bad bytes leave the
    /// committed tick and state untouched.
    pub fn restore(&mut self, checkpoint: &PhysicsCheckpoint) -> Result<(), PhysicsError> {
        if checkpoint.id != self.id || checkpoint.config != self.config {
            return Err(PhysicsError::IncompatibleCheckpoint);
        }
        let decoded = decode_checkpoint(&self.id, &self.config, &checkpoint.bytes)?;
        self.backend.restore(&checkpoint.bytes)?;
        self.tick = decoded.tick;
        Ok(())
    }

    pub fn debug_draw(&self, flags: DebugFlags, sink: &mut dyn DebugSink) {
        self.backend.debug_draw(flags, sink);
    }
}

impl Clone for PhysicsWorld {
    /// A game state clone is a checkpoint restore into a fresh world of the same identity, matching
    /// the contract's rule that `Game::State: Clone` preserves the full backend state.
    fn clone(&self) -> PhysicsWorld {
        let mut backend = self
            .factory
            .create(&self.id, &self.config)
            .expect("the factory that built this world creates it again");
        backend
            .restore(&self.snapshot())
            .expect("a committed world snapshots and restores losslessly");
        PhysicsWorld {
            id: self.id.clone(),
            config: self.config.clone(),
            factory: Arc::clone(&self.factory),
            backend,
            tick: self.tick,
        }
    }
}

impl Serialize for PhysicsWorld {
    /// Saving a game state saves the full checkpoint, not a public projection.
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.checkpoint().serialize(serializer)
    }
}
