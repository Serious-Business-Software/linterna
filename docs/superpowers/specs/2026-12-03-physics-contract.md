# Linterna physics contract

## Purpose and scope

Give games an opt-in, headless 2D physics world that advances with the game tick. Land engine-owned Rust types, behavior rules, and executable conformance fixtures before a production solver. A game selects a backend when it creates a world and can select a conforming replacement for a new run. The same backend, version, config, and ordered inputs must yield identical per-tick hashes and events on macOS, Linux, and wasm. Replays verify by re-simulation, and restoring a checkpoint must reproduce the original continuation.

The contract covers dynamic, kinematic, and static rigid bodies, circles, axis-aligned and rotated boxes, convex polygons, capsules, static tile maps, collision layers and masks, sensors, ray and shape casts, distance/revolute/prismatic/weld joints, continuous collision detection (CCD), sleeping, a kinematic character controller, and debug geometry. Demo migration and network transport are outside the first landing. Rollback-ready state is part of the contract. Horde steering stays a separate workload, with no rigid body per agent.

## Current path

- [Fixed-point scalars](../../../crates/fixed/src/fx.rs), [chunked world positions](../../../crates/fixed/src/world.rs), and [vectors](../../../crates/fixed/src/vec2.rs) provide the simulation's numbers. `Fx` is Q16.16. `WorldPos` keeps a local offset per chunk so distant positions retain precision. `Fx` has wrapping operations and `WorldPos::delta_to` clamps long deltas, so the new solver must check its own numeric domain.
- [TileMap](../../../crates/world/src/tiles.rs) generates chunks and tracks edits. [TileMapDiff and hashing](../../../crates/world/src/state.rs) preserve the seed, generator ID, and sorted edits. [AABB sweep](../../../crates/world/src/sweep.rs) stops at solid contact and slides. [Tile raycast](../../../crates/world/src/ray.rs) finds the first solid tile on a closed segment, while line of sight uses opacity. These are bounded, deterministic grid queries with their own limit and tie rules.
- [Distance fields](../../../crates/world/src/distance.rs) and [pathfinding](../../../crates/world/src/path.rs) serve navigation. The [survival run](../../../crates/survival/src/run.rs) sweeps the player box and raycasts for door interaction. It has a configured default cap of 2,000 zombies. [Horde steering](../../../crates/sim/src/steer.rs) uses the [neighbor grid](../../../crates/sim/src/grid.rs) for separation and movement in the [CPU simulation](../../../crates/sim/src/cpu.rs). This is the path to build on for the survival crowd.
- [Game and TickCtx](../../../crates/game/src/lib.rs) give each game its fixed tick rate, state, ordered hashing, and draw hook. [Session](../../../crates/game/src/session.rs) clones state for seek checkpoints and records inputs, hashes, and events. [Game replay v1](../../../crates/game/src/replay.rs) rebuilds a session from config and seed and verifies the recorded ticks. [Horde replay](../../../crates/replay/src/lib.rs) uses its own simulator interface and snapshot path. [Pong](../../../crates/pong/src/rules.rs) and [Lantern](../../../crates/lantern/src/rules.rs) implement game-specific collision and movement.

## Backend options and recommendation

| Option | Delivery and solver quality | Determinism and rollback | Tick cost and wasm size |
| --- | --- | --- | --- |
| A. Linterna fixed-point solver in a new crate | Longest implementation and tuning schedule. Start with contacts, then stable stacks, joints, CCD and sleeping. Linterna owns regressions in friction, resting contacts, mass ratios, and difficult scenes. | Checked integer math and fixed ordering give direct control over cross-target parity. Linterna owns the checkpoint format and can cache exact solver state for rollback. | No new third-party compile graph. Narrow scenes let us tune the broad phase and bound work. Wide integer operations, contact maintenance, and snapshots still have costs, especially on wasm. |
| B. Rapier2D as the solver | Fastest route to a working general solver, with mature stacking, joints, CCD, and query support. The adapter still owns tiles, exact filtering and event order, controller policy, and conformance gaps. Adds third-party compile work. | Conditional upstream cross-platform guarantee for one pinned configuration. Float conversion, feature drift, clocks, and serialization are additional failure points. Rollback needs the full solver state and a version-bound codec. | Established broad phase, solver, and sleep performance. Measure the adapter, conversion, query, and checkpoint costs in Linterna. Expect additional wasm code when enabled, including serialization if linked. |
| C. Fixed-point default with optional Rapier2D | Delivers the same fixed-point work as A and adds an adapter, a second support matrix, and feature/dependency maintenance. Rapier can serve as a quality comparison and as a selectable solver for new runs. | A and B each keep their own replay and rollback identity. The same conformance suite applies to both. Every ship-ready profile must pass on all three targets. | A build without the adapter avoids its compile graph and wasm payload. A build that links both pays for both. Measure each build and each active solver separately. |

