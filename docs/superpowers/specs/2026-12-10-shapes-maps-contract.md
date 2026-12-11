# Linterna shapes and maps contract

## Purpose and scope

Give games four things they cannot build today, all deterministic and all fixed point: edge and chain colliders with smooth seams, split and cut shapes (fracturing bodies and destructible terrain), a vector shape layer beside tile maps that physics, AI, navigation and rendering all read, and large-world chunk streaming around one or more focus points with saved chunk state. Map data can come from GeoJSON and OpenStreetMap. This document lands the engine-owned types, the fixed rules, the crate ownership and the conformance suite before the production lanes. It is the step (SM-0) before two parallel lanes: SA (shapes) and SB (maps and streaming).

The contract covers one-sided and two-sided edges, open and closed chains with ghost vertices, convex splitting with mass properties, boolean cuts of filled shapes and polylines, the shape layer's storage, validation, saving, hashing and queries (point, ray, shape cast, region, line of sight), shape drawing and navigation input, immutable imported base layers, residency around focus points with hysteresis, per-chunk saved state, parking physics bodies outside the simulated area, streamed physics colliders with stable IDs, and GeoJSON and Overpass JSON import into the shape layer and tile maps. Origin shifting of the physics world, streamed navigation meshes, edge sensors, edge versus edge contacts, a polygon union kernel, and OSM XML or PBF parsing are outside this contract.

Revised seven times on 2026-12-10 after adversarial reviews and approved by the eighth; the owner adopted all ten recommendations of the first draft, recorded under Decisions.

## Current path

- [Fixed-point scalars](../../../crates/fixed/src/fx.rs), [vectors](../../../crates/fixed/src/vec2.rs) and [world positions](../../../crates/fixed/src/world.rs) are the numbers. `WorldPos` splits a position into a 1024-unit position chunk and a local offset. This is a different chunk from the tile map's 16 by 16 tile chunk; streaming in this contract always means the tile chunk ([coords](../../../crates/world/src/coords.rs)). One tile is one world unit, and tile `(x, y)` covers `[x, x + 1) x [y, y + 1)` with +Y up in physics. `Tile` is 4 bytes, so a full chunk is 1 KiB in memory.
- [TileMap](../../../crates/world/src/tiles.rs) is a pure generator plus edited chunks; every edit is kept in memory and [saved as runs](../../../crates/world/src/state.rs) through `TileMapDiff` (version 1, hash tag `WOR1`). The frozen [diff version test](../../../crates/world/tests/diff_version.rs) requires an unbased map to save version 1 and `TileMap::from_diff` to reject a `TileMapDiff` of version 0, 2 or `u32::MAX` with `UnsupportedVersion`. Nothing today decides which chunks are active, nothing stores per-chunk game state, and there is no layer between the generator and the edits.
- [Physics](../../../crates/physics/src/types.rs) has `ColliderShape::Convex` and `ColliderShape::TileMap`, a fixed backend (`fixed` revision 1 profile 1, [solver](../../../crates/physics/src/solver.rs)) and a scripted backend. Every shape is a convex core inflated by a radius ([collide](../../../crates/physics/src/collide.rs), [cast](../../../crates/physics/src/cast.rs)). `collide.rs` is pure geometry except `place_shape`, which uses physics types and builds `Convex` with a private constructor; the solver also uses the crate-private `contact_manifold`, `ContactManifold`, `ContactPoint` and `dot_raw`, and `cast.rs` uses `closest_features`, `cores_meet`, `radii`, `length` and `unit`. The fixed backend's `raycast` and `shape_cast` return `Ok(None)` today (no query engine), and its `snapshot` calls `expect` on the checkpoint budget, so a committed state over `max_checkpoint_bytes` would panic. Tile seams are smoothed by dropping faces whose neighbor cell is solid in the same collider (`tile_face_is_internal`), so two adjacent tile colliders still snag. IDs are game-assigned with a strictly increasing high-water mark per kind ([commands](../../../crates/physics/src/commands.rs)); a removed ID can never return. A collider's local offset, a box's half extents and a polygon's vertices are each limited to `max_shape_extent` per axis (`within_axes` in [config](../../../crates/physics/src/config.rs)), so after rotation a convex collider can reach `2 * sqrt(2) * max_shape_extent` from its body origin on one axis. `BodyKind::Dynamic` carries mass and inertia but no centre-of-mass offset ([types](../../../crates/physics/src/types.rs)): a dynamic body rotates about its origin. Joints may connect a body to a static body ([definitions](../../../crates/physics/src/definitions.rs) `validate_joint`), and the fixed joint tests do so. The defaults are `max_shape_extent` 128, `max_motion` 64, `max_colliders` 8,192, `max_commands` 16,384 and `max_checkpoint_bytes` 16 MiB. A tile collider covers at most `max_tile_cells` and must sit on a static body at the origin. The scene spans 16,384 units from a fixed origin (physics contract decision 3).
- Topology bytes start with magic `LNCS` and version 1 ([topology](../../../crates/physics/src/topology.rs)), checkpoints with `LNPH` and version 1 ([checkpoint](../../../crates/physics/src/checkpoint.rs)), and the fixed backend's solver payload inside a checkpoint with `LNFS` and version 3, whose warm-start rows carry a one-byte `ContactFeature` tag (point or tile). The frozen [decode test](../../../crates/physics/tests/topology_decode.rs) requires `LNCS` with version 2 or 0 to fail as `IncompatibleCheckpoint` and a magic with its first byte flipped to fail as `InvalidCheckpoint`.
- Frozen tests construct `Hit`, `QueryFilter`, `PhysicsLimits` and `PhysicsConfig` as struct literals, and existing test files are immutable ([process](../../PROCESS.md) 6.1f), so those structs cannot gain fields. No test matches `ColliderShape`, `PhysicsCommand` or `Capability` exhaustively, so new variants are safe.
- [Navigation](../../../crates/nav/src/lib.rs) builds meshes from fixed-point polygons with holes (`NavSource`; `triangulate` and `triangulate_simple` returning `Triangulation { vertices: Vec<Point>, triangles: Vec<[u32; 3]> }` with `Point = Vec2Fx`, deriving `Clone, Debug, PartialEq, Eq`; the public helpers in the 112-line `nav::geom`; `triangulate` requires holes strictly inside the outer loop and not touching each other, in `Vec2Fx` coordinates that must fit Q16.16) and from tile rectangles. [Draw items](../../../crates/game/src/draw.rs) have rectangles, ellipses, sprites and text but no polygon or line; `DrawItem` derives `PartialEq` but not `Eq`. `world::line_of_sight(map, start, end)` already exists for tiles ([ray](../../../crates/world/src/ray.rs)), and `TileMap` implements `Serialize` but not `Deserialize`.
- The Tiled and LDtk importers are not xtask commands: they are pure runtime parsers in [`world::import`](../../../crates/world/src/import/mod.rs) behind the default `import` feature, reading numbers through `serde_json` and `Value::to_string`, which goes through `f64`.
- The gate's float scan covers only `crates/fixed` and `crates/sim` ([static checks](../../../xtask/src/gate/checks/static_checks.rs)); `physics`, `nav` and `world` contain no floats today. The protected-path check guards `golden/`, `scenarios/`, `xtask/gate.toml` and, once the scorer is frozen, all of `xtask/` ([protected](../../../xtask/src/gate/checks/protected.rs)). Every changed test file must fail on the parent ([red/green](../../../xtask/src/gate/checks/red_green.rs)); only `--refactor`, `--coverage-only` and `--no-test-reason` (a step with no changed test file, which the reviewer passes) exempt a step, and `--coverage-only` accepts only added test files, `docs/LOG.md` and harness edits (`coverage_only_violations`).

## Crate ownership

| Crate | Owns | New dependencies |
| --- | --- | --- |
| `geom` (new, decision 1) | Fixed-point 2D kernels: `Convex`, `Contact`, `contact`, `CastHit`, `cast` and their helpers (moved from `physics`), segments with sidedness and ghost vertices, ring predicates, `round_div`, convex splitting, boolean subtraction with repair, polyline clipping, triangulation | `fixed` only |
| `world` | `world::shapes` (the shape layer, its base and its stitched boundaries), `world::stream` (residency and chunk vaults), `TileBase` and based tile maps, `world::import::{geojson, overpass, geo_rules}`, `draw_shapes` | `geom`; `serde_json` gains the `raw_value` feature |
| `physics` | `EdgeShape`, `ChainShape`, `Park`/`Unpark`, keyed IDs (`physics::keyed`), the extended encodings, the shape-to-collider mapping (`physics::shapes`), the streaming adapter (`physics::stream`), convex fracture (`physics::split`), the fixed backend's first query engine; re-exports the moved `geom` items under their old paths | `geom` |
| `nav` | `NavSource::from_shapes`; `triangulate` keeps its signature and errors as a wrapper over `geom::triangulate` | `geom` |
| `game`, `render` | `DrawItem::Polygon` and `DrawItem::Polyline` and their drawing | none |
| `xtask` | `import-map`; the float scan list | none |
| `linterna` | Facade re-exports of the new public types | none |

Dependency direction stays acyclic: `fixed` then `geom` then `world` then `physics` and `nav`.

## Contract seam

Signatures omit visibility, derives and bodies. Every new data type is `Clone + Debug + PartialEq + Eq` except: the two new `DrawItem` variants, which live in an enum that is only `PartialEq` (their fields are all `Eq`); and `StreamPolicy`, which borrows a `&dyn ShapePolicy` and a body set, so it is only `Clone + Copy` (a call parameter, never stored or saved). Serde: `fixed` has no serde dependency and stays that way, so every saved fixed-point field uses a `#[serde(with = ...)]` adapter writing raw integers, as physics does today (`raw_fx`, `raw_vec`, `raw_pos` in [backend](../../../crates/physics/src/backend.rs)); `world` gets the same adapters in a private `world::raw` module plus `raw_points`, which writes an `Arc<[Vec2Fx]>` as a sequence of raw `[x, y]` pairs and reads it into a `Vec` before converting to an `Arc`, so serde's `rc` feature is not needed. `geom` has no serde. `ShapeLayer`, `ShapeBase` and `TileBase` implement `Clone`, `PartialEq` and `Eq` by hand over their content only: a base compares by content hash and byte length, a layer by base reference, high-water mark, removed IDs and overlay, and neither the cached hash (a `OnceLock<StateHash>` replaced with an empty one by every `&mut self` method, so clones share nothing mutable) nor `revision` takes part. Saved types are `Serialize + Deserialize` with raw integers for fixed-point fields, like `PhysicsConfig`.

### `geom`

```rust
// Moved from physics in SM0-3 with identical behavior; physics re-exports the public ones.
struct Convex { /* core polygon (1 point, 2 points, or a strictly convex CCW polygon) inflated by radius */ }
impl Convex {
    fn from_parts(core: Vec<Vec2Fx>, radius: Fx) -> Result<Convex, GeomError>;   // validates
    fn from_parts_unchecked(core: Vec<Vec2Fx>, radius: Fx) -> Convex;           // trusted placement code only (physics place_shape)
    fn circle(radius: Fx) -> Convex; fn aabb(half: Vec2Fx) -> Convex;          // probes centred on 0
    fn core(&self) -> &[Vec2Fx]; fn radius(&self) -> Fx; fn center(&self) -> Vec2Fx;
    fn bounds(&self) -> (Vec2Fx, Vec2Fx); fn translate(&self, delta: Vec2Fx) -> Convex; fn inflate(&self, by: Fx) -> Convex;
}
struct Contact { point: Vec2Fx, normal: Vec2Fx, depth: Fx }
struct CastHit { toi: Fx, normal: Option<Vec2Fx> }
const CAST_STEP_BUDGET: usize = 64;
fn contact(first: &Convex, second: &Convex) -> Option<Contact>;
fn cast(moving: &Convex, target: &Convex, delta: Vec2Fx) -> Option<CastHit>;
// Solver helpers, public in geom::raw (doc-hidden), crate-private in physics today:
mod raw {
    struct ContactPoint { /* as in physics today */ }  struct ContactManifold { /* as in physics today */ }
    fn contact_manifold(first: &Convex, second: &Convex) -> Option<ContactManifold>;
    fn dot_raw(a: Vec2Fx, b: Vec2Fx) -> i128; fn cores_meet(first: &[Vec2Fx], second: &[Vec2Fx]) -> bool;
    fn closest_features(first: &[Vec2Fx], second: &[Vec2Fx]) -> (Vec2Fx, Vec2Fx, u128);
    fn radii(first: &Convex, second: &Convex) -> i64; fn length(distance_sq: u128) -> u32; fn unit(v: Vec2Fx) -> Vec2Fx;
}

// Added in SM0-3 (rounding and types) and SA (kernels).
fn round_div(numerator: i128, denominator: i128) -> Result<i128, GeomError>;   // Fixed rule 1
enum Sidedness { Two, One }   // One: only the front (right of a -> b) collides
struct Segment { a: Vec2Fx, b: Vec2Fx, ghost: [Option<Vec2Fx>; 2], sided: Sidedness }
fn front_normal(a: Vec2Fx, b: Vec2Fx) -> Vec2Fx;
fn segment_contact(mover: &Convex, segment: &Segment) -> Option<Contact>;
fn segment_cast(mover: &Convex, segment: &Segment, delta: Vec2Fx) -> Option<CastHit>;

enum RingSide { Inside, Boundary, Outside }
fn ring_area2(ring: &[Vec2Fx]) -> i128;                       // twice the signed area, CCW positive
fn ring_is_simple(ring: &[Vec2Fx]) -> bool;
fn point_in_ring(ring: &[Vec2Fx], point: Vec2Fx) -> RingSide;
struct Polygon { outer: Vec<Vec2Fx>, holes: Vec<Vec<Vec2Fx>> }
fn split_convex_polygon(core: &[Vec2Fx], point: Vec2Fx, direction: Vec2Fx) -> Result<[Option<Vec<Vec2Fx>>; 2], GeomError>;  // [left, right]
fn subtract_convex(target: &Polygon, cutter: &[Vec2Fx]) -> Result<Vec<Vec<Vec2Fx>>, GeomError>;   // rounded rings, never repaired; callers run repair
fn repair(rings: Vec<Vec<Vec2Fx>>, min_area2: i128) -> Result<Vec<Polygon>, GeomError>;   // Fixed rule 8
fn clip_polyline(points: &[Vec2Fx], cutter: &[Vec2Fx]) -> Result<Vec<Vec<Vec2Fx>>, GeomError>;   // the parts outside
struct Triangulation { vertices: Vec<Vec2Fx>, triangles: Vec<[u32; 3]> }
fn triangulate(outer: &[Vec2Fx], holes: &[Vec<Vec2Fx>]) -> Result<Triangulation, GeomError>;
fn triangulate_simple(outer: &[Vec2Fx]) -> Result<Triangulation, GeomError>;
fn subdivide(a: Vec2Fx, b: Vec2Fx, max_len: Fx) -> Result<Vec<Vec2Fx>, GeomError>;   // Fixed rule 2: interior points of the canonical subdivision
fn merge_shared_edges(rings: &[Vec<Vec2Fx>]) -> Result<Vec<Vec<Vec2Fx>>, GeomError>;     // drops exactly reversed edge pairs, rejoins the rest (rule 15, rule 16)
enum GeomError { TooFewPoints, NotConvex, NotSimple, Degenerate, HoleOutside, SelfIntersecting, OutOfRange, TooManyPoints }
```

