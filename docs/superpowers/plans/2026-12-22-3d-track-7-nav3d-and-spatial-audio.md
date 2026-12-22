# 3D Track 7: Multi-Level 3D Navigation and Spatial Audio Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver multi-story float-free 3D navigation (`crates/nav3d` with stairs, bridges, off-mesh links, 3D funnel pathfinding, crowd steering, and `agent` `spatial_check` reachability) plus deterministic 3D positional audio (`TickCtx::emit_at_3d` and `crates/audio` 3D listener pan/falloff).

**Architecture:** `"nav3d"` is already pre-registered in `FLOAT_FREE_CRATES` by Track 1 (`D3-G`). `crates/nav3d` builds multi-layer walkable `NavMesh3d` graphs from `TriMesh3` / `SpatialWorld3d` geometry (filtering by `max_slope`, `agent_height` ceiling clearance, `agent_radius` wall erosion, and `max_step` stair connectivity, plus explicit jump/drop `OffMeshLink3d`s), solves deterministic A* + 3D portal funnel string-pulling + 3D horizontal/slope steering, and powers `spatial_check` `Reachability`. `crates/game` adds `TickCtx::emit_at_3d(kind, id, value, pos: WorldPos3)` stored in optional `event_positions_3d`, and `crates/audio` computes 3D distance attenuation and listener-relative azimuth panning (`QuatFx::conjugate` into listener frame).

**Tech Stack:** Safe Rust 2024 (`#![forbid(unsafe_code)]`), `fixed`, `game`, `geom3d`, `nav3d`, `agent`, `audio`, `goals`.

**Spec:** `docs/superpowers/specs/2026-12-22-25d-3d-architecture-design.md`

## Global Constraints

- Prerequisites: Tracks 1 (including `D3-G` + `GATE_EPOCH` bump) through 6 merged to `develop`.
- `crates/nav3d` is 100% float-free (`#![forbid(unsafe_code)]`), using `BinaryHeap` with total-order integer tie-breakers (`(f_cost, poly_id)`) so paths are identical on every target.
- `event_positions_3d` on `GameReplay` uses `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]` so all existing 2D replay files remain byte-for-byte unchanged.
- Every step changes at most **300 lines** of non-test source. No em dashes or emojis.

## Review Focus

- Multi-story overlap (a bridge or second floor at `y = 3.0` directly above a ground corridor at `y = 0.0` with identical `(x, z)` coordinates): `NavMesh3d::closest_poly` and pathfinding must resolve the correct vertical floor layer and reject low-ceiling crawlspaces (`ceiling_gap < agent_height`); pinned in Task 1 (`navmesh3d_separates_stacked_floors_and_rejects_low_ceilings`).
- Equal-cost symmetric paths around a square pillar in `NavMesh3d::find_path`: tie-breaking must be strictly deterministic by `(f_cost, g_cost, poly_id)` with bounded `max_nodes` so disconnected goals fail fast without scanning unbounded graphs; pinned in Task 2 (`nav3d_astar_and_funnel_route_over_stairs_and_break_ties_deterministically`).
- `spatial_check` `Reachability` when a crate blocks a doorway in a `.scene3d.json` room: must report `ok: false` with the blocked landmark pair and nearest reachable world witness position; pinned in Task 3 (`spatial_check_reachability_detects_blocked_3d_doorway`).
- 3D positional audio directly behind (`+Z` in listener local space), directly above (`+Y`), and coincident with the listener (`distance == 0`): directly above or coincident must pan center (`0.0`) without `0 / 0`, and behind must pan by local `x / sqrt(x^2 + z^2)` smoothly without flipping left/right; pinned in Task 4 (`audio_3d_pans_listener_relative_azimuth_and_handles_overhead_sources`).
- Autonomous `goals` bot playtesting `Arena3d` across stairs and elevated platforms: must reach 100% of collectibles headlessly with deterministic hashes; pinned in Task 5 (`goals_bot_completes_multistory_arena3d_deterministically`).

## File Structure

- Create: `crates/nav3d/Cargo.toml`, `crates/nav3d/src/lib.rs`, `crates/nav3d/src/build.rs`, `crates/nav3d/src/path.rs`, `crates/nav3d/src/steering.rs`
- Modify: `crates/agent/Cargo.toml`, `crates/agent/src/spatial3d/check.rs`
- Modify: `crates/game/src/event_position.rs`, `crates/game/src/ctx.rs`, `crates/game/src/session.rs`, `crates/game/src/replay.rs`
- Create: `crates/audio/src/spatial3d.rs`
- Modify: `crates/audio/src/events.rs`, `crates/audio/src/lib.rs`
- Modify: `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs`, `crates/samples/src/arena_3d.rs`

