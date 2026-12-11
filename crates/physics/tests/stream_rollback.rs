//! Test 44 (shapes and maps contract, fixed rule 14): a streamed game state (residency, stream
//! state, a chunk vault, a based map and layer, and physics with parked bodies) cloned or saved and
//! restored mid-stream continues exactly like the original, edits included, and a branched input
//! replays identically from either copy.

use game::{HashState, StateHasher};
use physics::shapes::{ShapeColliderSettings, ShapePolicy};
use physics::stream::*;
use physics::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use world::shapes::{ShapeBase, ShapeClass, ShapeFlags, ShapeLayer};
use world::stream::{ChunkVault, Focus, FocusId, Residency, StreamConfig};
use world::{Chunk, ChunkCoord, Tile, TileBase, TileMap};

struct NoShapes;

impl ShapePolicy for NoShapes {
    fn collider(&self, _: ShapeClass, _: ShapeFlags) -> Option<ShapeColliderSettings> {
        None
    }
}

const SOLID: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

/// The base: a floor row at y = -1 from chunk -40 to chunk 39, and a pillar in chunk (3, 0).
fn base() -> Arc<TileBase> {
    let mut chunks = BTreeMap::new();
    for x in -40..40 {
        let mut chunk = Chunk::filled(Tile::EMPTY);
        (0..16).for_each(|i| _ = chunk.set([i, 15], SOLID));
        chunks.insert(ChunkCoord { x, y: -1 }, chunk);
    }
    let mut pillar = Chunk::filled(Tile::EMPTY);
    (0..6).for_each(|y| _ = pillar.set([4, 15 - y], SOLID));
    chunks.insert(ChunkCoord { x: 3, y: 0 }, pillar);
    Arc::new(TileBase::new(chunks).unwrap())
}

fn shape_base() -> Arc<ShapeBase> {
    Arc::new(ShapeBase::new(Vec::new()).unwrap())
}

/// One tick's input: where the focus is (a chunk column) and which tiles flip.
#[derive(Clone)]
struct Input {
    focus: i32,
    load: u8,
    flips: Vec<TileCoord>,
}

#[derive(Clone)]
struct Game {
    world: PhysicsWorld,
    residency: Residency,
    stream: StreamState,
    /// Ticks each chunk spent resident, kept while it is unloaded.
    vault: ChunkVault<u32>,
    resident_ticks: BTreeMap<ChunkCoord, u32>,
    map: TileMap,
    layer: ShapeLayer,
}

fn policy(keep: &BTreeSet<BodyId>) -> StreamPolicy<'_> {
    StreamPolicy {
        tile_layer: 0,
        tiles: ShapeColliderSettings {
            filter: CollisionFilter::ALL,
            material: Material::default(),
        },
        shape_layer: 1,
        shapes: &NoShapes,
        keep,
    }
}

fn crate_commands(id: u64, x: i32, vx: i32) -> [PhysicsCommand; 2] {
    let half = Fx::ONE.div(Fx::from_int(2));
    [
        PhysicsCommand::InsertBody(
            BodyId(id),
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: true,
                },
                pose: Pose {
                    position: WorldPos::from_units(Fx::from_int(x), half),
                    rotation: Angle(0),
                },
                velocity: Velocity {
                    linear: Vec2Fx::new(Fx::from_int(vx), Fx::ZERO),
                    angular: Fx::ZERO,
                },
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                body: BodyId(id),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(half, half),
                }),
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ),
    ]
}

impl Game {
    fn new() -> Game {
        let config = PhysicsConfig::default();
        let stream = StreamConfig {
            max_focuses: 1,
            max_resident: 1_024,
            min_load: 1,
            bounds: Some(stream_bounds(&config)),
        };
        let factory = Arc::new(FixedFactory::default());
        let mut game = Game {
            world: PhysicsWorld::new(factory, fixed_backend_id(), config).unwrap(),
            residency: Residency::new(stream).unwrap(),
            stream: StreamState::default(),
            vault: ChunkVault::new(),
            resident_ticks: BTreeMap::new(),
            map: TileMap::new(7, 1, empty).with_base(base()).unwrap(),
            layer: ShapeLayer::with_base(shape_base()),
        };
        let mut crates = Vec::new();
        for (i, x) in [4, 40, 120, 300].into_iter().enumerate() {
            crates.extend(crate_commands(i as u64 + 1, x, 3 - i as i32 * 2));
        }
        game.advance(
            &Input {
                focus: 0,
                load: 3,
                flips: Vec::new(),
            },
            &crates,
        );
        game
    }

    fn advance(&mut self, input: &Input, extra: &[PhysicsCommand]) {
        for &at in &input.flips {
            let tile = if self.map.get(at).solid {
                Tile::EMPTY
            } else {
                SOLID
            };
            self.map.set(at, tile);
        }
        let keep = BTreeSet::new();
        let policy = policy(&keep);
        let mut game = tile_edit_commands(
            &self.world,
            &policy,
            &self.residency,
            &self.map,
            &input.flips,
        )
        .unwrap();
        game.extend(extra.iter().cloned());
        let at = WorldPos::from_units(Fx::from_int(input.focus * 16 + 8), Fx::from_int(8)).rebase();
        let focuses = BTreeMap::from([(
            FocusId(1),
            Focus {
                at,
                load: input.load,
                keep: input.load + 1,
            },
        )]);
        let plan = self.residency.plan(&focuses).unwrap();
        let batch = stream_commands(
            &self.world,
            &game,
            &plan,
            &self.residency,
            &self.stream,
            &self.map,
            &self.layer,
            &policy,
        )
        .unwrap();
        for chunk in &plan.unloaded {
            let ticks = self.resident_ticks.remove(chunk).unwrap();
            self.vault.put(*chunk, ticks);
        }
        for chunk in &plan.loaded {
            let ticks = self.vault.take(*chunk).unwrap_or(0);
            self.resident_ticks.insert(*chunk, ticks);
        }
        self.resident_ticks.values_mut().for_each(|t| *t += 1);
        game.extend(batch.commands.iter().cloned());
        self.world.step(&game).unwrap();
        batch.commit(&mut self.residency, &mut self.stream).unwrap();
    }