### Physics additions

```rust
struct EdgeShape { a: Vec2Fx, b: Vec2Fx, ghost: [Option<Vec2Fx>; 2], sided: Sidedness }
struct ChainShape { points: Arc<[Vec2Fx]>, closed: bool, ghost: [Option<Vec2Fx>; 2], sided: Sidedness, first_segment: u32 }
enum ColliderShape { Convex(ConvexShape), TileMap { bounds: TileRect, solid: Vec<TileCoord> }, Edge(EdgeShape), Chain(ChainShape) }
const MAX_CHAIN_POINTS: usize = 4096;

enum PhysicsCommand { /* existing variants unchanged */ Park(BodyId), Unpark(BodyId) }
enum Capability { /* existing */ EdgeContacts, Parking }
struct FeatureHit { hit: Hit, segment: Option<u32> }   // first_segment + index inside the edge (0) or chain
trait PhysicsBackend {
    // existing methods unchanged; new methods with defaults
    fn raycast_feature(&self, start: WorldPos, delta: Vec2Fx, filter: QueryFilter) -> Result<Option<FeatureHit>, PhysicsError>;
    fn shape_cast_feature(&self, shape: &ConvexShape, start: Pose, delta: Vec2Fx, filter: QueryFilter) -> Result<Option<FeatureHit>, PhysicsError>;
    fn is_parked(&self, id: BodyId) -> bool;
}

// physics::keyed: IDs owned by the engine, outside the game's high-water sequence (decision 5)
const KEYED: u64 = 1 << 63;
const STREAM_BODY: BodyId;                                                      // KEYED | 0 << 60
const MAX_LAYER: u8 = 15;   // constructors return InvalidValue for a larger layer index
fn chunk_tiles(layer: u8, chunk: ChunkCoord) -> Result<ColliderId, PhysicsError>;  // KEYED | 1 << 60 | layer (4 bits) << 56 | x (28 bits) << 28 | y (28 bits)
fn shape_collider(layer: u8, id: ShapeId, ring: u16, piece: u16) -> Result<ColliderId, PhysicsError>;
                                                     // KEYED | 2 << 60 | layer << 56 | id (32 bits) << 24 | ring (9 bits) << 15 | piece (15 bits)
enum KeyedCollider { ChunkTiles { layer: u8, chunk: ChunkCoord }, ShapePiece { layer: u8, shape: ShapeId, ring: u16, piece: u16 } }
fn decode_collider(id: ColliderId) -> Option<KeyedCollider>;
fn is_keyed(raw: u64) -> bool;

// physics::shapes: the one mapping from shape layer to colliders, reconciled against topology
struct ShapeColliderSettings { filter: CollisionFilter, material: Material }
trait ShapePolicy { fn collider(&self, class: ShapeClass, flags: ShapeFlags) -> Option<ShapeColliderSettings>; }
fn shape_colliders(layer_index: u8, layer: &ShapeLayer, id: ShapeId, policy: &dyn ShapePolicy, origin: WorldPos)
    -> Result<Vec<(ColliderId, ColliderDef)>, PhysicsError>;          // all on STREAM_BODY; an unknown id is InvalidValue
fn sync_commands(world: &PhysicsWorld, layer_index: u8, layer: &ShapeLayer, changed: &[ShapeChange],
    policy: &dyn ShapePolicy, resident: &dyn Fn(ShapeId) -> bool) -> Result<Vec<PhysicsCommand>, PhysicsError>;

// physics::split (SA)
struct SplitLine { point: Vec2Fx, direction: Vec2Fx }       // collider-local
struct MassProperties { area_raw: i64, mass: Fx, centroid: Vec2Fx, inertia: Fx }   // centroid in the body frame, inertia about the centroid
fn mass_properties(shape: &ConvexShape, local: LocalPose, density: Fx) -> Result<MassProperties, PhysicsError>;
fn split_convex(shape: &ConvexShape, line: SplitLine, min_area_raw: i64) -> Result<Option<[ConvexShape; 2]>, PhysicsError>;
struct FractureIds { bodies: [BodyId; 2], colliders: [ColliderId; 2] }
fn fracture(world: &PhysicsWorld, collider: ColliderId, line: SplitLine, min_area_raw: i64, ids: FractureIds)
    -> Result<Option<Vec<PhysicsCommand>>, PhysicsError>;

// physics::stream (SB)
struct StreamState { parked: BTreeSet<BodyId> }        // the parks this adapter owns; saved and hashed (STP1)
struct StreamPolicy<'a> { tile_layer: u8, tiles: ShapeColliderSettings, shape_layer: u8, shapes: &'a dyn ShapePolicy, keep: &'a BTreeSet<BodyId> }
fn stream_bounds(config: &PhysicsConfig) -> ChunkBounds;
fn stream_config(config: &PhysicsConfig, max_focuses: u8, max_resident: u32) -> Result<StreamConfig, PhysicsError>;
struct StreamBatch { commands: Vec<PhysicsCommand>, plan: StreamPlan, state: StreamState }
fn stream_commands(world: &PhysicsWorld, game: &[PhysicsCommand], plan: &StreamPlan, residency: &Residency, state: &StreamState,
    map: &TileMap, layer: &ShapeLayer, policy: &StreamPolicy) -> Result<StreamBatch, PhysicsError>;   // batch goes after `game`
impl StreamBatch { fn parks(&self) -> &[BodyId]; fn unparks(&self) -> &[BodyId]; }
impl StreamBatch { fn commit(self, residency: &mut Residency, state: &mut StreamState) -> Result<(), StreamError>; }
fn tile_edit_commands(world: &PhysicsWorld, policy: &StreamPolicy, residency: &Residency, map: &TileMap,
    edited: &[TileCoord]) -> Result<Vec<PhysicsCommand>, PhysicsError>;   // after the map edits; before the batch
```

### `world::shapes`

```rust
struct ShapeId(pub u32);        // 0 is never valid; IDs are never reused
struct ShapeClass(pub u16);     // game-defined: road, water, building
struct ClassRange { min: u16, max: u16 }   // inclusive; ClassRange::ALL is 0..=65535
struct ShapeFlags(pub u16);
impl ShapeFlags {
    const SOLID: Self; const OPAQUE: Self; const ONE_SIDED: Self; const NAV_BLOCK: Self; const NAV_AREA: Self;
    const GAME_SHIFT: u32 = 8;  // bits 8..16 are the game's
    fn contains(self, other: Self) -> bool; fn union(self, other: Self) -> Self;
}
enum ShapeGeometry {
    Polyline { points: Arc<[Vec2Fx]>, closed: bool, ghost: [Option<Vec2Fx>; 2] },
    Filled { outer: Arc<[Vec2Fx]>, holes: Vec<Arc<[Vec2Fx]>> },
}
struct Shape { class: ShapeClass, flags: ShapeFlags, data: u32, anchor: WorldPos, geometry: ShapeGeometry }
enum WorldGeometry {
    Polyline { points: Vec<WorldPos>, closed: bool, ghost: [Option<WorldPos>; 2] },
    Filled { outer: Vec<WorldPos>, holes: Vec<Vec<WorldPos>> },
}
impl Shape {
    fn from_world(class: ShapeClass, flags: ShapeFlags, data: u32, geometry: WorldGeometry) -> Result<Shape, ShapeError>;
    fn validate(&self) -> Result<(), ShapeError>;
    fn rings(&self) -> u16;                      // 1 for a polyline, 1 + holes for a filled shape
    fn bounds(&self) -> WorldAabb;
}
/// One run of a shape's collision boundary after stitching (Fixed rule 15), anchor-relative. `ring` is 0 for a polyline or
/// an outer ring and `1 + hole index` for a hole; segment indices (`first_segment`, `ShapeHit::segment`) count per ring after
/// subdivision, and `piece` numbers a ring's runs from 0 in ascending `first_segment`.
struct BoundaryRun { ring: u16, piece: u16, first_segment: u32, points: Arc<[Vec2Fx]>, closed: bool, ghost: [Option<Vec2Fx>; 2], sided: Sidedness }
enum ShapeChange { Added(ShapeId), Removed(ShapeId), Replaced(ShapeId) }
struct ShapeFilter { require: ShapeFlags, exclude: ShapeFlags, classes: ClassRange }
struct ShapeHit { toi: Fx, shape: ShapeId, ring: u16, segment: u32, normal: Option<Vec2Fx> }
enum Cutter { Convex(Vec<Vec2Fx>), Circle { radius: Fx, sides: u8 } }   // relative to the cut position
struct ChunkBounds { min: ChunkCoord, end: ChunkCoord }                  // half-open: min <= c < end per axis

/// Immutable imported shapes with their spatial index, shared by every clone and save of the layers built on it.
struct ShapeBase { /* private: Arc'd shapes sorted by id, content hash; the spatial index from SA-7 */ }
impl ShapeBase {
    fn new(shapes: Vec<(ShapeId, Shape)>) -> Result<ShapeBase, ShapeError>;
    fn content_hash(&self) -> StateHash; fn byte_len(&self) -> u64;
}
struct ShapeLayer { /* private: Option<Arc<ShapeBase>>, overlay of added or replaced shapes, removed base ids, overlay index */ }
impl ShapeLayer {
    fn new() -> ShapeLayer;
    fn with_base(base: Arc<ShapeBase>) -> ShapeLayer;
    fn insert(&mut self, shape: Shape) -> Result<(ShapeId, ShapeChange), ShapeError>;
    fn insert_with_id(&mut self, id: ShapeId, shape: Shape) -> Result<ShapeChange, ShapeError>;   // id > high_water
    fn remove(&mut self, id: ShapeId) -> Result<ShapeChange, ShapeError>;
    fn get(&self, id: ShapeId) -> Option<&Shape>;
    fn iter(&self) -> impl Iterator<Item = (ShapeId, &Shape)>;   // ascending id, base and overlay merged
    fn len(&self) -> usize; fn high_water(&self) -> u32; fn revision(&self) -> u64;
    fn chunks(&self, id: ShapeId) -> Option<ChunkBounds>;          // tile chunks its bounds touch
    fn shapes_touching(&self, chunks: ChunkBounds) -> Vec<ShapeId>;  // ascending
    fn boundary(&self, id: ShapeId) -> Option<Vec<BoundaryRun>>;     // Fixed rule 15
    fn diff(&self) -> ShapeLayerDiff;
    fn from_diff(diff: ShapeLayerDiff, base: Option<Arc<ShapeBase>>) -> Result<ShapeLayer, ShapeError>;
    fn hash(&self, h: &mut StateHasher);                            // cached per revision; the `game::HashState` impl, not inherent
    // SA
    fn point_query(&self, at: WorldPos, filter: &ShapeFilter) -> Result<Vec<ShapeId>, ShapeError>;
    fn raycast(&self, start: WorldPos, delta: Vec2Fx, filter: &ShapeFilter) -> Result<Option<ShapeHit>, ShapeError>;
    fn shape_cast(&self, probe: &Convex, start: WorldPos, delta: Vec2Fx, filter: &ShapeFilter) -> Result<Option<ShapeHit>, ShapeError>;
    fn region(&self, area: WorldAabb, filter: &ShapeFilter) -> Result<Vec<ShapeId>, ShapeError>;
    fn line_of_sight(&self, start: WorldPos, end: WorldPos) -> Result<bool, ShapeError>;   // OPAQUE shapes
    fn cut(&mut self, cutter: &Cutter, at: WorldPos, filter: &ShapeFilter, min_area_raw: i64) -> Result<Vec<ShapeChange>, ShapeError>;
}
struct ShapeLayerDiff { version: u32, base: Option<BaseRef>, high_water: u32, removed: Vec<ShapeId>, shapes: Vec<(ShapeId, Shape)> }
struct BaseRef { hash: StateHash, len: u64 }
fn line_of_sight_with_shapes(map: &TileMap, layer: &ShapeLayer, start: WorldPos, end: WorldPos) -> Result<bool, QueryError>;  // tiles and shapes; world::line_of_sight stays tiles only
fn draw_shapes(layer: &ShapeLayer, view: WorldAabb, style: &dyn Fn(ShapeId, &Shape) -> Option<ShapeStyle>, list: &mut DrawList) -> Result<(), ShapeError>;
struct ShapeStyle { fill: Option<Rgba>, stroke: Option<(Rgba, Fx)>, layer: i8, draw_base: u32 }

const MAX_SHAPE_EXTENT: Fx;   // 4096 units on each axis
const MAX_SEGMENT: Fx;        // 128 units: the longest boundary segment after subdivision (rule 2)
const MAX_RING_POINTS: usize = 4096;  const MAX_HOLES: usize = 256;
const MAX_LIVE_SHAPES: usize = 1 << 20;   // live shapes in one layer; IDs run to u32::MAX - 1
const MAX_SHAPE_QUERY: Fx;    // 1024 units of ray or cast displacement
const MAX_REGION_SIDE: Fx;    // 4096 units
const MAX_REGION_RESULTS: usize = 65_536;
enum ShapeError {
    TooFewPoints, TooManyPoints, TooManyHoles, ZeroLengthSegment, ExtentTooLarge, Collinear,
    NotCanonical, NotSimple, HoleOutside, HolesTouch, GhostNotAllowed, FlagsNeedFilled, InvalidId, DuplicateId(ShapeId),
    UnknownShape(ShapeId), IdSpaceFull, TooManyShapes, QueryLimit, OutOfRange, CutDegenerate(ShapeId), InvalidCutter,
    BaseMismatch, InvalidDiff,
}
```