---

### Task 1: `crates/nav3d` Multi-Layer Walkable `NavMesh3d` Builder (`[N3-1]`)

**Files:**
- Create: `crates/nav3d/Cargo.toml`, `crates/nav3d/src/lib.rs`, `crates/nav3d/src/build.rs`
- Test: `crates/nav3d/tests/build_multistory.rs`

**Interfaces:**
- Consumes: `fixed::{Aabb3, Angle, Fx, Vec3Fx}`, `geom3d::TriMesh3`, `game::d3::SpatialWorld3d`
- Produces:
  - `pub struct NavAgent3d { pub radius: Fx, pub height: Fx, pub max_slope: Angle, pub max_step: Fx }`
  - `pub struct OffMeshLink3d { pub start: Vec3Fx, pub end: Vec3Fx, pub bidirectional: bool, pub cost_scale: Fx }`
  - `pub struct NavMesh3d` (`from_trimesh(&TriMesh3, &NavAgent3d, &[OffMeshLink3d]) -> Result<NavMesh3d, Nav3dError>`, `from_spatial(&SpatialWorld3d, &NavAgent3d) -> Result<NavMesh3d, Nav3dError>`, `closest_poly(Vec3Fx, vertical_extents: Fx) -> Option<(u32, Vec3Fx)>`, `describe_spatial(&self, &mut SpatialWorld3d)`)
- Gate flag: `--allow-new-member nav3d`

- [ ] **Step 1: Write failing test `crates/nav3d/tests/build_multistory.rs`**

```rust
use fixed::{Angle, Fx, Vec3Fx};
use nav3d::{NavAgent3d, NavMesh3d};

#[test]
fn navmesh3d_separates_stacked_floors_and_rejects_low_ceilings() {
    let agent = NavAgent3d {
        radius: Fx::ratio(2, 5),
        height: Fx::ratio(18, 10),
        max_slope: Angle::from_degrees(45),
        max_step: Fx::ratio(35, 100),
    };
    let mesh = NavMesh3d::two_floor_bridge_and_low_duct_fixture(&agent);
    let ground = mesh.closest_poly(Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 10), Fx::ZERO), Fx::ONE).unwrap();
    let bridge = mesh.closest_poly(Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::ZERO), Fx::ONE).unwrap();
    assert_ne!(ground.0, bridge.0);
    // Low duct with 1.0 m ceiling (< 1.8 m agent height) must produce no walkable polygon.
    assert!(mesh.closest_poly(Vec3Fx::new(Fx::from_int(8), Fx::ZERO, Fx::ZERO), Fx::ratio(1, 2)).is_none());
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p nav3d`, expect FAIL**
- [ ] **Step 3: Implement `crates/nav3d/src/{lib,build}.rs` (slope filtering, vertical ceiling ray/span clearance check, stair-step portal linking, and `OffMeshLink3d` edges)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p nav3d && cargo clippy -p nav3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[N3-1] Create crates/nav3d with multi-story NavMesh3d builder`**

---

### Task 2: Deterministic 3D A*, Portal Funnel Pathfinding, and 3D Steering (`[N3-2]`)

**Files:**
- Create: `crates/nav3d/src/path.rs`, `crates/nav3d/src/steering.rs`
- Modify: `crates/nav3d/src/lib.rs`
- Test: `crates/nav3d/tests/path_and_steering.rs`

**Interfaces:**
- Consumes: `NavMesh3d`, `Vec3Fx`, `Fx`
- Produces:
  - `pub struct NavPath3d { pub waypoints: Vec<Vec3Fx>, pub used_links: Vec<usize> }`
  - `NavMesh3d::find_path(&self, start: Vec3Fx, goal: Vec3Fx, max_nodes: usize) -> Result<NavPath3d, Nav3dError>`
  - `pub struct SteeringAgent3d { pub pos: Vec3Fx, pub vel: Vec3Fx, pub radius: Fx, pub max_speed: Fx }` and `follow_path_3d`, `avoid_neighbors_3d`

- [ ] **Step 1: Write failing test `crates/nav3d/tests/path_and_steering.rs`**

```rust
use fixed::{Angle, Fx, Vec3Fx};
use nav3d::{NavAgent3d, NavMesh3d};