Recommend A for the first production release with the common seam needed for C later. It preserves the engine's fixed-point authority and gives Linterna control over the full state a future rollback session needs. Rapier's earlier access to mature stacks and constraints is a real advantage if delivery time drives the choice. The survival crowd supplies no reason to put thousands of objects into either solver. Compare release tick time for an awake pile, a sleeping pile, joint chains, bullets, and tile/controller queries. Run a mixed scene alongside 2,000 or more steering agents to measure the frame budget. Report native and wasm tick percentiles, checkpoint bytes and restore time, clean and incremental build time, and raw and compressed release wasm deltas for equivalent features. Set shipping budgets from those measurements before cutover.

### What Rapier actually guarantees

Rapier's Rust guide says the default is repeatable locally with the same version and compiler. Its cross-platform guarantee covers strict IEEE 754-2008 targets, including wasm, with `enhanced-determinism`, equal initial values and integration parameters, and identical insertion and removal order. Pin Rapier and its lockfile, toolchain, numeric features, and conversion rules. In the 0.36 series `simd8` is incompatible with enhanced determinism, and upstream documents parallel/sequential parity for the newer solver. Start with a single-threaded matching feature set on every target and require measured parity before enabling another build profile. Test Linterna's Rust crate directly on `wasm32-unknown-unknown`. The JavaScript package has its own documented guarantee. [Rust determinism](https://rapier.rs/docs/user_guides/rust/determinism/), [Rapier2D features](https://docs.rs/crate/rapier2d/latest/features), [upstream changelog](https://github.com/dimforge/rapier/blob/master/CHANGELOG.md), [JavaScript determinism](https://rapier.rs/docs/user_guides/javascript/determinism/)

`rapier2d` uses `f32` internally in the proposed profile. Enhanced determinism makes that arithmetic reproducible under its assumptions. It still uses the range and precision of `f32`. At 256 units from the local origin, adjacent positive `f32` values are two Q16.16 steps apart. Keep all conversions in the adapter crate. Subtract the configured origin with widened integers before converting, specify round-to-nearest with ties to even for both fixed/float boundary conversions, generate initial rotation inputs with deterministic math, and reject state or values outside the versioned precision envelope. Use one finite, canonical fixed-point projection for gameplay. Keep the original solver values for the next tick instead of feeding that projection back into the solver. Declare precision and limits as part of the tested profile. Rapier's CCD guide calls out possible tunneling when both bodies move with CCD enabled. The wrapper would need a relative-motion fallback or another proven solution to meet the moving-pair fixture. Verify the distance constraint, tile seams, and one-way controller policy directly as well. [Rapier CCD](https://rapier.rs/docs/user_guides/rust/rigid_body_ccd/), [joints](https://rapier.rs/docs/user_guides/rust/joints/), [controller](https://rapier.rs/docs/user_guides/rust/character_controller/)

Use `serde-serialize` for complete Rapier world state plus the adapter state that affects future ticks. Upstream says equal runs meeting its determinism conditions serialize to equal bytes. Prove that claim with the pinned codec and Rust builds used here. Hash the full versioned state, including the exact solver values and persistent contact, joint, broad-phase, and island state. Store stable engine ID mappings, registration order or allocation state, trigger history, and controller state alongside it. Restore solver state with the exact same codec and numeric profile, recreating only scratch state such as the pipeline workspace. Verify that serialization handles architecture-width fields and sentinel values identically on 32-bit wasm and 64-bit native. Reject a profile that cannot prove byte parity and exact continuation. A Rapier upgrade gets a new identity, even if field layouts appear compatible. [Rust serialization](https://rapier.rs/docs/user_guides/rust/serialization/), [PhysicsWorld source](https://docs.rs/rapier2d/latest/src/rapier2d/pipeline/physics_world.rs.html)

## Contract seam

Add `crates/physics` with a `PhysicsBackend` trait and shared validation, identifiers, and I/O types. The crate can use `fixed` and the existing `world` types. Games depend on it when they opt in. `game`, `fixed`, and `sim` need no dependency on it. The backend factory selects an implementation by a replayable identity and builds a backend at tick 0. Games hold a concrete backend or an adapter around the trait and own its checkpoint via their game state.

### World, bodies, and geometry

Signatures omit visibility, derives, and implementations. IDs are typed, and only the game assigns them. A backend can keep private handles.

```rust
struct BodyId(u64);
struct ColliderId(u64);
struct JointId(u64);
struct Angle(u32);
struct Pose { position: WorldPos, rotation: Angle }
struct LocalPose { offset: Vec2Fx, rotation: Angle }
struct Velocity { linear: Vec2Fx, angular: Fx }

struct BackendId { name: String, revision: u32, numeric_profile: u32 }
struct PhysicsConfig {
    tick_hz: u32,
    origin: WorldPos,
    gravity: Vec2Fx,
    limits: PhysicsLimits,
    solver: SolverSettings,
    sleep: SleepSettings,
}

enum BodyKind {
    Dynamic { mass: Fx, inertia: Fx, ccd: bool, can_sleep: bool },
    Kinematic,
    Static,
}
struct BodyDef { kind: BodyKind, pose: Pose, velocity: Velocity }
struct BodyState { pose: Pose, velocity: Velocity, sleeping: bool }

enum ConvexShape {
    Circle { radius: Fx },
    Aabb { half_extents: Vec2Fx },
    Box { half_extents: Vec2Fx },
    Polygon { vertices: Vec<Vec2Fx> },
    Capsule { half_segment: Fx, radius: Fx },
}
enum ColliderShape {
    Convex(ConvexShape),
    TileMap { bounds: TileRect, solid: Vec<TileCoord> },
}
struct CollisionFilter { layers: u32, mask: u32 }
struct Material { friction: Fx, restitution: Fx }
enum ColliderKind { Solid, Sensor, OneWay { local_normal: Vec2Fx } }
struct ColliderDef {
    body: BodyId,
    local_pose: LocalPose,
    shape: ColliderShape,
    filter: CollisionFilter,
    material: Material,
    kind: ColliderKind,
}
struct JointDef {
    bodies: [BodyId; 2],
    anchors: [Vec2Fx; 2],
    collide_connected: bool,
    kind: JointKind,
}
enum JointKind {
    Distance { length: Fx },
    Revolute,
    Prismatic { local_axis_a: Vec2Fx, reference_angle: Angle, travel: Option<[Fx; 2]> },
    Weld { reference_angle: Angle },
}
```

`Angle` is one unsigned turn over the full `u32` domain, with positive rotation counterclockwise. `Velocity` is in world units per second and turns per second, with +Y up. `PhysicsLimits` specifies the bounded origin-relative scene extent, object and geometry limits, numeric ranges, and maximum motion and query extent. `SolverSettings` fixes iteration and CCD work budgets and contact slop. `SleepSettings` fixes linear and angular thresholds and consecutive ticks. Each released profile versions these settings and publishes its validated bounds.

### Tick, queries, and checkpoints

```rust
struct TileEdit { at: TileCoord, solid: bool }

enum PhysicsCommand {
    InsertBody(BodyId, BodyDef),
    InsertCollider(ColliderId, ColliderDef),
    InsertJoint(JointId, JointDef),
    RemoveBody(BodyId),
    RemoveCollider(ColliderId),
    RemoveJoint(JointId),
    SetFilter(ColliderId, CollisionFilter),
    EditTiles(ColliderId, Vec<TileEdit>),
    SetVelocity(BodyId, Velocity),
    ApplyImpulse { body: BodyId, linear: Vec2Fx, angular: Fx },
    SetKinematicTarget(BodyId, Pose),
    MoveCharacter(CharacterMove),
}

struct CharacterMove {
    collider: ColliderId,
    delta: Vec2Fx,
    skin: Fx,
    min_ground_dot: Fx,
    max_step_height: Fx,
    min_step_depth: Fx,
    snap_down: Fx,
    drop_through: Option<ColliderId>,
}
struct CharacterResult {
    collider: ColliderId,
    moved: Vec2Fx,
    ground: Option<GroundHit>,
}
struct GroundHit { collider: ColliderId, normal: Vec2Fx }

enum SensorEdge { Enter, Exit }
struct SensorEvent { pair: [ColliderId; 2], edge: SensorEdge }
struct TickResult {
    tick: u64,
    sensors: Vec<SensorEvent>,
    characters: Vec<CharacterResult>,
    ccd_clamped: Vec<BodyId>,
}

struct QueryFilter {
    collision: CollisionFilter,
    exclude_body: Option<BodyId>,
    include_sensors: bool,
    include_one_way: bool,
}
struct Hit {
    toi: Fx,
    collider: ColliderId,
    tile: Option<TileCoord>,
    normal: Option<Vec2Fx>,
}
struct DebugSegment { start: WorldPos, end: WorldPos, kind: DebugKind }
trait DebugSink {
    fn segment(&mut self, segment: DebugSegment);
}

trait PhysicsBackend {
    fn id(&self) -> &BackendId;
    fn step(&mut self, commands: &[PhysicsCommand]) -> Result<TickResult, PhysicsError>;
    fn body(&self, id: BodyId) -> Option<BodyState>;
    fn raycast(&self, start: WorldPos, delta: Vec2Fx, filter: QueryFilter)
        -> Result<Option<Hit>, PhysicsError>;
    fn shape_cast(&self, shape: &ConvexShape, start: Pose, delta: Vec2Fx, filter: QueryFilter)
        -> Result<Option<Hit>, PhysicsError>;
    fn state_hash(&self) -> fixed::StateHash;
    fn snapshot(&self) -> Vec<u8>;
    fn restore(&mut self, snapshot: &[u8]) -> Result<(), PhysicsError>;
    fn debug_draw(&self, flags: DebugFlags, sink: &mut dyn DebugSink);
}

trait PhysicsFactory {
    fn create(&self, id: &BackendId, config: &PhysicsConfig)
        -> Result<Box<dyn PhysicsBackend>, PhysicsError>;
}
```

`PhysicsError` distinguishes invalid values or commands, missing IDs, unsupported identities, exceeded limits, and invalid or incompatible snapshots. `Hit::toi` is a Q16.16 fraction of the supplied displacement. `DebugFlags` and `DebugKind` cover shapes, bounds, contacts, joints, and sleeping bodies.

## Fixed rules

1. **Tick and identity.** Start at tick 0, advance by exactly `1 / tick_hz` per accepted batch, and number the result after the tick. Freeze the timestep, rounding, iterations, and limits in the profile. Apply regular commands in slice order to staged state, then resolve character requests in collider-ID order before advancing rigid bodies. Each kind has a strictly increasing positive ID high-water mark saved in checkpoints. Remove attached colliders and joints with a body. Reject stale IDs, conflicting character targets, and out-of-range commands with no partial state, events, or tick advance. Buffered queries and draw calls read committed state. Games issue commands from seed, recorded input, and deterministic state. Wall clock and host scheduling stay outside the batch.
2. **Numbers and geometry.** Canonicalize `WorldPos` by checked rebasing, derive local deltas with widened integers, and keep raw fixed values at the public boundary. The fixed-point solver widens intermediates before dividing or narrowing, uses specified rounding (toward zero for signed scalar narrowing and toward the start for cast advance), and rejects range overflow. Only angles wrap deliberately. Validate positive extents and dynamic mass/inertia, and validate strictly convex polygons with counterclockwise winding, a canonical first vertex, and no duplicate or collinear vertices. Capsules use a local Y-aligned segment with circular caps. An AABB's center is a world-aligned offset from the owner's position, and its orientation stays zero regardless of owner rotation. Its local rotation must be zero. A box's offset and axes rotate with its owner. A tile collider is a static, axis-aligned finite `TileRect` in the existing world grid. Its poses cannot transform the tile coordinates. One-way platforms are static or kinematic convex colliders.
3. **Rigid bodies and constraints.** Dynamic bodies integrate gravity and impulses, exchange contact impulses, and may sleep. Kinematic targets are prescribed for one tick and may move dynamic bodies. Without a new target a kinematic body holds its pose. Static bodies hold their pose. Solver contacts require at least one dynamic body, two solid participants, and both mask intersections to be nonzero. Same-body pairs are excluded. A joint can suppress contacts for its pair of bodies. Use a common material mix (minimum friction, maximum restitution). Distance holds the length between anchors. Revolute holds the anchors together and frees rotation. Prismatic preserves relative angle, constrains translation to its axis, and obeys configured travel limits. Weld holds relative angle and coincident anchors. Hard constraints are judged by bounded error under load. For the fixed solver, start with deterministic broad-phase candidates, sorted manifolds in stable ID and feature order, and a fixed-count iterative impulse solve with warm starting. Drive decisions from canonical keys and explicit ordering, including simultaneous impacts and any future worker reductions.
4. **Sensors and queries.** Sensors never generate impulses. Compute the difference between the previous and current sets of positive-area, mask-eligible sensor pairs. Pairs added to the set emit one Enter and pairs removed emit one Exit, including removal or a mask change. Tick 0 has an empty set. Sensors can overlap any body kind and use the same-body exclusion. Overlap transitions inside a tick have no event if the pair's membership is unchanged at commit. Sort events by the two ascending collider IDs before handing them to the game. Casts are read-only closed-segment queries with translation-only shape casts at a fixed orientation. They include hits at the endpoint and report an initial interior overlap at time zero with no normal. A boundary start that moves into or along a surface contributes a time-zero hit. An outward-only boundary start does not. A zero-displacement cast is a point or shape overlap test that includes boundary contact. Return an outward fixed-point normal for surface hits with a defined face selection, then pick the nearest hit by reported time, collider ID, and tile coordinate in that order. Quantize time toward the start. Filters apply in both directions, with explicit sensor and one-way inclusion. Tile hits keep a stable grid coordinate even if a backend merges neighboring solids.
5. **CCD and sleeping.** CCD bodies seek the earliest solid impact against eligible static and moving bodies, including relative translation and angular motion of rotating convex shapes, with stable tie ordering. Subdivide the motion or conservatively bound swept rotation. When the budget runs out, hold every affected mover, including a moving counterpart if needed, at its last known safe pose for the rest of the tick. Return the affected mover IDs in sorted order, including any kinematic target that was shortened. Ordinary contact slop still applies at a resolved impact. CCD controls solid contacts, while sensors keep committed-tick semantics. Sleeping settles a connected dynamic island after the configured number of ticks below its thresholds. An impulse, explicit velocity change, moving support, or topology/filter edit that affects an island wakes it before solve. Preserve island and activation history in checkpoints.
6. **Character controller.** A request controls one kinematic body with one solid convex mover collider. Resolve from the staged poses after tile edits. Cast against static and kinematic solids at their staged starting poses using the mover's mask. Dynamic bodies participate through solver contacts and can be pushed. Resolve simultaneous characters independently against the same view, then submit their paths together. Sweep with the configured skin, slide tangentially, and mark ground only when the normal's dot with +Y meets `min_ground_dot`. Reject climbing steeper slopes. For a grounded lateral obstruction, try up, forward, then down, accepting the step only with clearance and walkable support across the minimum step depth. Use a downward skin probe for initial support and snap down within the configured distance after grounded motion without an upward request. A one-way platform's front plane is the plane through its support point along the configured normal. Block a sweep approaching that plane when the mover's nearest support point starts on the front side or within the skin behind it. Supporting probes use the same rule. The specified drop-through ID bypasses both probes and sweeps for the request. A game can include platform carry in the supplied movement. One-way colliders act as solids for ordinary rigid bodies. Advance the prescribed kinematic mover along the accepted waypoints in order at a fixed-point rate proportional to segment length. CCD and solver contacts see that path. Report actual displacement and final ground after any CCD clamp.
7. **Snapshot and hash.** Checkpoint at committed tick boundaries. Use a versioned little-endian envelope with backend identity, config, tick, and length-delimited state. Include every state field that can change future ticks, including allocation high-water marks, tile edits, pending kinematic state if any, sensor overlap pairs, activation, and any warm-start or broad-phase state that affects solve order. Store geometry and engine IDs in canonical order. Rebuild a cache only when its absence is observationally equivalent, including for the next tick. Feed the same canonical, domain-tagged state to an ordered `game::StateHasher` with explicit lengths and fixed-width fields. The backend may stream an equivalent encoding to avoid allocating a full snapshot each tick. Restore validates the entire payload, including its identity and config, before replacing state.
8. **Debug view.** Emit fixed-point world-space segments for the requested categories through a sink. Stable geometry IDs and draw order help compare fixtures. A renderer can convert positions after the hook. Drawing, changing flags, and running queries cannot change snapshot bytes, hashes, or future results.

## Integration and compatibility

- Opt in per game via serialized config and `Game::init`. Put the backend name, behavior/snapshot revision, and numeric profile in the physics-enabled config so replay v1 already records the exact effective choice. Select from a registry without machine-specific fallback. An unavailable or incompatible backend fails initialization or restore with a clear error. A project may switch solvers for new runs. Existing replays and checkpoints continue to use their original backend and profile, and a rollback peer handshake can require that identity before exchanging inputs or snapshots.
- Inside `Game::tick`, turn `Inputs` and game state into one ordered physics batch. Read committed body state and sensor results for gameplay, and use `TickCtx` to emit replay-visible game events in order. Include the backend's ordered digest in `Game::hash` for opted-in games. `Game::State: Clone` must preserve the full backend state, via a solver clone or lossless checkpoint. Implement the state's `Serialize` for inspection with fixed-point public views. Replay verification uses config and inputs, and the checkpoint codec serves seek and rollback. Future networking can restore a checkpoint and replay corrected inputs, discarding and regenerating events for replaced ticks.
- Keep the current `world` query APIs callable and their existing semantics intact. The tile adapter reads a bounded rectangle from `TileMap` and submits sorted occupancy and edits without turning opaque-only tiles into solids. It can reuse the grid kernels where their semantics match, while the generic casts provide times and normals under the new rules. The contract owns the physics copy of occupancy, with dirty tile edits sent in the same tick as their game-world change. Navigation continues to use the map, distance fields and pathfinding. The horde continues through its steering, grid, and simulator snapshot path.
- Start gameplay wiring with a small headless physics fixture. A later survival integration can use a player controller, door tile updates, and selected objects. Keep existing Pong and Lantern paths and game replay v1 compatibility. Preserve Pong's 3,600-tick two-bot hash `125a5681757a3348` and Lantern's 600-tick bot hash `e8aecd14507a9b7f`, including the current [headless web hash exports](../../../crates/web/src/lib.rs).

## Conformance gate

Run one set of fixture functions against each registered factory, using only the common contract types. Exercise the harness first with a scripted backend and small hand-authored fixtures. Share fixture inputs, expected IDs, event arrays, and tolerances across production backends. Assert exact results for discrete rules and exact representable geometry cases. Use shared bounds on position, angle, and constraint error for solver quality tests. A backend has one exact hash and event stream per input trace across platforms and checkpoint paths. Different solvers can meet the same quality bounds with different trajectories, so freeze per-profile hash streams as well as the common behavioral expectations. Register a profile in the shipping matrix only after it passes the entire suite.

- `body_kinds_and_commands_commit_in_tick_order` checks dynamic response, prescribed kinematics, static poses, multi-collider removal, stale IDs, and atomic batch failure.
- `convex_shapes_and_tile_seams_obey_geometry_rules` checks circle, axis-aligned box and its world-aligned center offset, rotated box, convex polygon, capsule, negative tiles, and contiguous wall sliding across chunk seams.
- `layers_sensors_and_removal_emit_sorted_edges` checks both masks, stationary/kinematic sensors, stable overlap, deletion, filter changes, and zero physical response, with exact event arrays.
- `casts_include_endpoints_and_break_ties_by_id` checks zero motion, initial overlap, inward and outward boundary starts, grazing, equal-time shapes and tiles, reported normals, and exclusion filters.
- `tile_edits_change_contact_and_queries_on_commit` checks that opening and closing a door changes solid occupancy in both paths at the agreed tick, while opacity remains a world concern.
- `stacks_settle_and_sleep_then_wake` checks a resting box stack, sleeping and waking as an island, and bounded penetration, drift, and energy over a long fixed trace.
- `distance_revolute_prismatic_and_weld_hold_under_load` checks error bounds on locked axes, permitted motion, travel limits, and the connected-body contact flag.
- `ccd_blocks_thin_walls_and_moving_pairs` checks a fast body against a thin tile wall, angular sweeps, and crossing dynamic and kinematic targets, including two fast CCD bodies, tied impacts, and bounded budget exhaustion.
- `character_handles_slopes_steps_and_one_way_platforms` checks each threshold on both sides, grounded snap and jump, step waypoints and clearance, inadequate step depth, moving platforms, a dynamic push, traversal from below, landing from above, and explicit drop-through.
- `invalid_geometry_and_numeric_limits_fail_atomically` checks invalid polygons, zero mass, far-origin precision and bounded queries, and invalid or incompatible snapshots with the original world unchanged.
- `rollback_preserves_contacts_sleep_and_sensor_history` checkpoints a live stack, loaded joint, and active sensor pair, restores into a fresh world, then compares the next tick and full continuation including allocation, CCD, controller output, and event order. Also branch from the same tick with corrected input and compare to a fresh run of that branch.
- `same_profile_hashes_match_native_and_wasm` checks every tick of a shared headless trace and exchanges mid-run checkpoint bytes between macOS, Linux, and wasm. Run actual wasm code through a headless harness and compare hashes, events, checkpoint bytes, and restored continuations. A wasm compile check and today's [horde parity runner](../../../xtask/modal/xp_hashes.rs) cover different risks.
- `debug_queries_leave_step_and_snapshot_unchanged` checks requested geometry categories and full state and trajectory parity with debug drawing and queries enabled.
- `physics_game_replay_verifies_and_seeks` checks a registered fixture game by replaying config, seed, and inputs and comparing hashes and events after seek. Assert a clear error when the pinned backend is unavailable.
- `legacy_games_keep_their_recorded_hashes` checks frozen Pong and Lantern replays plus the pinned bot runs and confirms the horde path never constructs a physics world.

## Build lanes and landing order

Keep implementation steps within 300 changed non-test Rust and WGSL lines. Each new behavior starts with a new integration test file, seen red first, with existing files preserved. Add fixture cases in fresh files as lanes land. The conformance harness is a regular headless integration target, with separate activation of each supported build through the runner. The reviewer owns gate and new workspace member approval. [Working process](../../PROCESS.md)

| Lane | Commit slices | Can start after |
| --- | --- | --- |
| Contract and harness | Approve the member and land types, backend factory, validated config and ordering, then scripted fixtures, legacy baselines, and the cross-target trace runner. Freeze shared expectations before production implementations. | Owner decision |
| Fixed collision and world adapter | Circle and box contacts and casts, then convex and capsule geometry, deterministic broad phase, collision filtering and sensors, and bounded tile occupancy and edits. | Contract and corresponding fixtures |
| Fixed rigid-body solver | Dynamic and kinematic integration, friction and restitution, resting and sleeping islands, individual joint types, then bounded CCD cases. | Body types and relevant collision slices |
| Character and debug | Controller query policy, slopes, steps and one-way platforms, then segment output and its state-invariance test. | Relevant collision and cast slices |
| Snapshot and game wiring | Versioned hash/codec slices next to each new stateful solver feature, then restore parity, opt-in fixture game, replay, and headless wasm/native lanes. | Contract, with game cutover after all required solver slices |
| Optional Rapier | Separate dependency approval, then conversion and profile checks, geometry and tile/sensor adapter, joints and CCD gaps, checkpoints, and native/wasm parity. Repeat the same conformance gate and measure build and bundle cost. | Frozen seam and explicit owner approval |

Freeze numeric limits and integer tolerances per fixture before the solvers land, including stack sizes and measurement ticks, load and error bounds for joints, cast precision, and CCD motion and work budgets. Treat separate shipping profiles as separate release artifacts. Run the native checks, wasm compile checks, runtime without defaults, and the headless cross-target parity lane before enabling a game. Require the legacy hashes at every integration step.

## Rust dependencies

- For A, use the in-tree `fixed`, `world`, and ordered `game` hasher, with `std` ordered collections and packed arrays as appropriate. Reuse existing `serde` support for config and state inspection. Use a versioned fixed-width checkpoint codec. No third-party physics dependencies for this route.
- For B or C, propose an exact `rapier2d` release after checking its manifest, transitive licenses/advisories, lockfile and Linterna's pinned toolchain. The candidate uses the 2D `f32` profile with `enhanced-determinism` and `serde-serialize`, matching numeric features on native and wasm. Review the full dependency graph, including Parry and math support, and the checkpoint codec before any manifest changes. The upstream bincode example is a candidate for codec evaluation. Land approvals on the trusted gate base first. Keep the adapter optional for C and continue checking the no-default-features build. [Crate manifest](https://docs.rs/crate/rapier2d/latest/source/Cargo.toml), [feature flags](https://docs.rs/crate/rapier2d/latest/features), [serialization guide](https://rapier.rs/docs/user_guides/rust/serialization/)

## Decisions (2026-12-03)

The owner delegated these calls ("do what makes things the best"). Each is recorded with its reason so it can be revisited.

1. **Our own fixed-point solver first (option A), with the seam ready for an optional Rapier backend later (C).** Determinism on every target and exact rollback state are the engine's core promises. Rapier's cross-platform guarantee is conditional on an f32 profile, and its checkpoint parity would have to be proven and re-proven on every upgrade. Rapier is a later, separately approved lane that must pass the same suite.
2. **Quality bar: a headless physics fixture game** (it doubles as the sample game later) with four scenes: a 20-box stack that settles and sleeps within 3 seconds of game time with no visible jitter; a 10-link revolute chain carrying a load; bullets at 2 world units per tick into 1-unit tile walls with no tunnelling; and a platformer character with 45 degree slopes, 0.5-unit steps and one-way platforms. Budgets: 1,000 awake dynamic bodies in contact under 4 ms per tick native release and under 8 ms in wasm on this Mac class; at most 300 KB of compressed wasm for the physics crate. Measure, then freeze these numbers in the fixtures.
3. **Precision envelope: one physics world spans at most 16,384 world units from its origin on each axis, with at most 64 units of motion per body per tick.** Bodies outside that range are rejected at creation. That covers a 4x4-chunk map with room to spare. Origin shifting is deferred until a game needs a bigger single world.
4. **Support windows: every released physics profile stays registered and replayable for the whole engine major version** (an upgrade adds a new profile and never edits an old one). Rollback history for future networking defaults to 16 ticks and is configurable.

## Review notes for later lanes (2026-12-03)

- **Velocity envelope.** Commands are validated one at a time, so `SetVelocity` plus impulses in one batch can exceed 64 units per tick. Each solver rejects the whole batch (no partial state, per Fixed rule 1) when a body's resulting velocity leaves the envelope, and its first collision slice adds a fixture for it.
- **Restoring topology.** `CommandState` (ID high-water marks and body, collider and joint topology) has no public encode or decode yet; the scripted backend rebuilds it by replaying commands. The snapshot and game-wiring lane adds one shared canonical codec for it (additive) before the first solver lane writes its own checkpoints.
- **Running the suite against real solvers.** `fixtures::verify_registered(registry, required)` is the entry point for production profiles. The first solver lane adds the integration target that calls it with the capabilities that profile ships with; `PhysicsFactory::supports` has no default, so a backend cannot skip a quality scene by omission.
- **Wasm parity.** `same_profile_hashes_match_native_and_wasm` currently runs native traces against frozen hashes; the wasm run itself belongs to the snapshot and game-wiring lane.
- **Weaker checks to tighten with the solver:** the angular CCD case should bound the box tip height rather than only rejecting a 90 degree pose, the legacy test should pin a horde hash, and `stage` should stop cloning the whole command state each tick before the 4 ms budget is measured.
