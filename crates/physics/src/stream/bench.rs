//! The shapes and streaming benchmark (shapes and maps contract, test 54): residency, chunk
//! batches, chain contacts for 1,000 bodies, a 10,000-shape import and layer queries. Its counts
//! are deterministic and checked against `BUDGETS`; wall time is reported, never asserted.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use world::import::{
    GeoCoord, GeoFeature, GeoGeometry, GeoRule, GeoRules, GeoSource, Projection, build,
};
use world::shapes::{ShapeClass, ShapeFilter, ShapeFlags, ShapeLayer};
use world::stream::{Focus, FocusId, Residency};
use world::{Chunk, ChunkCoord, Tile, TileMap, WorldAabb};

use super::{StreamPolicy, StreamState, stream_commands, stream_config};
use crate::keyed::STREAM_BODY;
use crate::shapes::{ShapeColliderSettings, ShapePolicy, shape_colliders};
use crate::*;

/// Operation counts of one run: chunks loaded plus unloaded over every residency plan, commands
/// `stream_commands` emitted, broad-phase pairs tested (`SolverStats::pairs_tested`), shape index
/// nodes visited by layer queries, checkpoint bytes at the end of each world, and shapes imported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BenchCounts {
    pub chunks_planned: u64,
    pub commands: u64,
    pub pairs_tested: u64,
    pub index_nodes: u64,
    pub bytes_encoded: u64,
    pub shapes_imported: u64,
}

/// The frozen upper bounds for `run`'s counts (test 54 checks each): the counts measured when the
/// bench landed, so any change that does more work fails until its budget is raised on purpose.
pub const BUDGETS: BenchCounts = BenchCounts {
    chunks_planned: 9_861,
    commands: 175,
    pairs_tested: 64_177,
    index_nodes: 10_018,
    bytes_encoded: 194_989,
    shapes_imported: 10_000,
};

