//! Shared harness for tests 52 and 53 (shapes and maps contract): a streamed fixed-backend world
//! whose static content is stitched filled slabs, chains and a tile floor in the far west.

use physics::shapes::{ShapeColliderSettings, ShapePolicy};
use physics::stream::*;
use physics::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use world::shapes::*;
use world::stream::{Focus, FocusId, Residency};
use world::{Chunk, ChunkCoord, Tile, TileMap};

const SLICK: Material = Material {
    friction: Fx(0),
    restitution: Fx(0),
};

struct AllShapes;

impl ShapePolicy for AllShapes {
    fn collider(&self, _: ShapeClass, _: ShapeFlags) -> Option<ShapeColliderSettings> {
        Some(ShapeColliderSettings {
            filter: CollisionFilter::ALL,
            material: SLICK,
        })
    }
}

/// One solid row of tiles at y = -1 west of x = -480, where the shapes take over.
fn floor(_: u32, chunk: ChunkCoord) -> Chunk {
    let mut tiles = Chunk::filled(Tile::EMPTY);
    if chunk.y == -1 && chunk.x < -30 {
        let solid = Tile {
            id: 1,
            solid: true,
            opaque: true,
        };
        (0..16).for_each(|x| _ = tiles.set([x, 15], solid));
    }
    tiles
}

pub fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    let outer = vec![w(x0, y0), w(x1, y0), w(x1, y1), w(x0, y1)];
    let geometry = WorldGeometry::Filled {
        outer,
        holes: Vec::new(),
    };
    Shape::from_world(ShapeClass(1), ShapeFlags::SOLID, 0, geometry).unwrap()
}

fn chain(points: &[(i32, i32)], closed: bool, flags: ShapeFlags) -> Shape {
    let geometry = WorldGeometry::Polyline {
        points: points.iter().map(|&(x, y)| w(x, y)).collect(),
        closed,
        ghost: [None, None],
    };
    Shape::from_world(ShapeClass(2), flags, 0, geometry).unwrap()
}

/// Abutting 80-unit slabs from x = -480 to 400 (stitched into one outline), a one-sided floor
/// chain from 400 to 1000 facing up, a two-sided loop and an open chain overhead.
pub fn scene() -> ShapeLayer {
    let mut layer = ShapeLayer::new();
    for x in (-480..400).step_by(80) {
        layer.insert(rect(x, -2, x + 80, 0)).unwrap();
    }
    layer
        .insert(chain(&[(1000, 0), (400, 0)], false, ShapeFlags::ONE_SIDED))
        .unwrap();
    let loop_points = [(-200, 8), (-180, 8), (-180, 12), (-200, 12)];
    layer
        .insert(chain(&loop_points, true, ShapeFlags::default()))
        .unwrap();
    layer
        .insert(chain(
            &[(100, 6), (300, 9), (500, 6)],
            false,
            ShapeFlags::default(),
        ))
        .unwrap();
    layer
}

/// The shrunk scene: `stream_bounds` is 130 by 130 chunks.
fn config(reference: bool) -> PhysicsConfig {
    let mut config = PhysicsConfig::default();
    config.limits.scene_extent = Fx::from_int(1168);
    if reference {
        config.limits.max_colliders = 17_000;
        config.limits.max_commands = 34_000;
    }
    config
}

pub struct Streamed {
    pub world: PhysicsWorld,
    pub residency: Residency,
    state: StreamState,
    map: TileMap,
    pub layer: ShapeLayer,
    keep: BTreeSet<BodyId>,
}

impl Streamed {
    pub fn new(reference: bool) -> Streamed {
        let config = config(reference);
        let stream = match reference {
            true => stream_config(&config, 4, 16_900).unwrap(),
            false => stream_config(&config, 1, 61 * 61).unwrap(),
        };
        let factory = Arc::new(FixedFactory::default());
        Streamed {
            world: PhysicsWorld::new(factory, fixed_backend_id(), config).unwrap(),
            residency: Residency::new(stream).unwrap(),
            state: StreamState::default(),
            map: TileMap::new(1, 1, floor),
            layer: scene(),
            keep: BTreeSet::new(),
        }
    }

    pub fn tick(
        &mut self,
        focuses: &BTreeMap<FocusId, Focus>,
        game: &[PhysicsCommand],
    ) -> StreamBatch {
        let policy = StreamPolicy {
            tile_layer: 0,
            tiles: ShapeColliderSettings {
                filter: CollisionFilter::ALL,
                material: SLICK,
            },
            shape_layer: 1,
            shapes: &AllShapes,
            keep: &self.keep,
        };
        let plan = self.residency.plan(focuses).unwrap();
        let batch = stream_commands(
            &self.world,
            game,
            &plan,
            &self.residency,
            &self.state,
            &self.map,
            &self.layer,
            &policy,
        )
        .unwrap();
        let mut all = game.to_vec();
        all.extend(batch.commands.iter().cloned());
        self.world.step(&all).unwrap();
        batch
            .clone()
            .commit(&mut self.residency, &mut self.state)
            .unwrap();
        batch
    }

    pub fn pose(&self, id: u64) -> Pose {
        self.world.body(BodyId(id)).unwrap().pose
    }
}

fn body(id: u64, x: i32, vx: i32, shape: ConvexShape) -> [PhysicsCommand; 2] {
    let at = w(x, 0).offset(Vec2Fx::new(Fx::ZERO, Fx::ONE.div(Fx::from_int(2))));
    [
        PhysicsCommand::InsertBody(
            BodyId(id),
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
                shape: ColliderShape::Convex(shape),
                filter: CollisionFilter::ALL,
                material: SLICK,
                kind: ColliderKind::Solid,
            },
        ),
    ]
}

pub fn ball_at(id: u64, x: i32, vx: i32) -> [PhysicsCommand; 2] {
    let radius = Fx::ONE.div(Fx::from_int(2));
    body(id, x, vx, ConvexShape::Circle { radius })
}

pub fn crate_at(id: u64, x: i32) -> [PhysicsCommand; 2] {
    let half = Fx::ONE.div(Fx::from_int(2));
    let half_extents = Vec2Fx::new(half, half);
    body(id, x, 0, ConvexShape::Box { half_extents })
}

pub fn following(at: WorldPos) -> BTreeMap<FocusId, Focus> {
    let focus = Focus {
        at: at.rebase(),
        load: 28,
        keep: 30,
    };
    BTreeMap::from([(FocusId(1), focus)])
}