#[test]
fn nav3d_astar_and_funnel_route_over_stairs_and_break_ties_deterministically() {
    let agent = NavAgent3d {
        radius: Fx::ratio(2, 5), height: Fx::ratio(18, 10),
        max_slope: Angle::from_degrees(45), max_step: Fx::ratio(35, 100),
    };
    let mesh = NavMesh3d::two_floor_staircase_fixture(&agent);
    let p1 = mesh.find_path(Vec3Fx::ZERO, Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::from_int(-6)), 512).unwrap();
    let p2 = mesh.find_path(Vec3Fx::ZERO, Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::from_int(-6)), 512).unwrap();
    assert_eq!(p1.waypoints, p2.waypoints);
    assert_eq!(*p1.waypoints.last().unwrap(), Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::from_int(-6)));
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p nav3d --test path_and_steering`, expect FAIL**
- [ ] **Step 3: Implement deterministic A* (`BinaryHeap<Reverse<(i64, i64, u32)>>`), 3D portal string-pulling (preserving vertical step/ramp inflection waypoints!), and horizontal-plane ORCA/separation steering**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p nav3d && cargo clippy -p nav3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[N3-2] Add deterministic 3D A*, stair-aware funnel paths, and 3D steering`**

---

### Task 3: Wire `nav3d` into `agent` `spatial_check` Reachability and `linterna` Facade (`[N3-3]`)

**Files:**
- Modify: `crates/agent/Cargo.toml`, `crates/agent/src/spatial3d/check.rs`, `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs`
- Test: `crates/agent/tests/spatial_check_reachability.rs`, `crates/agent/tests/suite/main.rs`

**Interfaces:**
- Consumes: `nav3d::{NavAgent3d, NavMesh3d}`, `SpatialWorld3d`, `SpatialRule3d::Reachability`
- Produces:
  - Live `SpatialRule3d::Reachability { from_landmark, to_landmark }` evaluation in `agent::Engine` (using `SpatialWorld3d::nav_tris` when populated by the game, or building an on-demand `NavMesh3d::from_spatial` with default/requested `NavAgent3d`)
  - `linterna` feature `nav3d = ["dep:nav3d", "dep:geom3d"]`
- Gate flags: `--allow-protected-edits crates/agent/Cargo.toml --allow-protected-edits crates/linterna/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/agent/tests/spatial_check_reachability.rs` and append `mod spatial_check_reachability` to `crates/agent/tests/suite/main.rs`**