### Tile base

```rust
/// Immutable imported tile chunks between the generator and the edits, about 1 KiB per chunk in memory.
struct TileBase { /* private: Arc'd BTreeMap<ChunkCoord, Chunk>, content hash */ }
impl TileBase {
    fn new(chunks: BTreeMap<ChunkCoord, Chunk>) -> Result<TileBase, DiffError>;   // at most MAX_BASE_CHUNKS
    fn content_hash(&self) -> StateHash; fn byte_len(&self) -> u64;
}
const MAX_BASE_CHUNKS: usize = 262_144;   // 256 MiB in memory
struct TileMapDiffV2 { version: u32 /* always 2 */, base: BaseRef, seed: u32, generator_id: u32, chunks: Vec<ChunkChange> }
impl TileMap {
    fn with_base(self, base: Arc<TileBase>) -> Result<TileMap, DiffError>;   // only on a map with no edits yet
    fn base(&self) -> Option<&Arc<TileBase>>;
    fn based_diff(&self) -> Option<TileMapDiffV2>;                           // None for an unbased map
    fn from_based_diff(diff: TileMapDiffV2, base: Arc<TileBase>, generator_id: u32, generate: ChunkGenerator)
        -> Result<TileMap, DiffError>;                                       // BaseMismatch, UnsupportedVersion
}
enum DiffError { /* existing variants */ BaseMismatch, TooManyBaseChunks }
```

### `world::stream`

```rust
struct FocusId(pub u32);
struct Focus { at: WorldPos, load: u8, keep: u8 }          // Chebyshev radii in tile chunks, load <= keep <= 32
struct StreamConfig { max_focuses: u8, max_resident: u32, min_load: u8, bounds: Option<ChunkBounds> }
struct StreamPlan { focuses: BTreeMap<FocusId, Focus>, resident: BTreeSet<ChunkCoord>,
    unloaded: Vec<ChunkCoord>, loaded: Vec<ChunkCoord>, from_revision: u64 }   // unloaded and loaded ascending
struct Residency { /* private: config, committed focuses, resident set, revision */ }
impl Residency {
    fn new(config: StreamConfig) -> Result<Residency, StreamError>;
    fn plan(&self, focuses: &BTreeMap<FocusId, Focus>) -> Result<StreamPlan, StreamError>;   // pure
    fn commit(&mut self, plan: StreamPlan) -> Result<(), StreamError>;                         // StalePlan if revision moved
    fn focuses(&self) -> &BTreeMap<FocusId, Focus>;
    fn is_resident(&self, chunk: ChunkCoord) -> bool;
    fn resident(&self) -> impl Iterator<Item = ChunkCoord>;  // ascending
    fn prefetch(&self, ring: u8) -> Vec<ChunkCoord>;        // host hint only, by (distance, coord)
    fn hash(&self, h: &mut StateHasher);
}
struct ChunkVault<T> { /* private, BTreeMap<ChunkCoord, T> */ }
impl<T: Clone + Serialize + DeserializeOwned + HashState> ChunkVault<T> {
    fn new() -> Self; fn put(&mut self, chunk: ChunkCoord, value: T) -> Option<T>;
    fn take(&mut self, chunk: ChunkCoord) -> Option<T>; fn get(&self, chunk: ChunkCoord) -> Option<&T>;
    fn iter(&self) -> impl Iterator<Item = (ChunkCoord, &T)>; fn len(&self) -> usize; fn hash(&self, h: &mut StateHasher);
}
enum StreamError { InvalidFocus(FocusId), TooManyFocuses, LoadTooSmall(FocusId), TooManyResident { worst: u64, max: u32 },
    OutsideBounds(FocusId), InvalidConfig, StalePlan }
```

### `nav`

```rust
fn triangulate(outer: &[Point], holes: &[Vec<Point>]) -> Result<Triangulation, NavError>;   // unchanged signature, errors and output
fn triangulate_simple(outer: &[Point]) -> Result<Triangulation, NavError>;                  // unchanged
pub use geom::Triangulation;   // the same fields and derives as today, so the type is interchangeable
enum NavShapeError { Overlap { area: ShapeId, first: ShapeId, second: Option<ShapeId> }, Build(ShapeId, NavError) }
impl NavSource {
    /// One source per NAV_AREA filled shape touching `region`, ascending by ShapeId, in coordinates relative to `origin`.
    fn from_shapes(layer: &ShapeLayer, region: WorldAabb, origin: WorldPos, radius: Fx) -> Result<Vec<(ShapeId, NavSource)>, NavShapeError>;
}
```

### Import

```rust
// world::import (parsers, like Tiled and LDtk)
/// Two exact integers in 1e-7 of the input unit: degrees of latitude and longitude for Local,
/// northing and easting meters for Planar. Parsing accepts any value that fits i64.
struct GeoCoord { lat_e7: i64, lon_e7: i64 }
enum GeoGeometry { Point(GeoCoord), Line(Vec<GeoCoord>), Area { outer: Vec<GeoCoord>, holes: Vec<Vec<GeoCoord>> } }
enum GeoKey { Int(i64), Text(String) }   // any other JSON number id becomes Text of its raw text
enum GeoSource { Feature(Option<GeoKey>), Node(i64), Way(i64), Relation(i64) }
struct GeoFeature { source: GeoSource, part: u32, geometry: GeoGeometry, properties: BTreeMap<String, String> }
fn parse_geojson(json: &str) -> Result<(Vec<GeoFeature>, ImportReport), ImportError>;   // canonical order (rule 9)
fn parse_overpass(json: &str) -> Result<(Vec<GeoFeature>, ImportReport), ImportError>;  // canonical order (rule 9)
enum Projection {
    Local { origin: GeoCoord, world_origin: WorldPos, units_per_meter: Fx },
    Planar { origin: GeoCoord, world_origin: WorldPos, units_per_meter: Fx },   // origin: northing and easting
}
struct GeoRules { rules: Vec<GeoRule> }                    // JSON; first match wins
struct GeoRule { when: BTreeMap<String, String>, kinds: Vec<GeoKind>, shape: Option<(ShapeClass, ShapeFlags, u32)>, tile: Option<(Tile, Fx)> }
enum GeoKind { Point, Line, Area }
struct GeoImport { shapes: ShapeBase, tiles: TileBase, points: Vec<(GeoSource, ShapeClass, WorldPos)>, report: ImportReport }
struct ImportReport { matched: BTreeMap<u32, u32>, skipped: BTreeMap<String, u32> }
fn build(features: &[GeoFeature], projection: &Projection, rules: &GeoRules) -> Result<GeoImport, ImportError>;
```

`cargo xtask import-map --format geojson|overpass --rules <rules.json> (--origin <lat>,<lon> | --planar <north>,<east>) [--units-per-meter <n>] [--world-origin <x>,<y>] --in <file> --out <dir>` parses every decimal argument with the same exact decimal reader as JSON numbers (rule 9, never `f64`), and writes `shapes.base.json`, `tiles.base.json`, `points.json` and `report.txt`. A game loads the two base files once into `Arc`s and builds its layers on them.

### Drawing

```rust
enum DrawItem {
    // existing variants unchanged
    /// Filled triangles in world space; `indices` index `points`, which are offsets from `origin`.
    Polygon { origin: WorldPos, points: Vec<Vec2Fx>, indices: Vec<u32>, color: Rgba, layer: i8 },
    /// A stroke `width` units wide along `points` (offsets from `origin`), bevel joins, closed when `closed`.
    Polyline { origin: WorldPos, points: Vec<Vec2Fx>, width: Fx, closed: bool, color: Rgba, layer: i8 },
}
```

## Fixed rules

1. **Numbers.** No `f32`, `f64` or float literal anywhere in `geom`, `physics`, `nav` or `world`; the gate's float scan covers those crates whole from SM0-1. Moved kernels keep their existing arithmetic and rounding exactly. Every kernel and value this contract adds widens products to checked `i128` before any division or narrowing, and its only rounding of a computed value is `round_div(n, d)`. `round_div` requires `d > 0` and returns `GeomError::OutOfRange` for `d <= 0`; it returns the nearest integer to `n / d` with exact halves going toward negative infinity, computed as `(2n + d - 1).div_euclid(2d)` with `2n`, `2n + d - 1` and `2d` checked, and any overflow is `OutOfRange`. A caller whose denominator may be negative (a signed cross product, for example) normalizes first by negating both `n` and `d` with checked negation; a zero denominator is that caller's degenerate case and is reported as its own error before calling. Callers convert `OutOfRange` into their own `OutOfRange` or `LimitExceeded`. Angles for circular cutters come from `fixed::Angle` sine and cosine at `round_div(k * 2^32, sides)`. A result that leaves its range is an error, never a wrap.
2. **Canonical shapes.** A shape's `anchor` is the rebased `WorldPos` of its bounds' minimum corner, so every offset is in `0..=MAX_SHAPE_EXTENT` on each axis. Filled outer rings wind counterclockwise and holes clockwise (+Y up); each ring starts at its lexicographically smallest `(x, y)` vertex, holes are sorted by that vertex, and a ring has no repeated or collinear consecutive vertices. Open polylines keep their authored direction and first point. Closed polylines keep their direction and start at their lexicographically smallest `(x, y)` point. No polyline has a repeated consecutive point or a segment that reverses onto the previous one; a closed polyline needs three points and has no ghosts. Ghosts are allowed only on open polylines flagged `ONE_SIDED`, and a shape's bounds (and so its anchor and its `MAX_SHAPE_EXTENT` check) include its ghost points. `NAV_AREA` and `NAV_BLOCK` require a filled shape. Rings are simple and holes lie strictly inside the outer ring and touch neither it nor each other. Stored geometry has no length cap per segment (only `MAX_SHAPE_EXTENT` on the whole shape) and never holds collinear consecutive vertices, so a straight edge of any length is one stored segment. **Canonical subdivision** happens in one place, `ShapeLayer::boundary` (rule 15), which every collision reader uses: a stored segment from `a` to `b` longer than `MAX_SEGMENT` becomes the fewest equal parts `n` with `|b - a| <= n * MAX_SEGMENT` (tested exactly in squared raw units), with interior points `a + round_div(k * (b - a), n)` per axis for `0 < k < n` (`geom::subdivide`). Because `n * MAX_SEGMENT >= |b - a|` bounds each axis too and `MAX_SEGMENT` is a whole number of raw units, every part is at most `MAX_SEGMENT` on each axis (the guarantee is per axis; rounding can make a part's Euclidean length slightly exceed `MAX_SEGMENT`, for example `a = 0`, `b = (11863283, 11863283)` raw with `n = 2`). Subdividing `b` to `a` gives the same points, because `round_div(-k d, n) + d = round_div((n - k) d, n)` exactly for an integer `d`, so a shared edge subdivides identically from both sides. Boundary segment indices (`ShapeHit::segment`, `FeatureHit::segment`, `first_segment`) count segments after subdivision. `from_world`, `repair`, import and `cut` all produce stored geometry, so none of them subdivides, and a cutter or clip line of any length is fine. `Shape::from_world` produces exactly this form, so equal geometry gives equal bytes and equal hashes whatever vertex the author started from. Deserializing validates every rule before replacing state.
3. **Shape IDs, base and saves.** `insert` takes `high_water + 1`; `insert_with_id` requires `id > high_water` (anything else is `InvalidId`, so an ID can never be reused) and sets the high-water mark to `id`; reaching `u32::MAX` is `IdSpaceFull`. `MAX_LIVE_SHAPES` limits live shapes at once (`TooManyShapes`), not IDs. A layer built on a `ShapeBase` starts with the base's shapes and its high-water mark at the base's largest ID; editing a base shape records it in the overlay (replaced or removed) and never touches the base. From SA-7 the base holds its own spatial index, built once and shared, and the layer keeps a small index for its overlay; before SA-7, lookups scan. A save (`ShapeLayerDiff`, version 1) holds the base reference (content hash and byte length), the high-water mark, the removed base IDs and the overlay shapes, all sorted; loading with a different base is `BaseMismatch`. The content hash is the `StateHash` of the base's canonical bytes, computed once when the base is built. The layer hash writes a domain tag (`SHP1`), the base reference, the high-water mark, the removed IDs and every overlay shape in order with explicit lengths, and is cached until `revision` changes; `revision` itself is never hashed. Spatial indexes are caches: no query result may depend on one.
4. **Shape queries.** Results are ordered and tied like physics fixed rule 4: closed segments, endpoint hits included, an initial interior overlap at time zero with no normal, time quantized toward the start, and ties broken by time, then `ShapeId`, then ring, then segment index. A cast or ray that starts inside a filled shape (not on its boundary) hits it at time zero. Otherwise casts and rays run `geom::segment_cast` over each matching shape's stitched boundary runs (`boundary`, rule 15) exactly as physics does over the same runs as chains: filled boundaries are one-sided and face out of the solid, polylines are two-sided unless flagged `ONE_SIDED`. `point_query` returns filled shapes only, boundary included; `region` returns every shape whose geometry touches the closed area. `ShapeFilter::classes` is an inclusive class range. Displacement is at most `MAX_SHAPE_QUERY`, a region side at most `MAX_REGION_SIDE`, and a region with more than `MAX_REGION_RESULTS` matches is `QueryLimit`.

   **Agreement with physics.** The segment kernels are exactly translation-invariant: adding the same integer vector to the mover, the segment and its ghosts changes no time or normal, so the layer (working relative to each anchor) and physics (working relative to the origin) compute the same values. A cast or ray **starts outside** when, at time zero, the probe (a point for a ray) touches no boundary segment of a matching shape and its core centre is not inside any matching filled shape. For such a cast or ray, a layer and a physics world holding only that layer's shapes as streamed chains report the same time, hit point, normal, shape, ring and segment. This holds because physics reports a chain hit's segment as `first_segment` plus its index within the run, which is the ring's segment index, and because its tie order (time, collider ID, segment) equals (time, shape, ring, segment): the keyed collider ID orders by shape, then ring, then piece, and pieces within a ring are numbered in ascending `first_segment` (rule 15). Both use the single corner rule of rule 5. Starts inside a filled shape differ by design: the layer reports time zero, while physics sees one-sided chains facing out and passes through from behind.