    fn hash(&self) -> StateHash {
        let mut h = StateHasher::new();
        self.world.hash_into(&mut h);
        self.residency.hash(&mut h);
        self.stream.hash(&mut h);
        self.vault.hash(&mut h);
        for (chunk, ticks) in &self.resident_ticks {
            (chunk.x, chunk.y, *ticks).hash(&mut h);
        }
        self.map.hash(&mut h);
        self.layer.hash(&mut h);
        h.finish()
    }

    /// Saves to bytes and text and loads into a fresh game, as a save file would.
    fn save_and_load(&self) -> Game {
        let checkpoint = self.world.checkpoint();
        let residency = serde_json::to_string(&self.residency).unwrap();
        let stream = serde_json::to_string(&self.stream).unwrap();
        let vault = serde_json::to_string(&self.vault).unwrap();
        let ticks: Vec<(ChunkCoord, u32)> =
            self.resident_ticks.iter().map(|(c, t)| (*c, *t)).collect();
        let map = serde_json::to_string(&self.map.based_diff().unwrap()).unwrap();
        let layer = serde_json::to_string(&self.layer.diff()).unwrap();
        let factory = Arc::new(FixedFactory::default());
        let mut world =
            PhysicsWorld::new(factory, fixed_backend_id(), PhysicsConfig::default()).unwrap();
        world.restore(&checkpoint).unwrap();
        Game {
            world,
            residency: serde_json::from_str(&residency).unwrap(),
            stream: serde_json::from_str(&stream).unwrap(),
            vault: serde_json::from_str(&vault).unwrap(),
            resident_ticks: ticks.into_iter().collect(),
            map: TileMap::from_based_diff(serde_json::from_str(&map).unwrap(), base(), 1, empty)
                .unwrap(),
            layer: ShapeLayer::from_diff(serde_json::from_str(&layer).unwrap(), Some(shape_base()))
                .unwrap(),
        }
    }
}

/// The focus walks right to chunk 24 and back, flipping a floor tile now and then.
fn script(tick: u32) -> Input {
    let focus = match tick {
        0..30 => tick as i32 * 4 / 5,
        _ => 24 - (tick as i32 - 30) * 4 / 5,
    };
    let flips = match tick % 7 {
        0 => vec![TileCoord {
            x: focus * 16 + 3,
            y: -1,
        }],
        3 => vec![
            TileCoord { x: 68, y: 2 },
            TileCoord {
                x: focus * 16 - 20,
                y: -1,
            },
        ],
        _ => Vec::new(),
    };
    Input {
        focus,
        load: 3,
        flips,
    }
}

/// The branch digs a hole under the second crate and loads widely enough to simulate the crates
/// near the start, whose grown bounds join them into one group.
fn branch(tick: u32) -> Input {
    let flips = match tick {
        21 => (38..43).map(|x| TileCoord { x, y: -1 }).collect(),
        _ => Vec::new(),
    };
    Input {
        focus: 4,
        load: 8,
        flips,
    }
}

#[test]
fn stream_checkpoints_roll_back_identically() {
    let mut original = Game::new();
    let mut hashes = Vec::new();
    let mut saved = None;
    let mut parked_seen = false;
    for tick in 1..60 {
        if tick == 20 {
            saved = Some(original.clone());
        }
        original.advance(&script(tick), &[]);
        parked_seen |= !original.stream.parked.is_empty();
        hashes.push((tick, original.hash()));
    }
    assert!(parked_seen, "the run parked nothing");
    assert!(!original.vault.is_empty(), "the run unloaded nothing");
    let at_20 = saved.unwrap();
    assert!(
        !at_20.stream.parked.is_empty(),
        "the checkpoint holds no parked body"
    );

    // A clone and a save-and-load from tick 20 both continue exactly like the original.
    let mut cloned = at_20.clone();
    let mut loaded = at_20.save_and_load();
    assert_eq!(loaded.hash(), at_20.hash());
    for &(tick, hash) in hashes.iter().filter(|(tick, _)| *tick >= 20) {
        cloned.advance(&script(tick), &[]);
        loaded.advance(&script(tick), &[]);
        assert_eq!((cloned.hash(), loaded.hash()), (hash, hash), "tick {tick}");
    }

    // A branched input diverges from the original and replays identically from either copy.
    let mut first = at_20.clone();
    let mut second = at_20.save_and_load();
    for tick in 20..60 {
        first.advance(&branch(tick), &[]);
        second.advance(&branch(tick), &[]);
        assert_eq!(first.hash(), second.hash(), "branch tick {tick}");
    }
    assert_ne!(first.hash(), original.hash());
    assert_ne!(first.world.body(BodyId(2)), original.world.body(BodyId(2)));
}
