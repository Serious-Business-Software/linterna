//! Test 42 (shapes and maps contract, fixed rule 14): streaming reconciles against the topology,
//! so equal resident sets hold identical content whatever the path; a failed batch changes nothing
//! and a retry converges; game commands win over the adapter for the tick; game parks are the
//! game's; empty chunks get no collider; and every limit fails with `LimitExceeded`, never a panic.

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

fn solid(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(SOLID)
}

struct Run {
    world: PhysicsWorld,
    residency: Residency,
    state: StreamState,
    map: TileMap,
    layer: ShapeLayer,
    keep: BTreeSet<BodyId>,
}

impl Run {
    fn new(config: PhysicsConfig, bounds: bool, generate: world::ChunkGenerator) -> Run {
        let stream = StreamConfig {
            max_focuses: 2,
            max_resident: 4_096,
            min_load: 1,
            bounds: bounds.then(|| stream_bounds(&config)),
        };
        let factory = Arc::new(FixedFactory::default());
        Run {
            world: PhysicsWorld::new(factory, fixed_backend_id(), config).unwrap(),
            residency: Residency::new(stream).unwrap(),
            state: StreamState::default(),
            map: TileMap::new(1, 1, generate),
            layer: ShapeLayer::new(),
            keep: BTreeSet::new(),
        }
    }

    fn batch(
        &self,
        focus: (i32, u8, u8),
        game: &[PhysicsCommand],
    ) -> Result<StreamBatch, PhysicsError> {
        let policy = StreamPolicy {
            tile_layer: 0,
            tiles: ShapeColliderSettings {
                filter: CollisionFilter::ALL,
                material: Material::default(),
            },
            shape_layer: 1,
            shapes: &NoShapes,
            keep: &self.keep,
        };
        let plan = self.residency.plan(&focus_at(focus)).unwrap();
        stream_commands(
            &self.world,
            game,
            &plan,
            &self.residency,
            &self.state,
            &self.map,
            &self.layer,
            &policy,
        )
    }

    /// Plans, steps the game's commands and the batch, and commits only when the step succeeds.
    fn tick(
        &mut self,
        focus: (i32, u8, u8),
        game: &[PhysicsCommand],
    ) -> Result<StreamBatch, PhysicsError> {
        let batch = self.batch(focus, game)?;
        let mut all = game.to_vec();
        all.extend(batch.commands.iter().cloned());
        self.world.step(&all)?;
        batch
            .clone()
            .commit(&mut self.residency, &mut self.state)
            .unwrap();
        Ok(batch)
    }

    /// The keyed tile colliders on chunks within 70 columns and 4 rows of the origin chunk.
    fn keyed(&self) -> BTreeMap<ColliderId, ColliderDef> {
        let topology = self.world.topology().unwrap();
        let chunks = (-70..70).flat_map(|x| (-4..4).map(move |y| ChunkCoord { x, y }));
        chunks
            .map(|chunk| chunk_tiles(0, chunk).unwrap())
            .filter_map(|id| Some((id, topology.collider(id)?.clone())))
            .collect()
    }

    fn parked(&self, id: u64) -> bool {
        self.world.topology().unwrap().is_parked(BodyId(id))
    }
}

/// One focus on chunk `(x, 0)` with the given load and keep radii.
fn focus_at((x, load, keep): (i32, u8, u8)) -> BTreeMap<FocusId, Focus> {
    let at = WorldPos::from_units(Fx::from_int(x * 16 + 8), Fx::from_int(8)).rebase();
    BTreeMap::from([(FocusId(1), Focus { at, load, keep })])
}

/// A unit box resting on the floor at `x`.
fn crate_at(id: u64, x: i32) -> [PhysicsCommand; 2] {
    let half = Fx::ONE.div(Fx::from_int(2));
    let body = BodyDef {
        kind: BodyKind::Dynamic {
            mass: Fx::ONE,
            inertia: Fx::ONE,
            ccd: false,
            can_sleep: false,
        },
        pose: Pose {
            position: WorldPos::from_units(Fx::from_int(x), half),
            rotation: Angle(0),
        },
        velocity: Velocity::default(),
    };
    let collider = ColliderDef {
        body: BodyId(id),
        local_pose: LocalPose::default(),
        shape: ColliderShape::Convex(ConvexShape::Box {
            half_extents: Vec2Fx::new(half, half),
        }),
        filter: CollisionFilter::ALL,
        material: Material::default(),
        kind: ColliderKind::Solid,
    };
    [
        PhysicsCommand::InsertBody(BodyId(id), body),
        PhysicsCommand::InsertCollider(ColliderId(id), collider),
    ]
}