5. **Edges and chains.** They attach only to static or kinematic bodies (anything else is `InvalidValue`), are always `ColliderKind::Solid`, are never sensors, and never collide with tile maps, edges or chains. Points are relative to the collider's local pose. The local offset of an edge or chain may lie anywhere inside the scene extent (the `max_shape_extent` offset limit applies only to convex and tile colliders); a chain has `2..=MAX_CHAIN_POINTS` points (three or more when closed), every segment is non-zero and within `max_shape_extent` on each axis (`within_axes(b - a, max_shape_extent)`, the same per-axis rule as every other shape limit), and every placed point, ghosts included, lies inside the scene extent; `SetKinematicTarget` on a kinematic body carrying edges or chains re-checks every placed point at the target pose and is `InvalidValue` if one would leave the scene extent. Ghosts on chains are not segments, so no segment-length check applies to them. A chain's segments carry the boundary's subdivided points, so `max_shape_extent >= MAX_SEGMENT` keeps every boundary segment legal. A chain is a sequence of segments in which each interior segment's ghosts are its neighbors; a closed chain wraps; an open chain's end ghosts come from `ghost`. Ghosts require `Sidedness::One`. Two-sided segments have round ends and no smoothing.

   **The corner rule** (in `geom`, shared by physics and the layer). A one-sided segment yields a contact or cast hit only while the mover's core centre is strictly in front of the segment's line (for a cast, at the start of the cast, and only when the displacement has a negative dot product with the front normal). Its normal is the face normal when the closest feature is interior to the segment. At a vertex with a ghost: when the corner is convex (the turn from the ghost segment to this one is to the left), a normal inside the closed cone between the two face normals is kept and any other normal yields nothing from this segment, because the neighbor owns it; when the corner is flat or concave, the normal is this segment's face normal, with depth measured along it. At a vertex without a ghost the round-end normal is kept only if it points to the front. When two segments of one chain report the same time, the lower segment index wins. So a box sliding along a straight chain sees only the face normal at every seam. The character controller additionally lets a start within its skin behind a one-sided segment pass, as for one-way platforms, and `drop_through` may name an edge or chain. CCD treats segments as thin solids. Debug drawing emits each segment as a `Shape` segment.
