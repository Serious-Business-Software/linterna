//! Test 43 (shapes and maps contract, fixed rule 14): tile edits the game applies to its map reach
//! the streamed physics the same tick through `tile_edit_commands`, edits made while a chunk is
//! unloaded appear when it loads again, and an opened door stays open across an unload and reload.

use physics::keyed::chunk_tiles;
use physics::shapes::{ShapeColliderSettings, ShapePolicy};
use physics::stream::*;
use physics::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use world::shapes::{ShapeClass, ShapeFlags, ShapeLayer};
use world::stream::{Focus, FocusId, Residency, StreamConfig};
use world::{Chunk, ChunkCoord, Tile, TileMap};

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

/// One solid row at y = -1 (floor top at y = 0); every other chunk is empty.
fn floor(_: u32, chunk: ChunkCoord) -> Chunk {
    let mut tiles = Chunk::filled(Tile::EMPTY);
    if chunk.y == -1 {
        (0..16).for_each(|x| _ = tiles.set([x, 15], SOLID));
    }
    tiles
}

struct Run {
    world: PhysicsWorld,
    residency: Residency,
    state: StreamState,
    map: TileMap,
    layer: ShapeLayer,
    keep: BTreeSet<BodyId>,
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

fn focus_at(x: i32) -> BTreeMap<FocusId, Focus> {
    let at = WorldPos::from_units(Fx::from_int(x * 16 + 8), Fx::from_int(8)).rebase();
    BTreeMap::from([(
        FocusId(1),
        Focus {
            at,
            load: 3,
            keep: 3,
        },
    )])
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

impl Run {
    fn new() -> Run {
        let config = PhysicsConfig::default();
        let stream = StreamConfig {
            max_focuses: 1,
            max_resident: 1_024,
            min_load: 1,
            bounds: Some(stream_bounds(&config)),
        };
        let factory = Arc::new(FixedFactory::default());
        Run {
            world: PhysicsWorld::new(factory, fixed_backend_id(), config).unwrap(),
            residency: Residency::new(stream).unwrap(),
            state: StreamState::default(),
            map: TileMap::new(1, 1, floor),
            layer: ShapeLayer::new(),
            // The crate's grown bounds outreach load 3, so it is kept simulated.
            keep: BTreeSet::from([BodyId(1)]),
        }
    }

    /// Applies `edits` to the map and returns the commands that carry them to physics.
    fn edit(&mut self, edits: &[(TileCoord, bool)]) -> Vec<PhysicsCommand> {
        for &(at, solid) in edits {
            self.map.set(at, if solid { SOLID } else { Tile::EMPTY });
        }
        let edited: Vec<TileCoord> = edits.iter().map(|&(at, _)| at).collect();
        let policy = policy(&self.keep);
        tile_edit_commands(&self.world, &policy, &self.residency, &self.map, &edited).unwrap()
    }

    /// One tick: the game's commands, then the stream batch for a focus on chunk `(x, 0)`.
    fn tick(&mut self, x: i32, game: &[PhysicsCommand]) {
        let plan = self.residency.plan(&focus_at(x)).unwrap();
        let policy = policy(&self.keep);
        let (world, state) = (&self.world, &self.state);
        let batch = stream_commands(
            world,
            game,
            &plan,
            &self.residency,
            state,
            &self.map,
            &self.layer,
            &policy,
        )
        .unwrap();
        let mut all = game.to_vec();
        all.extend(batch.commands.iter().cloned());
        self.world.step(&all).unwrap();
        batch.commit(&mut self.residency, &mut self.state).unwrap();
    }

    /// The solid tiles of the streamed collider for `chunk`, or `None` when it has none.
    fn solid(&self, x: i32, y: i32) -> Option<Vec<TileCoord>> {
        let id = chunk_tiles(0, ChunkCoord { x, y }).unwrap();
        match &self.world.topology().unwrap().collider(id)?.shape {
            ColliderShape::TileMap { solid, .. } => Some(solid.clone()),
            _ => None,
        }
    }
}

fn floor_row(from: i32, to: i32, skip: &[i32]) -> Vec<TileCoord> {
    (from..to)
        .filter(|x| !skip.contains(x))
        .map(|x| tile(x, -1))
        .collect()
}

fn crate_at(x: i32) -> [PhysicsCommand; 2] {
    let half = Fx::ONE.div(Fx::from_int(2));
    let at = WorldPos::from_units(Fx::from_int(x), half).offset(Vec2Fx::new(half, Fx::ZERO));
    [
        PhysicsCommand::InsertBody(
            BodyId(1),
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: false,
                },
                pose: Pose {
                    position: at,
                    rotation: Angle(0),
                },
                velocity: Velocity::default(),
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(1),
            ColliderDef {
                body: BodyId(1),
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

#[test]
fn streamed_tile_edits_persist_across_reload() {
    let mut run = Run::new();
    run.tick(0, &crate_at(2));
    for _ in 0..30 {
        run.tick(0, &[]);
    }
    let mut control = Run::new();
    control.tick(0, &crate_at(2));
    for _ in 0..30 {
        control.tick(0, &[]);
    }
    let chunk = |x, y| chunk_tiles(0, ChunkCoord { x, y }).unwrap();

    // A hole under the resting crate reaches physics the same tick: it starts to fall.
    let hole = run.edit(&[
        (tile(1, -1), false),
        (tile(2, -1), false),
        (tile(3, -1), false),
    ]);
    let edits = (1..4)
        .map(|x| TileEdit {
            at: tile(x, -1),
            solid: false,
        })
        .collect();
    assert_eq!(hole, vec![PhysicsCommand::EditTiles(chunk(0, -1), edits)]);
    run.tick(0, &hole);
    control.tick(0, &[]);
    assert_eq!(run.solid(0, -1), Some(floor_row(0, 16, &[1, 2, 3])));
    let y = |r: &Run| r.world.body(BodyId(1)).unwrap().pose.position;
    assert!(
        y(&run).local[1] < y(&control).local[1],
        "the crate did not fall"
    );

    // A chunk left with one solid tile A, then with A cleared and B set, is edited, not replaced.
    let thin: Vec<(TileCoord, bool)> = (17..32).map(|x| (tile(x, -1), false)).collect();
    let thin = run.edit(&thin);
    assert!(matches!(thin.as_slice(), [PhysicsCommand::EditTiles(..)]));
    run.tick(0, &thin);
    assert_eq!(run.solid(1, -1), Some(vec![tile(16, -1)]));
    let swap = run.edit(&[(tile(16, -1), false), (tile(20, -1), true)]);
    let edits = vec![
        TileEdit {
            at: tile(16, -1),
            solid: false,
        },
        TileEdit {
            at: tile(20, -1),
            solid: true,
        },
    ];
    assert_eq!(swap, vec![PhysicsCommand::EditTiles(chunk(1, -1), edits)]);
    run.tick(0, &swap);
    assert_eq!(run.solid(1, -1), Some(vec![tile(20, -1)]));

    // An empty chunk gaining its first solid tile gets a collider; losing its last removes it.
    assert_eq!(run.solid(0, 1), None);
    let first = run.edit(&[(tile(5, 20), true)]);
    assert!(
        matches!(first.as_slice(), [PhysicsCommand::InsertCollider(id, _)] if *id == chunk(0, 1))
    );
    run.tick(0, &first);
    assert_eq!(run.solid(0, 1), Some(vec![tile(5, 20)]));
    let last = run.edit(&[(tile(5, 20), false)]);
    assert_eq!(last, vec![PhysicsCommand::RemoveCollider(chunk(0, 1))]);
    run.tick(0, &last);
    assert_eq!(run.solid(0, 1), None);

    // Commands come ascending by chunk, and edits outside the resident chunks emit nothing.
    let spread = run.edit(&[
        (tile(40, -1), false),
        (tile(-40, -1), false),
        (tile(900, -1), false),
    ]);
    assert_eq!(spread.len(), 2);
    assert!(matches!(&spread[0], PhysicsCommand::EditTiles(id, _) if *id == chunk(-3, -1)));
    assert!(matches!(&spread[1], PhysicsCommand::EditTiles(id, _) if *id == chunk(2, -1)));
    run.tick(0, &spread);

    // A door (a column in chunk (2, 0) beside a lamp tile) is built, opened, unloaded and reloaded.
    let door: Vec<TileCoord> = (0..4).map(|y| tile(40, y)).collect();
    let mut build: Vec<(TileCoord, bool)> = door.iter().map(|&at| (at, true)).collect();
    build.push((tile(45, 10), true));
    let built = run.edit(&build);
    assert!(matches!(
        built.as_slice(),
        [PhysicsCommand::InsertCollider(..)]
    ));
    run.tick(0, &built);
    let open = run.edit(&door.iter().map(|&at| (at, false)).collect::<Vec<_>>());
    assert!(matches!(open.as_slice(), [PhysicsCommand::EditTiles(..)]));
    run.tick(0, &open);
    assert_eq!(run.solid(2, 0), Some(vec![tile(45, 10)]));

    // Unload everything near the origin, edit there while unloaded, and come back.
    run.tick(30, &[]);
    assert_eq!((run.solid(0, -1), run.solid(2, 0)), (None, None));
    let unloaded = run.edit(&[(tile(8, -1), false), (tile(41, 2), true)]);
    assert!(
        unloaded.is_empty(),
        "edits outside the resident chunks wait for the reload"
    );
    run.tick(0, &[]);
    assert_eq!(run.solid(0, -1), Some(floor_row(0, 16, &[1, 2, 3, 8])));
    assert_eq!(run.solid(2, 0), Some(vec![tile(41, 2), tile(45, 10)]));
    assert!(
        door.iter().all(|&at| !run.map.get(at).solid),
        "the door stays open"
    );
    assert_eq!(run.solid(2, -1), Some(floor_row(32, 48, &[40])));
}
