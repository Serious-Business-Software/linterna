//! Test 41 (shapes and maps contract, fixed rules 13 and 14): on the fixed backend with tile content
//! only, a ball rolling across 40 chunks under a following focus moves exactly as in the fully loaded
//! reference run, a far group is parked without changing it, a body sized to `REACH` stays
//! simulated at `load = min_load`, and a group driven out of the resident chunks parks together
//! the tick its grown bounds leave them and resumes exactly when they return.

use physics::shapes::{ShapeColliderSettings, ShapePolicy};
use physics::stream::*;
use physics::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use world::shapes::{ShapeClass, ShapeFlags, ShapeLayer};
use world::stream::{Focus, FocusId, Residency};
use world::{Chunk, ChunkCoord, Tile, TileMap};

struct NoShapes;

impl ShapePolicy for NoShapes {
    fn collider(&self, _: ShapeClass, _: ShapeFlags) -> Option<ShapeColliderSettings> {
        None
    }
}

const SLICK: Material = Material {
    friction: Fx(0),
    restitution: Fx(0),
};

/// One solid row of tiles at y = -1, so the floor's top is y = 0.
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

/// The shrunk scene: `stream_bounds` is 130 by 130 chunks.
fn config(reference: bool) -> PhysicsConfig {
    let mut config = PhysicsConfig::default();
    config.limits.scene_extent = Fx::from_int(1168);
    if reference {
        config.limits.max_colliders = 16_901;
        config.limits.max_commands = 33_801;
    }
    config
}

struct Streamed {
    world: PhysicsWorld,
    residency: Residency,
    state: StreamState,
    map: TileMap,
    layer: ShapeLayer,
    keep: BTreeSet<BodyId>,
}

impl Streamed {
    fn new(reference: bool) -> Streamed {
        let config = config(reference);
        let stream = match reference {
            true => stream_config(&config, 4, 16_900).unwrap(),
            false => stream_config(&config, 1, 61 * 61).unwrap(),
        };
        assert_eq!(stream.min_load, 28);
        let factory = Arc::new(FixedFactory::default());
        Streamed {
            world: PhysicsWorld::new(factory, fixed_backend_id(), config).unwrap(),
            residency: Residency::new(stream).unwrap(),
            state: StreamState::default(),
            map: TileMap::new(1, 1, floor),
            layer: ShapeLayer::new(),
            keep: BTreeSet::new(),
        }
    }

    fn tick(&mut self, focuses: &BTreeMap<FocusId, Focus>, game: &[PhysicsCommand]) -> StreamBatch {
        let policy = StreamPolicy {
            tile_layer: 0,
            tiles: ShapeColliderSettings {
                filter: CollisionFilter::ALL,
                material: SLICK,
            },
            shape_layer: 1,
            shapes: &NoShapes,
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

    fn pose(&self, id: u64) -> Pose {
        self.world.body(BodyId(id)).unwrap().pose
    }
}

fn units(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn insert(id: u64, kind: BodyKind, at: WorldPos, vx: i32) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: at,
                rotation: Angle(0),
            },
            velocity: Velocity {
                linear: Vec2Fx::new(Fx::from_int(vx), Fx::ZERO),
                angular: Fx::ZERO,
            },
        },
    )
}

fn shape(id: u64, owner: u64, half: i32, offset: i32) -> PhysicsCommand {
    let half = match half {
        0 => Fx::ONE.div(Fx::from_int(2)),
        h => Fx::from_int(h),
    };
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose {
                offset: Vec2Fx::new(Fx::from_int(offset), Fx::from_int(offset)),
                rotation: Angle(0),
            },
            shape: ColliderShape::Convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(half, half),
            }),
            filter: CollisionFilter::ALL,
            material: SLICK,
            kind: ColliderKind::Solid,
        },
    )
}

fn dynamic() -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: false,
    }
}

/// A half-unit box resting on the floor at `x`.
fn crate_at(id: u64, x: i32, vx: i32) -> [PhysicsCommand; 2] {
    let at = units(x, 0).offset(Vec2Fx::new(Fx::ZERO, Fx::ONE.div(Fx::from_int(2))));
    [insert(id, dynamic(), at, vx), shape(id, id, 0, 0)]
}

/// A ball of radius one half rolling on the floor at `x`, smooth across tile seams.
fn ball_at(id: u64, x: i32, vx: i32) -> [PhysicsCommand; 2] {
    let [body, PhysicsCommand::InsertCollider(collider, mut def)] = crate_at(id, x, vx) else {
        unreachable!()
    };
    def.shape = ColliderShape::Convex(ConvexShape::Circle {
        radius: Fx::ONE.div(Fx::from_int(2)),
    });
    [body, PhysicsCommand::InsertCollider(collider, def)]
}

fn following(at: WorldPos, load: u8, keep: u8) -> BTreeMap<FocusId, Focus> {
    BTreeMap::from([(
        FocusId(1),
        Focus {
            at: at.rebase(),
            load,
            keep,
        },
    )])
}

fn chunk_x(at: WorldPos) -> i32 {
    TileCoord::from_world_pos(at).unwrap().split().0.x
}

/// Whether a unit box's grown bounds (1 + 64 units) at `at` lie in the resident chunks.
fn grown_inside(residency: &Residency, at: WorldPos) -> bool {
    let tile = |dx: i32, dy: i32| {
        TileCoord::from_world_pos(at.offset(Vec2Fx::new(Fx::from_int(dx), Fx::from_int(dy))))
    };
    let [lo, hi] = [tile(-65, -65), tile(65, 65)].map(|t| t.unwrap().split().0);
    (lo.x..=hi.x).all(|x| (lo.y..=hi.y).all(|y| residency.is_resident(ChunkCoord { x, y })))
}