6. **Keyed IDs.** An ID with bit 63 set is keyed. Keyed IDs skip the high-water rule, may be inserted again after removal, and are rejected while live, so the same static content always gets the same IDs whatever order or tick it loads in. Only `physics::keyed` constructors produce them, and the encodings above are frozen: bits 60 to 62 hold the kind and bits 56 to 59 a layer index (0 to `MAX_LAYER`, and the constructors and `stream_config` return `InvalidValue` above it), so several tile layers and shape layers stream into one world without colliding; `chunk_tiles` packs both chunk axes as 28-bit two's complement, which covers every valid `ChunkCoord`. Unkeyed IDs keep every existing rule and their high-water marks ignore keyed IDs. A game that already used IDs with bit 63 set would see those IDs lose the high-water rule; no existing game, test or trace does. A joint naming a keyed body is `InvalidCommand`. A keyed collider removed and inserted again in one batch is a new collider: its warm-start rows are dropped, and each sensor pair it was in emits `Exit` and then `Enter` in that tick, sorted with the other events by pair.
7. **Keyed tile seams.** For tile-map colliders on a keyed body only, a tile face is internal, and produces no contact or cast normal, when the neighboring cell is solid in the same collider or in another tile-map collider on that body with an equal filter and material. Streamed chunk colliders all hang on `STREAM_BODY`, so a body crossing a chunk border never snags. Tile colliders on game bodies keep today's rule, so no existing trace changes.
8. **Splitting and cutting.** `split_convex` accepts boxes, AABBs and polygons (circles and capsules are `InvalidValue`) and cuts along the line through `point` along `direction`. The two crossing points round by rule 1; each piece then rotates to its canonical first vertex and drops repeated vertices, collinear vertices and any vertex that rounding made reflex or flat (cross product of its neighbors at most zero), repeating until the piece is strictly convex. It returns `[left, right]` of `direction`, or `None` when the line misses, a piece keeps fewer than three vertices, a piece's area is below `min_area_raw`, or a piece needs more than `max_polygon_vertices`. Pieces stay in the parent collider's frame.

   `mass_properties` computes area, centroid and second moment about the centroid in checked `i128`; each value rounds once by rule 1, and a mass or inertia that does not fit `Fx` is `LimitExceeded`. At density 1 the inertia overflows first: a square of side `s` has inertia `s^4 / 6`, which passes 32,767 near `s = 21` units, while mass passes it only near `s = 181`. `fracture` requires a dynamic body with that single collider and no joints. Because a dynamic body rotates about its origin and has no centre-of-mass offset, each piece's body origin is its own centroid: the piece's vertices are first expressed in the parent's body frame (through the collider's local pose, one rule 1 rounding per coordinate), its centroid `c` is computed and rounded by rule 1, its vertices are re-expressed relative to `c` (exact), the convexity repair of `split_convex` runs again because the rotation's rounding can make a vertex reflex or flat (a piece left with fewer than three vertices or under `min_area_raw` makes the whole fracture `Ok(None)`), and its collider gets the identity local pose. The piece body has the parent's angle, position `o + R c` (the parent's pose transform, as for any body point), linear velocity `v + tau w x (R c)` (that is `v + tau (-w (R c).y, w (R c).x)`) and the parent's angular velocity `w`. `Velocity::angular` is in turns per second, which is how the integrator applies it, so the lever term carries `tau = 2 pi`, taken as the fixed raw constant 411,775 (`2 pi` in Q16.16), with the product rounded once by rule 1; every material point then keeps its velocity up to rounding. (The fixed solver's `point_velocity` multiplies turns by the lever as if they were radians; that is a separate physics bug, queued outside this contract, and fracture does not use it.) `fracture` refuses an `Aabb` collider with `InvalidValue`, because an axis-aligned box does not rotate with its body, and returns `Ok(None)` without changing anything when a piece's vertices would lie more than `max_shape_extent` from its centroid on either axis. A piece's mass is the parent's mass times its area over the parent's area (rule 1), and its inertia is its mass times its second moment about its centroid over its area. `fracture` emits `RemoveBody` and then, for each piece in order, `InsertBody` and `InsertCollider` with the parent's filter, material and kind.

   `ShapeLayer::cut` subtracts the cutter from every filled shape and clips every polyline that matches the filter and touches it, in ascending `ShapeId`. A target whose geometry the cut leaves unchanged keeps its ID and reports nothing. Otherwise the piece containing the target's canonical first vertex keeps the target's ID (`Replaced`), or the target is `Removed` if no piece does, and every other piece gets a new ID (`Added`) in the order of its canonical first vertex. Pieces under `min_area_raw` are dropped and new polyline ends have no ghosts. `subtract_convex` and `clip_polyline` only compute and round (rule 1) and never call `repair`; `cut` and SB-14 pass their rings to `geom::repair`, so tests 27 and 28 freeze unrepaired rings and nothing changes when SA-14 lands. Intersections round by rule 1, then `geom::repair` runs: (1) drop repeated consecutive vertices and collinear vertices; (2) find the first pair of crossing or touching non-adjacent segments in (ring, segment, segment) order, split the ring at that point (rounded by rule 1) into two rings, and return to (1), at most 64 times per target; (3) classify each ring by signed area, outward rings as outers and inward ones as holes, assign each hole to the smallest outer that strictly contains its first vertex, and drop rings whose absolute doubled area is below `min_area2`; (4) canonicalize and validate. If any target still fails, the whole cut changes nothing and returns `CutDegenerate` naming the first failing target. A cutter is convex, counterclockwise, at most 64 points and at most `MAX_SHAPE_EXTENT` across; a circle has 8 to 64 sides. For a valid cut the area removed differs from the exact area of the intersection by at most the target's vertex count plus the cutter's, times one raw unit times the target's perimeter in raw units.
9. **Import.** Numbers are read from their raw JSON text through `serde_json::value::RawValue`, never through `f64` or `to_string`, into exact integers in 1e-7 units. An exponent (`1.5e2`, `-3E-4`) shifts the decimal point exactly; an exponent outside plus or minus 30 is an `ImportError`. More fractional digits than seven round half to even on the decimal digits, and a value that does not fit `i64` is an `ImportError`. Parsing applies no range check, so planar meter input is never rejected. `Projection::Local` skips and reports (`out_of_range`) a coordinate with latitude outside plus or minus 90 degrees or longitude outside plus or minus 180, and maps the rest to raw units from the world origin as `y = round_div(dlat_e7 * 111_319_490_793 * upm_raw, 10^13)` and `x = round_div(dlon_e7 * 111_319_490_793 * cos_raw * upm_raw, 10^13 * 65_536)`, where `upm_raw` is `units_per_meter` in Q16.16 and `cos_raw` is `fixed::Angle(bits).cos()` for `bits = round_div(lat0_e7 * 2^32, 3_600_000_000)` taken modulo `2^32`. `Planar` subtracts its `origin` first and maps `y = round_div((north_e7 - origin.lat_e7) * upm_raw, 10^7)` and `x` the same from easting, so national grid coordinates in the millions of meters map near the world origin. A feature with any projected point whose Chebyshev distance from the world origin exceeds 100 km (`100_000 * upm_raw` raw units on either axis) is skipped and reported as `far`.

   Property values become strings: strings as they are, numbers as their raw JSON text, `true`, `false` and `null` as those words, and arrays and objects as their raw text with whitespace outside strings removed. Both parsers return features in one canonical order, and `build` applies them in (matched rule index, that order, part). GeoJSON orders features with an `id` first (integer IDs that fit `i64` ascending, then text IDs ascending, where any other JSON number ID is text of its raw JSON), then features without one; ties, including equal IDs, break by the canonical bytes of their geometry in 1e-7 units (rings rotated as in rule 2) and then their sorted properties, so the order never depends on the file's feature order. Overpass coordinates are always degrees, so Overpass parsing refuses a latitude outside plus or minus 90 or a longitude outside plus or minus 180 with an `ImportError`. Both parsers refuse with an `ImportError` any input whose emitted features cost more than `MAX_OUTPUT_PER_INPUT_BYTE` (16) times the input length, where each emitted feature or part costs a fixed 64, each coordinate 16, and each property and text ID its bytes, so a way shared by many relations or a feature split into many parts cannot amplify the output. Overpass orders by element kind (node, way, relation) and OSM ID. Untagged nodes and ways are only geometry for other elements, not features. A tagged closed way (first node equal to the last, at least three distinct nodes) follows the OSM wiki's area tag conventions: `area=yes` makes it an area and `area=no` a line; otherwise a tag with an area key (`building`, `building:part`, `landuse`, `natural`, `leisure`, `amenity`, `water`, `place`, `shop`, `tourism`) other than a linear tag makes it an area, a linear tag (`highway`, `barrier`, `railway`, `waterway`, `power=line`, `natural=coastline`, `natural=tree_row`) makes it a line, and a closed way with neither kind of tag is an area. Open ways are lines. Overpass ways take their geometry from `out geom` when present and otherwise from node elements in the same file; a way missing a node is skipped (`missing_node`). Multipolygon rings join member ways of the same role end to end in ascending way ID, starting each ring from the lowest unused way; an unclosed ring is skipped (`unclosed_ring`). A multipolygon with several outer rings yields one `Area` per outer ring, numbered as `part` in the order of each outer ring's canonical first vertex; each inner ring attaches to the smallest outer ring that strictly contains its first vertex, and an inner ring that no outer contains is skipped (`orphan_inner`). GeoJSON `MultiPolygon` and `MultiLineString` parts are numbered in the same way. Geometry that projects to an invalid shape (too few points, self-intersecting, degenerate) is skipped (`invalid_geometry`). Each feature takes the first rule whose every `when` key matches (a value of `*` matches any value). Shapes get IDs in application order from 1. Long segments stay single stored segments (rule 2), except that a single segment longer than `MAX_SHAPE_EXTENT` on either axis (a third of it, rounded down in raw units, for a line flagged `ONE_SIDED`, whose pieces include both neighbouring ghost points in their bounds) first gets exact intermediate points by rule 1, `n = ceil(max(|dx|, |dy|) / limit)` parts, each intermediate point a forced split, so the line can be split into valid shapes. Long lines split at `MAX_RING_POINTS` points or `MAX_SHAPE_EXTENT`; a split line flagged `ONE_SIDED` carries ghost vertices across each split so the pieces stay smooth, and a two-sided one does not (ghosts are invalid on it, and its round ends meet). Areas larger than `MAX_SHAPE_EXTENT` are skipped (`oversized`) until SB-14 clips them, and so, before any validation, is an area with more than `MAX_HOLES` holes or a ring over `MAX_RING_POINTS` points or the extent. A tile rule sets every tile whose centre is inside an area (boundary included) or within half the width of a line (closed), later features overwriting earlier ones. Rasterization is bounded per import: at most `MAX_BASE_CHUNKS` distinct chunks, at most `MAX_TILE_WORK` work (scanline rows times edges for an area, rows times candidate columns for a line, charged before the work, whether or not it sets tiles), and a tile-only area with more than `MAX_HOLES` holes or a ring over `MAX_RING_POINTS` points is skipped as `oversized`; past either bound the import is an `ImportError`. Imported tiles become a `TileBase` and imported shapes a `ShapeBase`; neither is ever stored as edits. The same input and arguments always give byte-identical output files.
10. **Residency.** For focus `f` at chunk `c(f)` (the tile chunk containing `f.at`), `want = { c : some f has cheb(c, c(f)) <= f.load }` and `keep = { c : some f has cheb(c, c(f)) <= f.keep }`. A plan computes `resident' = want ∪ (resident ∩ keep)`, a function of the committed resident set and the given focuses only, and lists the differences in ascending order. Within a tick nothing depends on order: focus IDs, map iteration and the order the game built the focus map in cannot change the plan. Across ticks the result depends on history through `resident` (that is the hysteresis), so two runs reach the same resident set only when their committed sets and focuses agree. `plan` rejects a focus outside the world, a focus whose `load` is below `min_load`, a keep square that leaves `bounds`, and a focus set whose worst case (the sum of `(2 keep + 1)^2`) exceeds `max_resident`. `commit` applies a plan made from the current revision and is the only mutation; a plan that is never committed changes nothing. Loading has no per-tick budget. Host IO is never visible to the simulation: a disk-backed host either has the data or stalls the frame, and `prefetch` is a read-only hint. Residency saves and hashes its config, focuses and resident set (`STR1`).
11. **Saved chunk state.** A game's chunk state is its `TileMap`, its `ShapeLayer`, its `Residency`, its `StreamState`, any `ChunkVault<T>` it keeps for per-chunk entities (saved and hashed sorted by chunk, `VLT1`), and its physics checkpoint. A based tile map looks up edits, then the base, then the generator; it keeps an edit only where the chunk differs from base or generator. `based_diff` saves it as `TileMapDiffV2` (version 2, with the base reference) and `from_based_diff` loads it, refusing a different base with `BaseMismatch` and any version other than 2 with `UnsupportedVersion`. On a based map, `Serialize` writes the `TileMapDiffV2` (base reference plus edits, never the base's chunks), so game state containing a based map stays small; `diff()` still returns a version 1 `TileMapDiff` with every base chunk written out as an edit, for callers that need a save loadable without the base. An unbased map saves, loads and hashes exactly as today (`WOR1`, version 1, and `from_diff` still rejects versions 0, 2 and `u32::MAX`); a based map hashes under `WOR2` with the base reference before the seed, generator and edits. Unloading a chunk deletes nothing from the map or layer; reloading builds the same colliders from the same data.
12. **Parking.** `Park(id)` takes a kinematic or dynamic body out of the simulation: no integration, contacts, joint solving, sensors, queries or debug drawing, with its definition, colliders, joints, pose, velocity and sleep history kept in the checkpoint. Static bodies and keyed bodies cannot be parked (`InvalidCommand`). Parked bodies, and bodies parked in the same batch, are exempt from every wake: the wake on collider removal (rule 14) and the global wake of every dynamic body that `EditTiles` performs today ([solver](../../../crates/physics/src/solver.rs) `EditTiles` arm) skip them, and they keep their stored sleep state until unparked. No legacy state has a parked body, so this changes no frozen hash. `Unpark(id)` puts it back exactly as parked, at the start of the tick's solve. Parking a body emits `Exit` for every sensor pair it is in, and unparking emits `Enter` for every sensor pair it overlaps at the start of that solve; both sort with the tick's other events by pair, and a body parked and touching nothing emits nothing. A park is rejected unless every joint on the body connects to a static body, a body parked in the same batch, or a body already parked; unpark has the same rule with unparked in place of parked. A joint to a static body is not solved while its body is parked and resumes with its stored state. On a parked body, `SetVelocity`, `ApplyImpulse`, `SetKinematicTarget`, `Park`, `MoveCharacter` and `SetFilter` or `EditTiles` on its colliders, and inserting a collider or joint on it, are `InvalidCommand`; `RemoveBody`, `RemoveCollider`, `RemoveJoint` and `Unpark` are allowed, and `Unpark` on a body that is not parked is `InvalidCommand`. `body()` on a parked body returns its parked pose and velocity with `sleeping` as stored; `is_parked` tells the two apart.
13. **Simulated area.** Every offset, half extent and vertex is limited to `E = max_shape_extent` per axis, so after rotation a convex collider reaches at most `2 * sqrt(2) * E` from its body origin on either axis. `REACH` is the smallest whole number of units `r` with `r^2 >= 8 E^2`, computed exactly from raw values (363 units for the default `E` of 128). A body's radius is the smallest whole number of units `r` with `r^2` at least the squared distance from its origin to every point of its colliders (core points plus radius), so `r <= REACH`. Its grown bounds are the square centred on its origin with half side `r + max_motion`. The square is rotation-invariant, which matters because a body may turn by up to a full turn in one tick (`validate_velocity`) and the integrator applies that turn at once, so it covers every place integration can carry the body's colliders in the coming tick. Position correction can push a body slightly further; the coverage is therefore approximate for contacts, and the guarantee below states the condition it needs instead of relying on it. The adapter considers kinematic and dynamic unkeyed bodies. A considered body is **unparkable** when it carries an edge, chain or tile-map collider. Park groups are the connected components of the graph whose edges join two considered bodies that share a joint or whose grown bounds overlap; joints to static bodies add no edge and never block a park. A group with any member named by the game's commands this tick, or containing a body the game parked itself, stays as it is (parked or simulated) for this tick (rule 14). Otherwise a group is simulated while every member's grown bounds lie inside resident chunks, any member is in `keep`, or any member is unparkable, and parked otherwise. Static and keyed bodies are never in a group and never parked. `stream_config` sets `min_load` to the smallest radius with `min_load * 16 >= REACH + max_motion + 16` (the largest reach, the motion margin, and one chunk of slack for where the focus sits inside its chunk), so the grown bounds of a body whose origin lies in a focus's chunk fit inside that focus's `load` square; the body is simulated if its whole group's grown bounds are resident too. `stream_config` returns `PhysicsError::InvalidValue("stream config")` when `min_load` exceeds the keep cap of 32. With the default `PhysicsConfig`, `min_load` is 28 (443 units). Guarantee: a group whose members' grown bounds lie inside resident chunks at every tick of a streamed run, that in a fully loaded run never comes within its grown bounds of a body the streamed run parked, where every member's movement in each tick, position correction included, stays within `max_motion`, where no tick of either run reaches the global `ccd_budget` (the budget is shared by all bodies, so a run with more bodies awake can deny CCD to a different body), and where neither run applies `EditTiles` (which today wakes every dynamic body in the world, so the two runs would wake different sets; `EditTiles` itself is not changed), follows exactly the per-tick trajectory it follows in the reference run. The reference run is the same game with the same adapter and policy, its `Residency` holding every chunk in `stream_bounds` from tick 0 (a config whose `max_resident` allows that), so it has the same keyed colliders on the same `STREAM_BODY` and never parks anything. A parked body is invisible to contacts, so the guarantee says nothing about groups that interact with parked content. Groups are found with a sort and sweep over grown squares, `O(n log n)` per tick.

    **Known limitation: dense crowds.** Proximity closure chains touching bodies, so a dense horde forms one group, and that group is parked whole as soon as any member's grown bounds leave the resident chunks, freezing members near the player. The adapter's parking is meant for sparse props and debris. Games with crowds stream those entities themselves: keep crowd bodies out of the adapter by listing them in `keep` while they matter, and save or despawn them per chunk through a `ChunkVault` (the adapter never touches bodies it did not park). A smarter crowd split is future work and would need its own determinism argument.
14. **Streaming adapter.** `stream_config` requires a tile-aligned `origin` (whole units on both axes, which is all chunk-aligned keyed tile colliders need; the default zero origin qualifies) and `max_shape_extent >= MAX_SEGMENT` (so every layer segment is a legal chain segment), and returns `PhysicsError::InvalidValue("stream config")` for a `max_resident` whose tile colliders alone would exceed `max_colliders` minus 1 or `max_commands` for a full turnover (`2 * max_resident + 1`), or when one focus at `min_load` with every chunk solid (`(2 min_load + 1)^2` chunk colliders at the measured 2,122 bytes each in a checkpoint) would exceed `max_checkpoint_bytes`. Chunks with no solid tile get no collider, so real maps use far less; the checkpoint size is enforced per batch from the actual state instead of from the worst case. The default `PhysicsConfig` therefore accepts `max_resident` up to 8,191, which holds two focuses at `min_load` (2 x 57^2 = 6,498 chunks), and one fully solid focus at `min_load` needs about 6.9 MB of the 16 MiB budget. `stream_bounds` is the scene envelope in whole tile chunks, inset by `MAX_SEGMENT` on every side, so a ghost (at most one subdivided segment beyond a resident shape's run end, rule 15) always lies inside the scene extent. `stream_commands` takes the game's own commands for this tick and builds a batch that goes after them in the same step. A body any game command names (including one it inserts or removes) is left out of this tick's parks and unparks, and its group stays as it is for this tick; a body the game removes leaves `StreamState`. `StreamBatch::parks` and `unparks` expose the bodies the batch changes. It builds the whole batch from the plan without changing anything. Reconciliation runs against the topology as it will be after the game's commands: `stream_commands` stages them on a copy of the world's `CommandState` through `CommandState::stage` and reads that staged topology. It first reconciles `StreamState` with it: a body the adapter parked that the game has since removed or unparked leaves `StreamState`. It never parks or unparks a body that the game parked itself (parked but not in `StreamState`); if the game unparks it, the usual rules apply from then on. It checks that every resident chunk lies in `stream_bounds` and that the game's commands plus the batch fit `max_commands` together, counting every command (the game's, tile and shape collider removes and inserts, parks and unparks) and the resulting collider count fits `max_colliders`, and fails with `LimitExceeded` and nothing changed otherwise. A shape is resident while it lies wholly inside `stream_bounds` and touches a resident chunk. The batch is, in order: `Park` for every group that is no longer simulated, ascending by lowest body ID, each body recorded in the batch's `StreamState`; `RemoveCollider` for keyed colliders of this policy's layers that the topology holds and the plan no longer wants or wants differently, ascending; `InsertBody(STREAM_BODY)` at the origin if absent; `InsertCollider` for wanted keyed colliders the topology lacks, ascending (a tile collider only for a chunk with at least one solid tile, with the chunk's 16 by 16 bounds and its sorted solid tiles, and removed again when an edit leaves the chunk empty; shape colliders on `STREAM_BODY` with `local_pose.offset` at the shape's anchor relative to the origin); then `Unpark` for every group in `StreamState` that is simulated again, ascending. The game steps the physics world with the batch and calls `StreamBatch::commit` only when the step succeeds. After any failure `Residency` and `StreamState` are unchanged; because wanted colliders are reconciled against `world.topology()`, not earlier diffs, the game may retry next tick with the same or smaller focuses and converges, and a structural failure (too many shapes in range) reports the counts so the game can lower its radii. The fixed backend rejects any batch whose committed checkpoint would exceed `max_checkpoint_bytes` with `LimitExceeded` instead of reaching the `expect` in `snapshot`. `tile_edit_commands` is called after the game applies its edits to the map and reconciles against `world.topology()`, as `stream_commands` does, since the map alone cannot tell a chunk that gained its first solid tile from one that kept one (clearing its only solid tile A and setting B leaves the same map as setting B in an empty chunk). It emits, ascending by chunk, for each resident chunk an edited tile lies in: `EditTiles` with the edited tiles' new solidity when the topology holds the chunk's collider and the chunk still has a solid tile, `RemoveCollider` when it holds it and the chunk is now empty, and `InsertCollider`, built exactly as `stream_commands` builds it from the policy's tile settings and the config origin, when it lacks it and the chunk now has a solid tile. The game sends these as its own commands in the same step, before the stream batch, which stages them. Removing a keyed, edge or chain collider wakes every body whose island had a contact with it in the previous tick, so a cut or an unloaded chunk drops a sleeping stack; removing any other collider keeps today's behavior, so the frozen replay hashes hold. This wake lands in three places, each asserted once; the keyed and parked parts land before the streaming adapter's tests (41 to 44), and the edge and chain part only concerns edges and chains, which those tests never use: for keyed convex and tile colliders in SM0-6 (test 7), for edges and chains in SA-3a, where the fixed backend first accepts them (test 17), and the parked exemption from it and from the `EditTiles` global wake in SB-3, where parking first exists on the fixed backend (test 38).
15. **Shape colliders and seams.** `ShapeLayer::boundary` produces a shape's collision boundary and `shape_colliders` turns each `BoundaryRun` into one chain on `STREAM_BODY` (`first_segment` from the run, keyed by layer, shape, ring and piece); shapes the policy maps to `None` get none. A polyline gives one run (open or closed, two-sided or one-sided from `ONE_SIDED`, ghosts from the shape). A filled shape's rings are one-sided and face out of the solid. An edge of a filled shape is shared when another filled shape in the layer with the same class and flags (so the same policy settings) has exactly the reverse edge (the same two world points). Sharing is judged on stored edges, before subdivision; shared edges are dropped, and the remaining stored edges are then subdivided (rule 2), which gives both sides of a seam the same points. The remaining segments of each ring form maximal runs of consecutive kept segments; a run that would pass the ring's vertex 0 is split there, and a run longer than `MAX_CHAIN_POINTS - 1` segments is split into pieces of that many, so every run's segment indices ascend and `piece` numbers runs in ascending `first_segment`. Only one-sided runs (every filled ring, and polylines flagged `ONE_SIDED`) get ghosts at splits: each end at a length or vertex-0 split takes the adjacent subdivided boundary point as its ghost. Two-sided pieces get no ghosts and meet with round ends. Each run end at a dropped edge takes as its ghost the adjacent subdivided point along the kept segment that continues the stitched outline from that vertex: among all kept segments of same-class, same-flag filled shapes that start at the vertex, there is exactly one when the stitched outline passes through it once; when there are none or several (three or more shapes meeting at a pinch vertex), the end gets no ghost and keeps the one-sided round-end rule of rule 5, so the choice never depends on iteration order; a ring with no dropped edge is one closed run. So bodies cross abutting shapes without catching. Only exact shared edges stitch: a T-junction does not. Sharing is judged against the whole layer, not residency, and `stream_commands` re-derives the wanted colliders of every resident shape each tick and reconciles them against the topology, so removing or changing a shape that is not resident can never leave a resident neighbor's dropped edge stale; when a shape changes, `sync_commands` may re-derive a superset (every resident shape, as `stream_commands` does) or take the old shapes as an argument; either way a shape whose every edge was shared, and which therefore had no collider to decode, still heals. The contract's form re-derives every shape that shares an edge with its new geometry, plus every shape whose bounds touch the changed shape's old or new bounds; the old bounds and the old neighbors are recovered from the keyed colliders already in the topology (decoded with `decode_collider`), so a former neighbor whose seam just opened is found even though the layer no longer records the link. Each re-derived shape's wanted colliders are reconciled against the existing ones, emitting removes and inserts only for differences.
16. **Readers.** Drawing, navigation building and line of sight read the layer and change nothing. `draw_shapes` emits shapes touching `view` in ascending `ShapeId`, fill then stroke, with draw IDs `draw_base + 2 * id` and `+ 1` in checked `u32` arithmetic, so an item's ID depends only on its shape. Every ID must stay below `DrawIds::KEYED` (bit 31), so shape IDs never meet `DrawIds::keyed` IDs; a game reserves the block with `DrawIds::take(2 * (max_shape_id + 1))` and passes its first ID as `draw_base`, and an ID that would reach bit 31 is `ShapeError::OutOfRange` with nothing drawn. Triangulation is `geom::triangulate`, so lists repeat exactly.

    `NavSource::from_shapes` returns one source per `NAV_AREA` filled shape touching `region`, in coordinates relative to `origin`, with the area's outer ring as its boundary and, as holes, the area's own holes plus every `NAV_BLOCK` or `SOLID` filled shape that touches the area. Blockers that share exact reversed edges are first merged the way physics stitches them (rule 15), by `geom::merge_shared_edges`, which drops each shared edge pair and rejoins the rest; this is edge cancellation, not a general union. Each merged blocker must come out as one simple ring (a ring of blockers enclosing open floor, or blockers that meet only at a vertex or in a T-junction, cannot be expressed as holes and is refused). Every resulting hole must lie strictly inside the area's outer ring and touch neither the area's holes nor any other hole, as `nav::triangulate` requires. The check runs on the shapes as stored; the agent radius is applied afterwards by the existing `NavSource` build, whose own errors (for example `RadiusTooLarge` or holes that meet once grown) come back as `Build(area, error)`. A failure is `Overlap` naming the area and the first offending pair in ascending ID order. Refusing true overlap rather than computing a union keeps each area exactly one source with holes (a straddling blocker changes the boundary and can split the area into several pieces), needs no general boolean kernel, and tells the author or the import rules exactly which pair to fix; `ShapeLayer::cut` can pre-cut an area where overlap is intended. Every point must fit Q16.16 relative to `origin` (32,767 units); an area or blocker beyond that, which a 4096-unit shape can be when `origin` is far, is `Build(area, NavError::OutOfRange)`. `nav::triangulate` keeps its signature, its `NavError` values and its output for every input it accepts today.
17. **Compatibility.** A physics state that uses none of edges, chains, keyed IDs or parking encodes byte-identically to today (`LNCS` and `LNPH`, version 1) and keeps every frozen hash, so `fixed` revision 1 profile 1 keeps its identity. A state that uses any of them encodes under the new magics `LNCX` (topology) and `LNPX` (checkpoint), each starting at version 1 with its own version rule, and the fixed backend's solver payload inside `LNPX` uses `LNFX` version 1: the `LNFS` layout plus a third `ContactFeature` tag (segment, with its `u32` segment index) in warm-start rows and a parked flag per body. `LNFS` version 3 is unchanged and still used for legacy states. The `LNCS` and `LNPH` decoders are unchanged, so the frozen expectations hold: `LNCS` with version 2 or 0 is `IncompatibleCheckpoint` and a flipped first magic byte is `InvalidCheckpoint`; the new decoders follow the same two rules for their own magic, and an older build reads an extended state as `InvalidCheckpoint`. No existing public struct gains a field; new data arrives through new variants, new types and trait methods with defaults. Pong keeps `125a5681757a3348`, Lantern `e8aecd14507a9b7f`, and every physics fixture its frozen stream.

## Error behavior

| Situation | Result |
| --- | --- |
| Invalid shape, cutter, focus, edge or chain, including an edge or chain on a dynamic body | `ShapeError`, `StreamError` or `PhysicsError::InvalidValue`; nothing changes |
| A cut whose result cannot be repaired | `CutDegenerate(id)`; the layer is unchanged |
| A live keyed ID, an unjoined park, a joint to a keyed body, parking a static or keyed body, or a forbidden command on a parked body | `PhysicsError::InvalidCommand`; the batch is rejected whole (physics fixed rule 1) |
| Edges or chains before SA-3a (two-sided) or SA-3b (one-sided), parking before SB-3, on the fixed backend | `PhysicsError::InvalidValue("unsupported by this profile")`; the scripted backend accepts them |
| A streaming batch outside the envelope or over a limit; a committed state over the checkpoint budget | `PhysicsError::LimitExceeded`; residency, stream state and the world unchanged |
| A plan made from an older revision | `StreamError::StalePlan` |
| A save loaded against a different base | `ShapeError::BaseMismatch` or `DiffError::BaseMismatch` |
| Overlapping, straddling, vertex-touching or enclosing navigation blockers (abutting ones merge instead) | `NavShapeError::Overlap` naming the area and pair |
| Malformed GeoJSON, Overpass JSON or rules; a number that does not fit `i64` | `ImportError` naming the file, feature and field |
| Out-of-range, far, oversized, unmatched, unclosed, invalid or incomplete features | Skipped and counted in `ImportReport` by reason; never silent |

No path panics on game, file or import input.

## Conformance gate

Classes as in the render contract: **CPU** needs nothing and runs in the gate; **SW** needs a GPU adapter (lavapipe in the gate); **Local** runs on this Mac only, headless. Each test lands in a new file in the step named and is frozen from then on. Every test file is red on its step's parent, either by a missing symbol or by a failing assertion named in the Red column, except in steps marked `--refactor` or `--coverage-only`, which the reviewer passes. Exact means bit-identical values, bytes and hashes.

| # | Test | Asserts | Red on parent by | Class | Lands with |
| --- | --- | --- | --- | --- | --- |
| 1 | `float_scan_covers_engine_crates` | The scan flags a float in each of `geom`, `physics`, `nav` and `world` | assertion (not scanned today) | CPU | SM0-1 |
| 2 | `physics_paths_and_legacy_hashes_hold` | Contacts and casts through the physics paths on the existing fixtures; Pong, Lantern, the horde and every frozen physics trace keep their hashes; rerun by every later step | none: `--refactor` | CPU, Exact | SM0-2 |
| 3 | `geom_kernels_match_physics_paths` | `geom` and physics paths return identical results; `from_parts` validation; `raw` helpers reachable | missing crate | CPU, Exact | SM0-3 |
| 4 | `round_div_rounds_halves_down_and_checks_overflow` | Exact halves of both signs go toward negative infinity, non-halves to nearest, `d = 1`; `d = 0` and `d < 0` return `OutOfRange`; a caller's sign normalization gives the expected quotient; `i128` extremes return `OutOfRange` | missing symbol | CPU, Exact | SM0-3 |
| 5 | `edge_and_chain_definitions_validate` | Owner kinds, sensor and one-way kinds, ghosts without one-sidedness, zero segments and segments past `max_shape_extent` on one axis, point limits, offsets and scene extent, all through `PhysicsConfig` validation only (no backend, no snapshot) | missing types | CPU, Exact | SM0-4 |
| 6 | `extended_encodings_keep_legacy_decoder_rules` | Legacy states still encode as `LNCS` and `LNPH` version 1; edge and chain states round trip under `LNCX` and `LNPX`; version and magic corruption give the frozen errors under both magics; `LNFX` round trips segment contact features and parked flags at the byte level through the doc-hidden public codec `physics::solver_codec::{encode_lnfx, decode_lnfx}` (a payload struct in, bytes out, no backend) | assertion (encoders refuse) | CPU, Exact | SM0-5 |
| 7 | `keyed_ids_skip_high_water_and_never_double_insert` | Keyed insert, remove and reinsert; same-batch reinsert drops warm rows and emits `Exit` then `Enter`; a live keyed insert rejects the batch; joints to keyed bodies rejected; layer bits, and layer 16 is `InvalidValue`; on the fixed backend, removing a keyed convex or tile collider on a keyed static body wakes a sleeping stack resting on it, while removing an unkeyed convex collider does not; encoders and `decode_collider` at chunk extremes | missing module | CPU, Exact | SM0-6 |
| 8 | `parking_validates_and_freezes_commands` | Park and unpark joint closure, joints to static bodies never blocking, static and keyed bodies refused, every forbidden and allowed command on a parked body, `body()` and `is_parked`, round trip on the scripted backend | missing variants | CPU, Exact | SM0-7 |
| 9 | `keyed_tile_colliders_share_seams` | A box sliding and a character walking across two adjacent tile colliders on `STREAM_BODY` see no internal normal; different filters still collide; the same layout on a game body behaves exactly as before | assertion (seam normal today) | CPU, Exact | SM0-8 |
| 10 | `shape_types_validate_and_canonicalize` | Every ring, polyline and flag rule; a 1,000-unit straight edge stays one stored segment and collinear vertices are refused; rotated, reversed and re-anchored inputs give identical bytes; closed polyline rotation | missing module | CPU, Exact | SM0-9 |
| 11 | `shape_layer_ids_saves_and_hash` | ID allocation, `insert_with_id` above and below the high-water mark, no reuse, live-count limit, JSON round trip, cached hash changes with each edit | missing type | CPU, Exact | SM0-10 |
| 12 | `base_layers_save_by_content_hash` | Lookups through edits, base and generator; `based_diff` holds only the reference and edits; a wrong base gives `BaseMismatch`; `diff()` on a based map loads unbased to identical tiles; `WOR2` hash; unbased maps unchanged | missing types | CPU, Exact | SM0-11 |
| 13 | `shapes_map_to_keyed_chains` | Polyline to open chain, closed polyline to loop, filled shape to one-sided rings facing out, settings `None` skips, offsets on `STREAM_BODY`, `first_segment`, all on shapes that share no edge; canonical subdivision of long edges with exact points, equal results in both directions and every part within `MAX_SEGMENT` per axis; one-sided runs over `MAX_CHAIN_POINTS` split with ghosts from the adjacent subdivided point, two-sided ones without | missing module | CPU, Exact | SM0-12 |
| 14 | `abutting_shapes_stitch_and_reconcile` | Two and four filled shapes sharing edges, including a 500-unit shared edge: shared edges dropped, runs split at vertex 0, pieces in segment order, ghosts across seams, T-junction left alone; `sync_commands` re-derives neighbors and reconciles from any starting topology | missing symbols | CPU, Exact | SM0-13 |
| 15 | `segment_kernels_follow_cast_rules` | Segment contact and cast on `Sidedness::Two` segments only: endpoints, grazing, initial overlap, zero motion, round ends, ties, exact translation invariance | missing symbols | CPU, Exact | SA-1 |
| 16 | `one_sided_ghosts_keep_seams_smooth` | Box and capsule across 2 to 64 collinear segments see only the face normal; convex corner normals stay inside the cone; concave corners; behind-side passage; same-time ties | assertion (SA-1 treats `One` as `Two`) | CPU, Exact | SA-2 |
| 17 | `two_sided_edges_hold_resting_bodies` | A box rests on and slides along two-sided edges and chains on the fixed backend; removing an edge or chain under a sleeping box wakes it | assertion (fixed refuses edges) | CPU | SA-3a |
| 18 | `chain_contacts_settle_bodies_across_seams` | A stack on a closed one-sided loop settles and sleeps within the physics quality bounds; a box slides down a chained slope and across stitched filled shapes with no velocity spike | assertion (fixed refuses one-sided) | CPU | SA-3b |
| 19 | `fixed_queries_hit_every_collider_kind` | The fixed backend's first query engine: rays and shape casts against convex, tile, edge and chain colliders with physics rule 4 ties and `FeatureHit::segment`; one-sided passage; parked bodies invisible | assertion (queries return `None`) | CPU, Exact | SA-4 |
| 20 | `ccd_stops_at_thin_segments` | With no character in the scene: a 2 units per tick bullet against a one-segment wall never tunnels; angular sweeps; budget exhaustion | assertion (tunnels) | CPU, Exact | SA-5 |
| 21 | `character_walks_chains_and_drops_through` | With no CCD body in the scene: slopes, seams, steps onto chains, one-sided platforms from below and above, `drop_through` naming a chain | assertion (sweeps skip edges) | CPU, Exact | SA-6 |
| 22 | `shape_layer_point_and_region_queries` | Boundary-inclusive point queries with holes, region touch, class ranges, limits; same results with the index rebuilt and on a based layer | missing methods | CPU, Exact | SA-7 |
| 23 | `shape_layer_raycasts` | Rays from inside and outside, one-sided polylines and filled boundaries, ties | missing method | CPU, Exact | SA-8 |
| 24 | `layer_casts_match_physics_casts_from_outside` | For starts outside (rule 4: the probe touches no matching boundary and its centre is in no matching filled shape at time zero), the same shapes in a layer and as chains built with `shape_colliders` give identical times, hit points (the point `start + toi x delta`), normals, shapes, rings and segments, including at stitched seams, vertex-0 splits and corners, with every displacement within physics `max_query` (256 units); inside starts give time zero in the layer and pass through in physics; `line_of_sight_with_shapes` agrees with tiles plus shapes | missing method | CPU, Exact | SA-9 |
| 25 | `split_convex_stays_convex_and_canonical` | Rounding that makes a vertex reflex or flat is repaired; canonical first vertex; `None` cases; unsupported shapes | missing symbols | CPU, Exact | SA-10 |
| 26 | `fracture_keeps_frame_mass_and_velocity` | Each piece's body origin is its rounded centroid with vertices relative to it; piece velocities equal `v + tau w x (R c)` within one raw unit; in one free tick (no contacts, no gravity) each piece's origin advances by exactly `v' dt` and its angle by `w dt`, and each material point lands within `|c| phi^2 / 2 + 4 + 4 |c| / 65536` raw units (`|c|` in raw units) of where the unbroken plank's would, where `phi` is the tick's turn in radians; the rotation's rounding is repaired to a convex piece; `Aabb` refused; a piece past `max_shape_extent` gives `Ok(None)`; masses sum to the parent within one raw unit per piece; inertia about each centroid; inertia past `Fx` near a 21-unit square is `LimitExceeded` and fine just below | missing symbols | CPU | SA-11 |
| 27 | `subtract_convex_from_a_simple_ring` | Square and concave targets, cutters through vertices and edges, area bound | missing symbol | CPU, Exact | SA-12 |
| 28 | `subtract_convex_with_holes_and_pieces` | Holed targets, cutters through holes, multi-piece results as rings with their orientation (hole assignment belongs to `repair`, test 29) | assertion (SA-12 refuses holes) | CPU, Exact | SA-13 |
| 29 | `repair_resolves_snapping_or_fails_cleanly` | Snapping that creates touching and crossing segments splits into valid rings; slivers dropped; holes assigned to the smallest containing outer; the 64-split limit fails with `Degenerate` | missing symbol | CPU, Exact | SA-14 |
| 30 | `clip_polyline_keeps_outside_parts` | Polylines through, along and inside cutters | missing symbol | CPU, Exact | SA-15 |
| 31 | `cutting_terrain_keeps_ids_and_drops_bodies` | `ShapeLayer::cut` under a sleeping stack of non-CCD bodies wakes it and lets it fall through the hole; untouched targets keep IDs; the first-vertex piece keeps its ID; atomic failure; polyline clipping | missing method | CPU, Exact | SA-16 |
| 32 | `geom_triangulation_matches_nav` | `geom::triangulate` and `triangulate_simple` and their `nav` wrappers return the same triangles and the same errors on the existing nav fixtures; `nav::Triangulation` is `geom::Triangulation` | missing symbol | CPU, Exact | SA-17b |
| 33 | `shape_drawing_is_pure_and_exact` | `draw_shapes` lists repeat exactly, triangles cover each filled shape's area exactly in `i128`, draw IDs follow the shape | missing symbols | CPU, Exact | SA-18 |
| 34 | `shape_fills_and_strokes_match_goldens` | Fills, holes, strokes and bevel joins against new goldens | assertion (items draw nothing) | SW, Near | SA-19 |
| 35 | `nav_sources_from_shapes` | One source per area, blockers as holes, paths around them, abutting blockers merged into one hole by shared-edge cancellation, `Overlap` for straddling, vertex-touching, T-junction, enclosing and overlapping blockers with the exact pair, radius errors as `Build`, far coordinates as `OutOfRange` | missing method | CPU, Exact | SA-20 |
| 36 | `residency_plans_are_order_independent_within_a_tick` | Every permutation of building the focus map gives the same plan; `resident'` equals the rule-10 formula for random `(resident, focuses)`; hysteresis; two histories with different committed sets may differ, exactly as the formula says; an uncommitted plan changes nothing; stale plans refused; `min_load`, worst-case and bounds checks | missing module | CPU, Exact | SB-1 |
| 37 | `chunk_vault_saves_state_across_unload` | Vault put and take across unload and reload, JSON round trip and hash | missing type | CPU, Exact | SB-2 |
| 38 | `parked_bodies_resume_exactly` | A moving, rotating, jointed group (one joint to a static body) parked for 300 ticks resumes with identical state; parked bodies absent from contacts, sensors and debug drawing; snapshots and hashes with parked bodies under `LNFX`; parked bodies stay asleep through a collider-removal wake and through the `EditTiles` global wake | assertion (fixed refuses parking) | CPU, Exact | SB-3 |
| 39 | `parked_checkpoints_restore` | Restore mid-park into a fresh world and continue identically | assertion (decoder refuses parked state) | CPU, Exact | SB-4 |
| 40 | `simulated_area_selects_park_groups` | Grown bounds, joint and proximity closure; a pendulum and a hinged door on static anchors park and unpark; a group joined to an unparkable (edge, chain or tile-map carrying) body stays simulated; statics and keyed bodies never parked; `keep`; groups named by game commands or holding a game-parked body stay as they are; game-parked bodies untouched; `REACH` exact (363 for the defaults, from a box with 128-unit half extents at local offset `(128, 128)`, whose far corner `(256, 256)` is 362.04 units from the origin whatever the rotation); `min_load` 28 for the defaults; `InvalidValue` when `min_load` passes 32; checkpoint-size and collider-count config checks | missing module | CPU, Exact | SB-5 |
| 41 | `streamed_world_matches_fully_loaded_world` | On the fixed backend with a `ShapePolicy` that maps every shape to `None` (tile content only). Both runs use a `scene_extent` shrunk so `stream_bounds` holds at most 16,900 chunks, and the reference run raises `max_colliders` to at least 16,901 and `max_commands` to at least 33,801 (limits only validate, so they change no result). On tile content: a body crossing 40 chunks with a following focus has the same per-tick pose as in the reference run of rule 13; a sized body at `load = min_load` stays simulated; a group driven to the edge of the area is parked together the tick its grown bounds leave it and resumes exactly when they return; a far group that never interacts is parked without changing the tracked body | missing function | CPU, Exact | SB-6 |
| 42 | `equal_resident_sets_stream_identical_content` | On the fixed backend with a `ShapePolicy` that maps every shape to `None` (tile content only). Two runs reaching the same committed resident set by different focus paths hold byte-identical keyed topology; a failed batch leaves residency and stream state untouched and a retry converges; a game `RemoveBody` on an adapter-parked body leaves `StreamState`; game commands in the same tick on a body the adapter would park or unpark leave it alone that tick and the step succeeds; the adapter never touches a game park; empty chunks get no collider; an over-budget state is `LimitExceeded`, not a panic | missing function, or assertion when SB-6 is split | CPU, Exact | SB-6 |
| 43 | `streamed_tile_edits_persist_across_reload` | On the fixed backend with a `ShapePolicy` that maps every shape to `None` (tile content only). Edits in resident chunks reach physics the same tick; edits while unloaded appear on reload; a door opened, unloaded and reloaded stays open | missing function | CPU, Exact | SB-7 |
| 44 | `stream_checkpoints_roll_back_identically` | On the fixed backend with a `ShapePolicy` that maps every shape to `None` (tile content only). Clone or restore a game state mid-stream (residency, stream state, vault, based map and layer, parked physics), continue with tile edits applied through `tile_edit_commands`, and match the original continuation and a branched input | missing function | CPU, Exact | SB-7 |
| 45 | `geojson_numbers_parse_exactly_and_order_by_key` | Raw number edge cases, more than 7 digits, exponents both ways and the exponent limit, negative zero, values past plus or minus 90 and 180 accepted by the parser, `i64` overflow rejected; property strings; feature order by integer `id`, then text and non-integer number IDs, then canonical geometry | missing module | CPU, Exact | SB-8 |
| 46 | `projections_match_integer_reference` | Local and Planar values against hand-computed integers, the latitude-to-angle rounding, out-of-range and far features skipped and reported; Planar input in the millions of meters minus its origin maps near the world origin | missing type | CPU, Exact | SB-9 |
| 47 | `overpass_ways_and_multipolygons_assemble_rings` | `out geom` and node-reference ways, closed ways as areas or lines by the OSM area tag conventions (a closed highway is a line, with `area=yes` an area, a closed building an area), multipolygon outer and inner assembly with two outer rings and inner rings attached to the right one, reversed ways, missing nodes, unclosed rings and orphan inner rings reported | missing function | CPU, Exact | SB-10 |
| 48 | `geo_rules_build_shapes` | On fixtures with no area over `MAX_SHAPE_EXTENT` (so SB-14 cannot change the answer) and rules with no `tile` (so SB-12 cannot either): first-match rules, wildcard, ID order, long straight segments kept whole, a single segment past `MAX_SHAPE_EXTENT` split, long-line splitting with ghosts only when one-sided, projected geometry that is invalid reported as `invalid_geometry` | missing function | CPU, Exact | SB-11 |
| 49 | `geo_rules_build_tile_bases` | On fixtures with no area over `MAX_SHAPE_EXTENT`: tile rasterization at tile centres, overwrite order, report counts, results land in a `TileBase`, never in edits | assertion (SB-11 builds no tiles) | CPU, Exact | SB-12 |
| 50 | `import_map_writes_identical_bytes` | Two runs, and runs on shuffled but equal GeoJSON and Overpass files, write byte-identical outputs; decimal and exponent CLI arguments parse exactly; loading them reproduces the build | missing command | CPU, Exact | SB-13 |
| 51 | `oversized_areas_clip_and_stitch_on_import` | Areas over `MAX_SHAPE_EXTENT` split into valid pieces whose union area matches within the bound; a box slides across every piece seam without catching | assertion (areas skipped) | CPU | SB-14 |
| 52 | `streamed_shapes_match_fully_loaded_world` | Test 41's comparison, with the same shrunk `scene_extent` and raised `max_colliders` and `max_commands` in the reference run, with stitched filled shapes and chains as the static content | none: `--coverage-only` | CPU, Exact | SB-15a |
| 53 | `shapes_and_streaming_frozen_hashes` | A trace with chains, a cut and a moving focus: per-tick state hashes and the final checkpoint's bytes (by length and hash) equal constants frozen in the test, so the Linux gate and the Mac check the same values | none: `--coverage-only` | CPU, Exact | SB-15a |
| 54 | `shapes_streaming_benchmark_within_budgets` | Runs `physics::stream::bench::run` (residency plans, chunk batches, chain contacts for 1,000 bodies, layer queries, a 10,000-shape import) and checks its operation counts (pairs tested, index nodes visited, commands emitted, bytes encoded) against the budget constants in `physics::stream::bench::BUDGETS` (in `src`, not under `golden/`); wall time is reported, never asserted | missing symbol | CPU | SB-15b |
| 55 | `facade_exports_shapes_and_streaming` | The facade paths and prelude names resolve | missing paths | CPU | Joint step |

## Lanes and landing order

Steps keep the 300-line limit on non-test Rust (a whole-file move counts only its edits), start with the test named, and land on `horde-foundation` through the gate. Approvals land before the steps that need them, followed by one canary run after any gate change merges. Steps that touch protected paths say so; the reviewer passes the named flag.

### SM-0: contract and shared pieces (lands before both lanes)

| Step | Content | Tests | Gate flags and protected paths |
| --- | --- | --- | --- |
| SM0-1 | Gate approval: the float scan covers `crates/geom`, `crates/physics`, `crates/nav` and `crates/world` whole; `serde_json` `raw_value` accepted for `world` | 1 | `xtask/` source and `xtask/Cargo.toml`: reviewer approval as a scorer change |
| SM0-2 | Move `place_shape` out of `physics/src/collide.rs` into a new `physics/src/place.rs`, leaving `collide.rs` and `cast.rs` free of physics types (counted honestly, about 60 lines) | 2 | `--refactor` |
| SM0-3 | Create `geom` by whole-file moves of `collide.rs` and `cast.rs`, a new `lib.rs`, the `raw` helpers made public there, `from_parts` and `from_parts_unchecked`, `circle`, `aabb`, `Sidedness`, `Segment`, `round_div`; physics keeps `collide` and `cast` as inline modules in its `lib.rs` re-exporting from `geom`, and the old files are deleted in the same commit so git records whole-file renames | 3, 4 | root `Cargo.toml` and `Cargo.lock`: `--allow-new-member geom` |
| SM0-4 | `EdgeShape`, `ChainShape`, the new `ColliderShape` arms in every match, validation including the offset rule, fixed backend and encoder refusal (behavior only; no test asserts the refusals). Tight: if over 300 lines, split into SM0-4a (the `EdgeShape` and `ChainShape` structs with standalone validation functions, which test 5 calls) and SM0-4b (the `ColliderShape` variants together with every match arm and refusal, wired into `validate_collider`; no new test, so `--no-test-reason`) | 5 | none; SM0-4b `--no-test-reason` |
| SM0-5 | `LNCX` and `LNPX` encodings, the `LNFX` payload and its doc-hidden `physics::solver_codec`, scripted backend support for edges and chains (it lands here, not in SM0-4), `Capability` variants, `FeatureHit` and the default trait methods. Tight: split point is SM0-5a (`LNCX`, `LNPX` and the `LNFX` codec, test 6) and SM0-5b (scripted backend support, `Capability`, `FeatureHit` and the trait methods; `--no-test-reason`, since test 6 already covers the encodings it uses) | 6 | none |
| SM0-6 | Keyed IDs (`physics::keyed`) in validation and both encodings; same-batch reinsert; joints to keyed bodies refused; the wake on removing keyed convex and tile colliders; the fixed backend's encode and restore of keyed, non-parked states under `LNCX`, `LNPX` and `LNFX`, which `PhysicsWorld::clone` relies on. Parked state restores from SB-4, so no test between SB-3 and SB-4 clones or restores a world holding a parked body | 7 | none |
| SM0-7 | `Park` and `Unpark` validation, parked-command rules and scripted backend behavior | 8 | none |
| SM0-8 | Keyed tile seams in contacts, casts and the character controller | 9 | none |
| SM0-9 | `world::shapes` types, `Shape::from_world`, validation and canonical form | 10 | none |
| SM0-10 | `ShapeLayer` storage, IDs, live count, serde, cached hash and hand-written `Eq`, chunk helpers by linear scan; an opaque stub `ShapeBase` type so `from_diff(diff, None)` and `with_base` already have their final signatures (test 11 passes `None`), and SM0-11 adds only bodies and methods, changing no signature a frozen test calls | 11 | none |
| SM0-11 | `TileBase`, `ShapeBase` (no index yet), based tile maps, `TileMapDiffV2`, based `Serialize`, based shape diffs. Tight: split point is SM0-11a (tile base and based maps) and SM0-11b (shape base and based shape diffs), test 12 split along the same line | 12 | none |
| SM0-12 | `geom::subdivide`, unstitched `ShapeLayer::boundary` with subdivision and chain-length splits, `physics::shapes`: `ShapePolicy` and `shape_colliders` | 13 | none |
| SM0-13 | Shared-edge stitching in `boundary` and `sync_commands` reconciliation against topology | 14 | none |

### SA: shapes, edges, splitting and readers

| Step | Content | Tests | Can start after |
| --- | --- | --- | --- |
| SA-1 | Two-sided segment contact and cast kernels in `geom` (one-sided treated as two-sided for now) | 15 | SM-0 |
| SA-2 | One-sided fronts, ghost-vertex normal rules and same-time ties | 16 | SA-1 |
| SA-3a | Fixed backend: per-segment broad phase entries and two-sided segment manifolds in segment order; the wake on removing an edge or chain | 17 | SA-2 |
| SA-3b | Fixed backend: one-sided and ghost rules in the solver, sleeping on chains | 18 | SA-3a |
| SA-4 | The fixed backend's first query engine: rays and shape casts over every collider kind, with features, skipping parked bodies. Tight: split point is SA-4a (rays) and SA-4b (shape casts), test 19 split along the same line | 19 | SA-3b, SB-3 |
| SA-5 | CCD against segments | 20 | SA-4 |
| SA-6 | Character controller against edges and chains, one-sided drop-through | 21 | SA-4 |
| SA-7 | The only spatial index step: the base index (built once in `ShapeBase`, shared) and the overlay index, with `shapes_touching` switched to it; `point_query`, `region` | 22 | SM-0 |
| SA-8 | Layer `raycast` over stitched boundaries | 23 | SA-7, SA-2 |
| SA-9 | Layer `shape_cast`, `ShapeLayer::line_of_sight`, and `line_of_sight_with_shapes` | 24 | SA-8, SA-4 |
| SA-10 | `split_convex_polygon` and `split_convex` with convexity repair | 25 | SM-0 |
| SA-11 | `mass_properties` and `fracture` | 26 | SA-10 |
| SA-12 | `subtract_convex` for a simple ring (holes refused) | 27 | SA-1 |
| SA-13 | Holes and multiple pieces | 28 | SA-12 |
| SA-14 | `repair` | 29 | SA-13 |
| SA-15 | `clip_polyline` | 30 | SA-12 |
| SA-16 | `ShapeLayer::cut` with ID keeping, atomicity and physics sync | 31 | SA-14, SA-15, SA-3b |
| SA-17a | The six predicates of `nav/src/geom.rs` (`polygon_area2`, `cross`, `collinear`, `point_in_polygon`, `point_on_segment`, `segments_touch`) moved into `geom/src/poly/mod.rs` (a module directory, so later polygon helpers sit beside it); `NavError`, `NavPolygon` and `Point` stay in `nav/src/geom.rs`, which re-exports the predicates, so every existing path resolves | none (test 2 reruns) | SM-0; `--no-test-reason` |
| SA-17b | `geom::triangulate` and `triangulate_simple`, moved from `nav/src/triangulate.rs`; `nav::Triangulation` becomes a re-export of the identical `geom` type, and `nav` keeps `pub mod triangulate { ... }` as an inline module in its `lib.rs` (the wrappers mapping errors live there), with `nav/src/triangulate.rs` deleted so git records its rename. The frozen `nav/tests/holes.rs` imports `nav::triangulate::triangulate` and `nav::{NavError, point_in_polygon, polygon_area2}`, and both paths keep resolving. Counted honestly: the whole-file move counts only its edits, about 80 lines of wrappers, error mapping and re-exports | 32 | SA-17a |
| SA-18 | `DrawItem::Polygon` and `Polyline` types and `draw_shapes` | 33 | SA-17b |
| SA-19 | Render pipeline for polygons and strokes | 34 | SA-18; new files under `golden/` need `--allow-protected-edits` |
| SA-20 | `geom::merge_shared_edges` and `NavSource::from_shapes` | 35 | SA-17b, SA-7 |

### SB: maps, streaming and import

| Step | Content | Tests | Can start after |
| --- | --- | --- | --- |
| SB-1 | `Residency` with `plan` and `commit`, `Focus`, `StreamConfig`, checks, save and hash | 36 | SM-0 |
| SB-2 | `ChunkVault<T>` | 37 | SM-0 |
| SB-3 | Fixed backend parking, including its `LNFX` encoding in snapshots and hashes (its restore still returns `InvalidCheckpoint` for a parked body until SB-4, which keeps test 39 red), and the parked exemption from every wake | 38 | SM-0 |
| SB-4 | Fixed backend restore of parked state | 39 | SB-3 |
| SB-5 | `physics::stream` config checks, `stream_bounds`, `StreamState`, simulated area and park groups | 40 | SB-1, SB-4 |
| SB-6 | `stream_commands` reconciliation, the atomic batch, game-command ordering, `commit`, and the fixed backend's checkpoint budget check. Tight: split point is SB-6a (batch building and `commit`, test 41) and SB-6b (game commands, failure recovery and the budget check, test 42) | 41, 42 | SB-5 |
| SB-7 | `tile_edit_commands` and rollback through streaming | 43, 44 | SB-6, SB-2 |
| SB-8 | `parse_geojson` from raw numbers with canonical ordering | 45 | SM-0 |
| SB-9 | `Projection` | 46 | SB-8 |
| SB-10 | `parse_overpass` with both way forms and ring assembly | 47 | SB-8 |
| SB-11 | `GeoRules` and shape building into a `ShapeBase`, splitting with ghosts | 48 | SB-9, SB-10 |
| SB-12 | Tile rasterization into a `TileBase`, the report | 49 | SB-11 |
| SB-13 | `xtask import-map` and its output files | 50 | SB-12; `xtask/` source: reviewer approval |
| SB-14 | Clip oversized areas on import with `subtract_convex` and `repair`; an area whose span exceeds the `Vec2Fx` range (32,767 units) relative to its own minimum corner is still skipped as `oversized`, since the kernels work in `Vec2Fx` | 51 | SB-13, SA-14, SA-3b |
| SB-15a | Streamed shape trajectories and the frozen-hash trace (test files only) | 52, 53 | SB-7, SA-16, SA-5, SA-6 (both change chain contact results, so test 53's constants must be frozen after them); `--coverage-only` |
| SB-15b | `physics::stream::bench` in `src` with its frozen operation-count `BUDGETS` constants | 54 | SB-15a, SA-7 (layer index), SA-8 (rays; drop this edge if the bench has no rays), SB-11 (import building); a normal step, red by test 54's missing symbol |

Tests on the scripted backend (test 14 and test 40's edge-carrying case) build its `Frame` scripts by hand, since that backend replays given frames and simulates nothing. SB-5 to SB-7 test motion on tile content only, which the fixed backend already collides, and check shape colliders as topology on the scripted backend (which accepts edges and chains from SM0-5), so they do not wait for SA. Shape trajectories through streaming wait for SA-3b in SB-15a.

### After both lanes

One joint step adds the facade re-exports (`linterna::world::shapes`, `linterna::world::stream`, the physics additions) with test 55, a guide section, and a small headless sample: a streamed town imported from a checked-in Overpass extract with destructible walls and a fracturing crate. Survival adoption is game work, not part of this contract.

About 13 + 22 + 16 + 1 steps. SA's critical path is SA-1 to SA-6 (physics), so its strongest implementer starts there while SA-7, SA-10, SA-12 and SA-17a run beside it. SB-1, SB-2, SB-3 and SB-8 can all start the day SM-0 lands; SB-3 should land early because SA-4 needs it. The cross-lane dependencies are SA-4 on SB-3, SB-14 on SA-14 and SA-3b, SB-15a on SA-16, SA-5 and SA-6, and SB-15b on SA-7 and SA-8. SA-3a to SA-6 and SB-3 to SB-6 all edit the fixed solver, in separate functions; land SB-3 before SA-3a if they are ready together, since it is smaller.

## Rust dependencies

No new crates. GeoJSON and Overpass JSON parse with the `serde_json` already in `world`'s `import` feature, with its additive `raw_value` feature enabled so numbers are read from their raw text. OSM XML and PBF are converted outside the engine (for example `osmium export` to GeoJSON, or an Overpass query with `out geom` and `out json`), so no XML, protobuf or compression crate is needed. The new `geom` crate depends only on `fixed`.

## Decisions (2026-12-10)

The owner adopted every recommendation from the first draft. Each is recorded with its reason.

1. **Shared geometry lives in a new `geom` crate** below `world` and `physics`, holding the moved convex kernels and every new segment, ring, split, boolean and triangulation kernel. It is the only arrangement where AI sight, navigation, drawing and physics answer the same geometric question with the same integers (test 24), and it gives the boolean and triangulation work one home.
2. **Terrain is destroyed by exact vector booleans** on the shape layer with convex and circle cutters, snap rounding, the rule 8 repair and atomic failure. It keeps smooth, arbitrary terrain; grid games keep tile edits.
3. **Physics keeps its fixed origin and 16,384-unit envelope while streaming.** The map and shape layer stream without limit, and focuses must keep their physics content inside the envelope (32,768 units across), enforced by `plan` bounds and again by `stream_commands`. Origin recentering gets its own contract when a game needs to travel farther.
4. **Bodies leaving the simulated area are parked** with `Park` and `Unpark`, keeping their IDs and exact state.
5. **Streamed content uses keyed IDs** (bit 63) derived from layer, chunk and shape, exempt from the high-water rule, so the same content gets the same ID on every load.
6. **OpenStreetMap input is GeoJSON plus Overpass JSON** on the existing `serde_json`; XML and PBF are converted with external tools.
7. **Projection is an integer local equirectangular mapping** around an origin, plus a planar mode for data already in meters. Its scale error is under 0.2% within 10 km of the origin at mid latitudes.
8. **Ghost-vertex smoothing applies to one-sided segments only**; two-sided segments have round ends (the Box2D v3 model). Ground and terrain are one-sided by nature.
9. **Importers are parsers in `world::import`**, like the Tiled and LDtk importers, plus an `xtask import-map` command that bakes large files into base layers.
10. **The release is a minor bump (0.6.0)**, since everything here is additive.

## Queued outside this contract

- **Physics bug: `point_velocity` units.** `Velocity::angular` is turns per second and the integrator rotates by turns, but the fixed solver's `point_velocity` multiplies the angular value by the lever as if it were radians, understating the rotational part of contact point velocities by a factor of `2 pi`. Fixing it changes contact results and therefore frozen physics hashes, so it needs its own step and a new `fixed` profile revision, not a change inside this contract.
- **Physics in wasm.** Nothing runs physics in wasm today, and the cross-platform hash check (`xp_hashes`) covers `sim` on macOS and Linux only. Test 53 freezes constants that the Linux gate and the Mac both check; running the same trace in wasm belongs to the physics lane's parity work, outside this contract.