#[test]
fn equal_resident_sets_stream_identical_content() {
    // Two focus paths to the same resident set hold identical keyed content and state bytes.
    let mut direct = Run::new(PhysicsConfig::default(), true, floor);
    direct.tick((0, 3, 3), &[]).unwrap();
    direct.tick((0, 3, 3), &[]).unwrap();
    let mut wandering = Run::new(PhysicsConfig::default(), true, floor);
    wandering.tick((9, 3, 3), &[]).unwrap();
    wandering.tick((0, 3, 3), &[]).unwrap();
    assert!(
        direct
            .residency
            .resident()
            .eq(wandering.residency.resident())
    );
    assert_eq!(direct.keyed(), wandering.keyed());
    assert_eq!(direct.world.snapshot(), wandering.world.snapshot());

    // Only the seven floor chunks have a solid tile, so only they get a collider.
    assert_eq!(direct.residency.resident().count(), 49);
    assert_eq!(direct.keyed().len(), 7);
    assert!(direct.keyed().values().all(|def| matches!(
        &def.shape,
        ColliderShape::TileMap { solid, .. } if solid.len() == 16
    )));

    // A failed step changes neither residency nor stream state, and a retry converges.
    let mut failing = Run::new(PhysicsConfig::default(), true, floor);
    failing.tick((0, 3, 3), &[]).unwrap();
    let (residency, state) = (failing.residency.clone(), failing.state.clone());
    let bad = [PhysicsCommand::RemoveBody(BodyId(77))];
    assert!(failing.tick((4, 3, 3), &bad).is_err());
    assert_eq!((&failing.residency, &failing.state), (&residency, &state));
    failing.tick((4, 3, 3), &[]).unwrap();
    let mut straight = Run::new(PhysicsConfig::default(), true, floor);
    straight.tick((0, 3, 3), &[]).unwrap();
    straight.tick((4, 3, 3), &[]).unwrap();
    assert_eq!(failing.residency, straight.residency);
    assert_eq!(failing.keyed(), straight.keyed());

    // Crate 1 sits near the focus; crate 2 far away is parked by the adapter.
    let mut run = Run::new(PhysicsConfig::default(), true, floor);
    let mut setup: Vec<PhysicsCommand> = crate_at(1, 8).into();
    setup.extend(crate_at(2, 400));
    setup.extend(crate_at(3, 600));
    let [_, PhysicsCommand::InsertCollider(_, extra)] = crate_at(2, 400) else {
        unreachable!()
    };
    setup.push(PhysicsCommand::InsertCollider(ColliderId(20), extra));
    let first = run.tick((0, 5, 5), &setup).unwrap();
    assert!(
        first.parks().is_empty(),
        "bodies the game names stay as they are"
    );
    let second = run.tick((0, 5, 5), &[]).unwrap();
    assert_eq!(second.parks(), &[BodyId(2), BodyId(3)]);
    assert_eq!(run.state.parked, BTreeSet::from([BodyId(2), BodyId(3)]));

    // Game commands on a body the adapter would unpark or park hold it this tick; the steps succeed.
    let near = (31, 12, 12);
    let held = run
        .tick(near, &[PhysicsCommand::RemoveCollider(ColliderId(20))])
        .unwrap();
    assert_eq!(
        (held.parks(), held.unparks()),
        (&[BodyId(1)][..], &[BodyId(3)][..])
    );
    assert!(run.parked(2) && !run.parked(3));
    assert_eq!(run.tick(near, &[]).unwrap().unparks(), &[BodyId(2)]);
    let far = (60, 5, 5);
    let nudge = [PhysicsCommand::SetVelocity(BodyId(2), Velocity::default())];
    assert_eq!(run.tick(far, &nudge).unwrap().parks(), &[BodyId(3)]);
    assert_eq!(run.tick(far, &[]).unwrap().parks(), &[BodyId(2)]);

    // The game removing an adapter-parked body takes it out of the stream state.
    run.tick(far, &[PhysicsCommand::RemoveBody(BodyId(2))])
        .unwrap();
    assert_eq!(run.state.parked, BTreeSet::from([BodyId(1), BodyId(3)]));

    // A game park is never touched by the adapter, in or out of the area.
    run.tick(far, &crate_at(21, 968)).unwrap();
    run.tick(far, &[PhysicsCommand::Park(BodyId(21))]).unwrap();
    for focus in [far, (0, 5, 5), far] {
        let batch = run.tick(focus, &[]).unwrap();
        assert!(!batch.parks().contains(&BodyId(21)) && !batch.unparks().contains(&BodyId(21)));
        assert!(run.parked(21) && !run.state.parked.contains(&BodyId(21)));
    }

    // Limits fail with `LimitExceeded` and leave everything as it was.
    let mut tight = PhysicsConfig::default();
    tight.limits.max_commands = 7;
    let busy = Run::new(tight, true, floor);
    let refused = busy.batch((0, 3, 3), &[]);
    assert_eq!(refused, Err(PhysicsError::LimitExceeded("stream commands")));
    let mut few = PhysicsConfig::default();
    few.limits.max_colliders = 5;
    let crowded = Run::new(few, true, floor);
    let refused = crowded.batch((0, 3, 3), &[]);
    assert_eq!(
        refused,
        Err(PhysicsError::LimitExceeded("stream colliders"))
    );
    let unbounded = Run::new(PhysicsConfig::default(), false, floor);
    let outside = stream_bounds(unbounded.world.config()).end.x + 2;
    let refused = unbounded.batch((outside, 1, 1), &[]);
    assert_eq!(refused, Err(PhysicsError::LimitExceeded("stream bounds")));

    // An over-budget state is refused by the step, and the world still snapshots.
    let mut small = PhysicsConfig::default();
    small.limits.max_checkpoint_bytes = 40_000;
    let mut heavy = Run::new(small, true, solid);
    heavy.tick((0, 1, 1), &[]).unwrap();
    let before = (
        heavy.residency.clone(),
        heavy.state.clone(),
        heavy.world.snapshot(),
    );
    let refused = heavy.tick((0, 3, 3), &[]);
    assert_eq!(
        refused.err(),
        Some(PhysicsError::LimitExceeded("checkpoint state bytes"))
    );
    let after = (
        heavy.residency.clone(),
        heavy.state.clone(),
        heavy.world.snapshot(),
    );
    assert_eq!(after, before);
}