#[test]
fn streamed_world_matches_fully_loaded_world() {
    // The reference holds every chunk of the envelope from tick 0 with four fixed focuses.
    let quadrants: BTreeMap<FocusId, Focus> = [(-33, -33), (32, -33), (-33, 32), (32, 32)]
        .into_iter()
        .zip(0..)
        .map(|((cx, cy), i)| {
            let at = units(cx * 16 + 8, cy * 16 + 8);
            (
                FocusId(i),
                Focus {
                    at,
                    load: 32,
                    keep: 32,
                },
            )
        })
        .collect();
    let mut reference = Streamed::new(true);
    let mut streamed = Streamed::new(false);
    let mut setup: Vec<PhysicsCommand> = ball_at(1, -400, 240).into();
    setup.extend(crate_at(2, -900, 0));
    let first = reference.tick(&quadrants, &setup);
    assert_eq!(reference.residency.resident().count(), 16_900);
    assert!(first.parks().is_empty());
    let begin = units(-400, 0);
    let batch = streamed.tick(&following(begin, 28, 30), &setup);
    assert!(batch.parks().is_empty(), "named bodies stay as they are");
    assert_eq!(streamed.pose(1), reference.pose(1));
    let mut far_parked = false;
    for tick in 1..240 {
        let focus = following(streamed.pose(1).position, 28, 30);
        let batch = streamed.tick(&focus, &[]);
        let ref_batch = reference.tick(&quadrants, &[]);
        assert!(ref_batch.parks().is_empty() && ref_batch.unparks().is_empty());
        if tick == 1 {
            assert_eq!(batch.parks(), &[BodyId(2)]);
            far_parked = true;
        } else {
            assert!(
                batch.parks().is_empty() && batch.unparks().is_empty(),
                "tick {tick}"
            );
        }
        assert_eq!(streamed.pose(1), reference.pose(1), "tick {tick}");
        assert!(streamed.world.topology().unwrap().is_parked(BodyId(2)));
    }
    assert!(far_parked);
    let crossed = chunk_x(streamed.pose(1).position) - chunk_x(begin);
    assert!(crossed >= 40, "crossed only {crossed} chunks");
    assert_ne!(
        reference.pose(2),
        streamed.pose(2),
        "the far crate never moved"
    );

    // A body sized to REACH (a 128-unit box at local offset (128, 128)) stays simulated at
    // `load = min_load` wherever its origin sits in the focus chunk.
    for (x, y) in [(0, 0), (15, 15), (-16, -16), (-1, 15)] {
        let mut sized = Streamed::new(false);
        let at = units(x, y);
        let commands = [insert(1, BodyKind::Kinematic, at, 0), shape(1, 1, 128, 128)];
        sized.tick(&following(at, 28, 28), &commands);
        for _ in 0..3 {
            let batch = sized.tick(&following(at, 28, 28), &[]);
            assert!(batch.parks().is_empty(), "parked at ({x}, {y})");
        }
    }

    // A jointed pair driven out of a fixed focus's chunks parks together the tick its grown
    // bounds leave them, keeps its state, and resumes exactly when the focus follows.
    let mut edge = Streamed::new(false);
    let mut pair: Vec<PhysicsCommand> = crate_at(10, 300, 60).into();
    pair.extend(crate_at(11, 303, 60));
    pair.push(PhysicsCommand::InsertJoint(
        JointId(1),
        JointDef {
            bodies: [BodyId(10), BodyId(11)],
            anchors: [Vec2Fx::ZERO, Vec2Fx::ZERO],
            collide_connected: false,
            kind: JointKind::Distance {
                length: Fx::from_int(3),
            },
        },
    ));
    let home = following(units(8, 8), 28, 28);
    edge.tick(&home, &pair);
    let mut parked_at = None;
    for tick in 1..200 {
        let inside = [10, 11].map(|id| grown_inside(&edge.residency, edge.pose(id).position));
        let batch = edge.tick(&home, &[]);
        if batch.parks().is_empty() {
            assert_eq!(
                inside, [true; 2],
                "tick {tick}: left the area without parking"
            );
            continue;
        }
        assert_eq!(batch.parks(), &[BodyId(10), BodyId(11)]);
        assert!(inside.contains(&false), "tick {tick}: parked while inside");
        parked_at = Some(tick);
        break;
    }
    assert!(parked_at.is_some(), "the pair never left the area");
    let held = [10, 11].map(|id| edge.world.body(BodyId(id)).unwrap());
    let mut parked = edge.world.clone();
    for _ in 0..20 {
        let batch = edge.tick(&home, &[]);
        assert!(batch.parks().is_empty() && batch.unparks().is_empty());
        assert_eq!(
            [10, 11].map(|id| edge.world.body(BodyId(id)).unwrap()),
            held
        );
    }
    let ahead = following(units(20 * 16 + 8, 8), 28, 28);
    let batch = edge.tick(&ahead, &[]);
    assert_eq!(batch.unparks(), &[BodyId(10), BodyId(11)]);
    // The pair resumes as if no time had passed since it parked.
    parked
        .step(&[
            PhysicsCommand::Unpark(BodyId(10)),
            PhysicsCommand::Unpark(BodyId(11)),
        ])
        .unwrap();
    for id in [10, 11] {
        assert_eq!(edge.world.body(BodyId(id)), parked.body(BodyId(id)));
    }
    assert_ne!(
        edge.world.body(BodyId(10)).unwrap(),
        held[0],
        "the pair did not resume"
    );
}