```rust
use agent::{Command, Engine, NoProgress, Response};
use serde_json::json;

#[test]
fn spatial_check_reachability_detects_blocked_3d_doorway() {
    let mut engine = Engine::with_test_3d_room();
    let Response::Opened { session, .. } = engine.execute(
        agent::parse_command(&json!({"command": "open", "game": "arena_3d", "seed": 1}).to_string()).unwrap(),
        &NoProgress,
    ).unwrap() else { panic!("expected Opened") };

    let check = |s: &str, e: &mut Engine| {
        let cmd = json!({
            "command": "spatial_check",
            "session": s,
            "checks": [{"kind": "reachability", "from_landmark": "player_spawn", "to_landmark": "exit"}]
        });
        engine_check_ok(e, &cmd.to_string())
    };
    assert!(check(&session, &mut engine));

    let branched = engine_branch_with_door_blocker(&mut engine, &session);
    assert!(!check(&branched, &mut engine));
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent --test agent_tests -- spatial_check_reachability::`, expect FAIL**
- [ ] **Step 3: Implement `Reachability` evaluation in `crates/agent/src/spatial3d/check.rs` and `linterna::nav3d` re-export**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent -p linterna && cargo check -p linterna --no-default-features`, expect PASS**
- [ ] **Step 5: Commit `[N3-3] Connect nav3d to agent spatial_check reachability and linterna facade`**

---

### Task 4: `TickCtx::emit_at_3d` and Listener-Relative 3D Positional Audio (`[N3-4]`)

**Files:**
- Modify: `crates/game/src/event_position.rs`, `crates/game/src/ctx.rs`, `crates/game/src/session.rs`, `crates/game/src/replay.rs`
- Create: `crates/audio/src/spatial3d.rs`
- Modify: `crates/audio/src/events.rs`, `crates/audio/src/lib.rs`, `crates/runtime/src/game_runner.rs`, `crates/web/src/player.rs`
- Test: `crates/audio/tests/spatial_3d.rs`, `crates/audio/tests/suite/main.rs`

**Interfaces:**
- Consumes: `WorldPos3`, `QuatFx`, `Falloff`, `AudioPlayer`
- Produces:
  - `TickCtx::emit_at_3d(&mut self, kind: &'static str, id: u32, value: i32, position: WorldPos3)`
  - Optional `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub event_positions_3d` on `GameReplay` and `Session::event_positions_3d()`
  - `pub fn spatial_gain_and_pan_3d(listener_pos: WorldPos3, listener_rot: QuatFx, source_pos: WorldPos3, falloff: Falloff) -> Option<(f32, f32)>` and `AudioPlayer::handle_event_records_at_3d`

- [ ] **Step 1: Write failing test `crates/audio/tests/spatial_3d.rs` and append `mod spatial_3d` to `crates/audio/tests/suite/main.rs`**

```rust
use audio::{Falloff, spatial_gain_and_pan_3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};

#[test]
fn audio_3d_pans_listener_relative_azimuth_and_handles_overhead_sources() {
    let falloff = Falloff { inner: 2, outer: 10 };
    // Coincident and directly overhead (+Y) pan dead-center 0.0 at full gain 1.0.
    assert_eq!(spatial_gain_and_pan_3d(WorldPos3::ORIGIN, QuatFx::IDENTITY, WorldPos3::ORIGIN, falloff), Some((1.0, 0.0)));
    let overhead = WorldPos3::from_units(Fx::ZERO, Fx::ONE, Fx::ZERO);
    assert_eq!(spatial_gain_and_pan_3d(WorldPos3::ORIGIN, QuatFx::IDENTITY, overhead, falloff), Some((1.0, 0.0)));
    // Source at +X (4m right) pans +1.0; turning listener 90 deg right (facing +X) brings source dead-ahead (pan 0.0)!
    let east = WorldPos3::from_units(Fx::from_int(4), Fx::ZERO, Fx::ZERO);
    let (_, pan_id) = spatial_gain_and_pan_3d(WorldPos3::ORIGIN, QuatFx::IDENTITY, east, falloff).unwrap();
    assert!((pan_id - 1.0).abs() < 1e-4);
    let face_east = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN.neg());
    let (_, pan_turned) = spatial_gain_and_pan_3d(WorldPos3::ORIGIN, face_east, east, falloff).unwrap();
    assert!(pan_turned.abs() < 1e-3);
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p audio --test audio_tests -- spatial_3d::`, expect FAIL**
- [ ] **Step 3: Implement `emit_at_3d` (omitted from 2D replay JSON when empty) and `spatial3d.rs` listener-frame projection (`local = listener_rot.conjugate().rotate(delta)`, `pan = local.x / sqrt(local.x^2 + local.z^2)` when horizontal distance > 0 else `0.0`)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p game -p audio -p runtime`, expect PASS**
- [ ] **Step 5: Commit `[N3-4] Add TickCtx::emit_at_3d and listener-relative 3D positional audio`**

---

### Task 5: Autonomous `goals` Bot and 3D Guide Documentation (`[N3-5]`)

**Files:**
- Modify: `crates/samples/Cargo.toml`, `crates/samples/src/arena_3d.rs`, `crates/app/src/registry.rs`, `docs/GUIDE.md`
- Test: `crates/samples/tests/arena_3d_goals_bot.rs`, `crates/samples/tests/suite/main.rs`

**Interfaces:**
- Consumes: `linterna::nav3d::*`, `linterna::goals::Bot`, `TickCtx::emit_at_3d`, `Arena3d`
- Produces:
  - `Arena3dPathBot` registered on `arena_3d` using `NavMesh3d` + `LookTracker` to climb stairs, collect upper-floor objectives, and emit 3D spatial sound events
  - 2.5D and 3D authoring + MCP spatial verification chapter in `docs/GUIDE.md`
- Gate flag: `--allow-protected-edits crates/samples/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/samples/tests/arena_3d_goals_bot.rs` and append `mod arena_3d_goals_bot` to `crates/samples/tests/suite/main.rs`**

```rust
use game::session::Session;
use goals::Bot;
use samples::arena_3d::{Arena3d, Arena3dPathBot, Config};

#[test]
fn goals_bot_completes_multistory_arena3d_deterministically() {
    let run = |seed: u32| {
        let mut session = Session::<Arena3d>::new(Config::default(), seed, 60).unwrap();
        let mut bot = Arena3dPathBot::new(seed);
        for _ in 0..600 {
            let inputs = bot.choose(session.state(), session.tick());
            session.step(&inputs);
        }
        assert_eq!(session.state().remaining_objectives(), 0);
        assert!(!session.event_positions_3d().is_empty());
        session.hash()
    };
    for seed in [1, 2, 3] {
        assert_eq!(run(seed), run(seed));
    }
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p samples --test samples_tests -- arena_3d_goals_bot::`, expect FAIL**
- [ ] **Step 3: Implement `Arena3dPathBot`, register in `app::registry`, and document 2.5D/3D in `docs/GUIDE.md`**
- [ ] **Step 4: Run full workspace verification**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p nav3d -p audio -p agent -p samples -p app && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check && cargo deny check`
Expected: PASS.

- [ ] **Step 5: Commit `[N3-5] Add NavMesh3d goals bot for Arena3d and 2.5D/3D guide section`**