/// A run's counts and the wall time of each section, in order.
#[derive(Clone, Debug)]
pub struct BenchReport {
    pub counts: BenchCounts,
    pub sections: Vec<(&'static str, Duration)>,
}

struct AllShapes;

impl ShapePolicy for AllShapes {
    fn collider(&self, _: ShapeClass, _: ShapeFlags) -> Option<ShapeColliderSettings> {
        Some(ShapeColliderSettings {
            filter: CollisionFilter::ALL,
            material: Material::default(),
        })
    }
}

fn err(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

fn fixed_world(config: PhysicsConfig) -> Result<PhysicsWorld, String> {
    let factory = Arc::new(FixedFactory::default());
    PhysicsWorld::new(factory, fixed_backend_id_latest(), config).map_err(err)
}

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

/// One solid row of tiles at y = -1.
fn floor(_: u32, chunk: ChunkCoord) -> Chunk {
    let mut tiles = Chunk::filled(Tile::EMPTY);
    if chunk.y == -1 {
        let solid = Tile {
            id: 1,
            solid: true,
            opaque: true,
        };
        (0..16).for_each(|x| _ = tiles.set([x, 15], solid));
    }
    tiles
}

fn dynamic_box(id: u64, x: i32, half: Fx) -> [PhysicsCommand; 2] {
    let body = BodyId(id);
    let pose = Pose {
        position: at(x, 0).offset(Vec2Fx::new(Fx::ONE.div(Fx::from_int(2)), half)),
        rotation: Angle(0),
    };
    let kind = BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: true,
    };
    let shape = ColliderShape::Convex(ConvexShape::Box {
        half_extents: Vec2Fx::new(half, half),
    });
    [
        PhysicsCommand::InsertBody(
            body,
            BodyDef {
                kind,
                pose,
                velocity: Velocity::default(),
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                body,
                local_pose: LocalPose::default(),
                shape,
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ),
    ]
}

/// Residency plans and chunk batches: a focus crossing 60 chunks over a tile floor, one tick
/// each, in a scene shrunk so `stream_bounds` is 130 by 130 chunks (as in test 41).
fn streaming(counts: &mut BenchCounts) -> Result<(), String> {
    let mut config = PhysicsConfig::default();
    config.limits.scene_extent = Fx::from_int(1168);
    let stream = stream_config(&config, 1, 61 * 61).map_err(err)?;
    let mut world = fixed_world(config)?;
    let mut residency = Residency::new(stream).map_err(err)?;
    let mut state = StreamState::default();
    let (map, layer) = (TileMap::new(1, 1, floor), ShapeLayer::new());
    let keep = BTreeSet::new();
    let policy = StreamPolicy {
        tile_layer: 0,
        tiles: ShapeColliderSettings {
            filter: CollisionFilter::ALL,
            material: Material::default(),
        },
        shape_layer: 1,
        shapes: &AllShapes,
        keep: &keep,
    };
    for tick in 0..60 {
        let focus = Focus {
            at: at(tick * 16 - 480, 8),
            load: 28,
            keep: 30,
        };
        let focuses = BTreeMap::from([(FocusId(1), focus)]);
        let plan = residency.plan(&focuses).map_err(err)?;
        counts.chunks_planned += (plan.loaded.len() + plan.unloaded.len()) as u64;
        let game: Vec<PhysicsCommand> = match tick {
            0 => dynamic_box(1, -480, Fx::ONE.div(Fx::from_int(2))).into(),
            _ => Vec::new(),
        };
        let batch = stream_commands(
            &world, &game, &plan, &residency, &state, &map, &layer, &policy,
        )
        .map_err(err)?;
        counts.commands += batch.commands.len() as u64;
        let mut all = game;
        all.extend(batch.commands.iter().cloned());
        let result = world.step(&all).map_err(err)?;
        counts.pairs_tested += u64::from(result.solver.pairs_tested);
        batch.commit(&mut residency, &mut state).map_err(err)?;
    }
    counts.bytes_encoded += world.checkpoint().bytes.len() as u64;
    Ok(())
}

/// Chain contacts: 1,000 boxes settling on ten stitched 100-unit slabs, for 30 ticks.
fn chain_contacts(counts: &mut BenchCounts) -> Result<(), String> {
    let mut layer = ShapeLayer::new();
    for x in (-500..500).step_by(100) {
        let ring = vec![at(x, -4), at(x + 100, -4), at(x + 100, 0), at(x, 0)];
        let geometry = world::shapes::WorldGeometry::Filled {
            outer: ring,
            holes: Vec::new(),
        };
        let shape = world::shapes::Shape::from_world(ShapeClass(1), ShapeFlags::SOLID, 0, geometry)
            .map_err(err)?;
        layer.insert(shape).map_err(err)?;
    }
    let mut world = fixed_world(PhysicsConfig::default())?;
    let mut setup = vec![PhysicsCommand::InsertBody(
        STREAM_BODY,
        BodyDef {
            kind: BodyKind::Static,
            pose: Pose::default(),
            velocity: Velocity::default(),
        },
    )];
    for (id, _) in layer.iter() {
        let colliders = shape_colliders(0, &layer, id, &AllShapes, WorldPos::default());
        let colliders = colliders.map_err(err)?.into_iter();
        setup.extend(colliders.map(|(id, def)| PhysicsCommand::InsertCollider(id, def)));
    }
    let half = Fx::ONE.mul(Fx::from_int(2)).div(Fx::from_int(5));
    for i in 0..1000 {
        setup.extend(dynamic_box(1 + i as u64, i - 500, half));
    }
    for tick in 0..30 {
        let commands = if tick == 0 { &setup[..] } else { &[] };
        let result = world.step(commands).map_err(err)?;
        counts.pairs_tested += u64::from(result.solver.pairs_tested);
    }
    counts.bytes_encoded += world.checkpoint().bytes.len() as u64;
    Ok(())
}

/// A 100 by 100 grid of 4-unit square buildings, 10 units apart, one unit per meter.
fn import() -> Result<ShapeLayer, String> {
    let m = |x: i64, y: i64| GeoCoord {
        lat_e7: y * 10_000_000,
        lon_e7: x * 10_000_000,
    };
    let features: Vec<GeoFeature> = (0..10_000)
        .map(|i| {
            let (x, y) = ((i % 100) * 10, (i / 100) * 10);
            let outer = vec![m(x, y), m(x + 4, y), m(x + 4, y + 4), m(x, y + 4)];
            GeoFeature {
                source: GeoSource::Way(i),
                part: 0,
                geometry: GeoGeometry::Area {
                    outer,
                    holes: Vec::new(),
                },
                properties: BTreeMap::from([("building".to_owned(), "yes".to_owned())]),
            }
        })
        .collect();
    let rules = GeoRules {
        rules: vec![GeoRule {
            when: BTreeMap::from([("building".to_owned(), "*".to_owned())]),
            kinds: Vec::new(),
            shape: Some((ShapeClass(1), ShapeFlags::SOLID, 0)),
            tile: None,
        }],
    };
    let projection = Projection::Planar {
        origin: m(0, 0),
        world_origin: WorldPos::default(),
        units_per_meter: Fx::ONE,
    };
    let built = build(&features, &projection, &rules).map_err(err)?;
    Ok(ShapeLayer::with_base(Arc::new(built.shapes)))
}

/// Layer queries over the imported grid: 100 regions, 100 points and 100 rays (`QUERIES` in all).
fn queries(layer: &ShapeLayer, counts: &mut BenchCounts) -> Result<(), String> {
    let all = ShapeFilter::ALL;
    for i in 0..100 {
        let (x, y) = ((i % 10) * 100 - 20, (i / 10) * 100 - 20);
        let area = WorldAabb::new(at(x, y), at(x + 32, y + 32)).map_err(err)?;
        counts.index_nodes += layer.index_visits(area);
        layer.region(area, &all).map_err(err)?;
        // Boxes must have extent, so a point or a ray's path is widened by one raw unit.
        let raw = Vec2Fx::new(Fx(1), Fx(1));
        let point = WorldAabb::new(at(x + 2, y + 2), at(x + 2, y + 2).offset(raw)).map_err(err)?;
        counts.index_nodes += layer.index_visits(point);
        layer.point_query(at(x + 2, y + 2), &all).map_err(err)?;
        let ray = WorldAabb::new(at(x, y + 1), at(x + 64, y + 1).offset(raw)).map_err(err)?;
        counts.index_nodes += layer.index_visits(ray);
        let delta = Vec2Fx::new(Fx::from_int(64), Fx::ZERO);
        layer.raycast(at(x, y + 1), delta, &all).map_err(err)?;
    }
    Ok(())
}

/// How many layer queries `run` makes, for per-query figures.
pub const QUERIES: u64 = 300;

/// Runs every section once.
pub fn run() -> Result<BenchReport, String> {
    let (mut counts, mut sections) = (BenchCounts::default(), Vec::new());
    let mut lap = |name, start: Instant| sections.push((name, start.elapsed()));
    let start = Instant::now();
    streaming(&mut counts)?;
    lap("residency and chunk batches", start);
    let start = Instant::now();
    chain_contacts(&mut counts)?;
    lap("chain contacts for 1,000 bodies", start);
    let start = Instant::now();
    let layer = import()?;
    counts.shapes_imported = layer.iter().count() as u64;
    lap("10,000-shape import", start);
    let start = Instant::now();
    queries(&layer, &mut counts)?;
    lap("layer queries", start);
    Ok(BenchReport { counts, sections })
}
