# 3D Track 7: Multi-Level 3D Navigation and Spatial Audio Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver multi-story float-free 3D navigation (`crates/nav3d` with stairs, bridges, off-mesh links, 3D funnel pathfinding, crowd steering, and `agent` `spatial_check` reachability) plus deterministic 3D positional audio (`TickCtx::emit_at_3d` and `crates/audio` 3D listener pan/falloff).

**Architecture:** `"nav3d"` is already pre-registered in `FLOAT_FREE_CRATES` by Track 1 (`D3-G`). `crates/nav3d` builds multi-layer walkable `NavMesh3d` graphs from `TriMesh3` / `SpatialWorld3d` geometry (filtering by `max_slope`, `agent_height` ceiling clearance, `agent_radius` wall erosion, and `max_step` stair connectivity, plus explicit jump/drop `OffMeshLink3d`s), solves deterministic A* + 3D portal funnel string-pulling + 3D horizontal/slope steering, and powers `spatial_check` `Reachability`. `crates/game` adds `TickCtx::emit_at_3d(kind, id, value, pos: WorldPos3)` stored in optional `event_positions_3d`, and `crates/audio` computes 3D distance attenuation and listener-relative azimuth panning (`QuatFx::conjugate` into listener frame).

**Tech Stack:** Safe Rust 2024 (`#![forbid(unsafe_code)]`), `fixed`, `game`, `geom3d`, `nav3d`, `agent`, `audio`, `goals`.

**Spec:** `docs/superpowers/specs/2026-12-22-25d-3d-architecture-design.md`

## Global Constraints

- Prerequisites: Tracks 1 (including `D3-G` + `GATE_EPOCH` bump) through 6 merged to `develop`.
- `crates/nav3d` is 100% float-free (`#![forbid(unsafe_code)]`), using `BinaryHeap` with total-order integer tie-breakers (`(f_cost, g_cost, poly_id)`) so paths are identical on every target. All test geometry fixtures live in `crates/nav3d/tests/support/mod.rs` (never in `src/`).
- `event_positions_3d` on `GameReplay` uses `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]` so all existing 2D replay files remain byte-for-byte unchanged, and rebases event indices inside `TickCtx::at_seed_tick` so `Shell<G>` games preserve exact 3D event indices.
- Every step changes at most **300 lines** of non-test source. No em dashes or emojis.

## Review Focus

- Multi-story overlap (a bridge or second floor at `y = 3.0` directly above a ground corridor at `y = 0.0` with identical `(x, z)` coordinates): `NavMesh3d::closest_poly` and pathfinding must resolve the correct vertical floor layer and reject low-ceiling crawlspaces (`ceiling_gap < agent_height`); pinned in Task 1 (`navmesh3d_separates_stacked_floors_and_rejects_low_ceilings`).
- Equal-cost symmetric paths around a square pillar in `NavMesh3d::find_path`: tie-breaking must be strictly deterministic by `(f_cost, g_cost, poly_id)` with bounded `max_nodes` so disconnected goals fail fast without scanning unbounded graphs; pinned in Task 2 (`nav3d_astar_and_funnel_route_over_stairs_and_break_ties_deterministically`).
- `spatial_check` `Reachability` when a crate blocks a doorway in a `.scene3d.json` room: must report `ok: false` with the blocked landmark pair and nearest reachable world witness position; pinned in Task 4 (`spatial_check_reachability_detects_blocked_3d_doorway`).
- 3D positional audio directly behind (`+Z` in listener local space), directly above (`+Y`), and coincident with the listener (`distance == 0`), plus `Shell<G>` `emit_at_3d` index rebasing and 2D replay JSON omission: pinned in Task 5 (`audio_3d_pans_listener_relative_azimuth_and_shell_rebases_emit_at_3d`).
- Autonomous `goals::Bot<Arena3d>` playtesting `Arena3d` across stairs and elevated platforms: must reach 100% of collectibles headlessly with deterministic hashes; pinned in Task 6 (`goals_bot_completes_multistory_arena3d_deterministically`).

## File Structure

- Create: `crates/nav3d/Cargo.toml`, `crates/nav3d/src/lib.rs`, `crates/nav3d/src/build.rs`, `crates/nav3d/src/path.rs`, `crates/nav3d/src/steering.rs`
- Modify: `crates/agent/Cargo.toml`, `crates/agent/src/spatial3d/check.rs`
- Modify: `crates/game/src/event_position.rs`, `crates/game/src/ctx.rs`, `crates/game/src/session.rs`, `crates/game/src/replay.rs`, `crates/game/src/moment.rs`, `crates/netplay/src/timeline/history.rs`
- Modify (protected): `crates/game/tests/moment_link.rs`
- Create: `crates/audio/src/spatial3d.rs`
- Modify: `crates/audio/src/events.rs`, `crates/audio/src/lib.rs`, `crates/runtime/src/game_runner.rs`, `crates/web/src/player.rs`
- Modify: `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs`, `crates/samples/Cargo.toml`, `crates/samples/src/arena_3d.rs`, `crates/app/src/registry.rs`, `docs/GUIDE.md`

---

### Task 1: `crates/nav3d` Multi-Layer Walkable `NavMesh3d` Builder (`[N3-1]`)

**Files:**
- Create: `crates/nav3d/Cargo.toml`, `crates/nav3d/src/lib.rs`, `crates/nav3d/src/build.rs`
- Test: `crates/nav3d/tests/support/mod.rs`, `crates/nav3d/tests/build_multistory.rs`

**Interfaces:**
- Consumes: `fixed::{Aabb3, Angle, Fx, Vec3Fx}`, `geom3d::TriMesh3`, `game::d3::SpatialWorld3d`
- Produces:
  - `pub struct NavAgent3d { pub radius: Fx, pub height: Fx, pub max_slope: Angle, pub max_step: Fx }`
  - `pub struct OffMeshLink3d { pub start: Vec3Fx, pub end: Vec3Fx, pub bidirectional: bool, pub cost_scale: Fx }`
  - `pub struct NavMesh3d` (`from_trimesh(&TriMesh3, &NavAgent3d, &[OffMeshLink3d]) -> Result<NavMesh3d, Nav3dError>`, `from_spatial(&SpatialWorld3d, &NavAgent3d) -> Result<NavMesh3d, Nav3dError>`, `closest_poly(Vec3Fx, vertical_extents: Fx) -> Option<(u32, Vec3Fx)>`, `describe_spatial(&self, &mut SpatialWorld3d)`, `<= 240` lines)
- Gate flag: `--allow-new-member nav3d`

- [ ] **Step 1: Write failing test `crates/nav3d/tests/build_multistory.rs` (with `crates/nav3d/tests/support/mod.rs`)**

```rust
mod support;

use fixed::{Angle, Fx, Vec3Fx};
use nav3d::NavAgent3d;

#[test]
fn navmesh3d_separates_stacked_floors_and_rejects_low_ceilings() {
    let agent = NavAgent3d {
        radius: Fx::ratio(2, 5),
        height: Fx::ratio(18, 10),
        max_slope: Angle::from_degrees(45),
        max_step: Fx::ratio(35, 100),
    };
    let mesh = support::two_floor_bridge_and_low_duct_fixture(&agent);
    let ground = mesh.closest_poly(Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 10), Fx::ZERO), Fx::ONE).unwrap();
    let bridge = mesh.closest_poly(Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::ZERO), Fx::ONE).unwrap();
    assert_ne!(ground.0, bridge.0);
    assert!(mesh.closest_poly(Vec3Fx::new(Fx::from_int(8), Fx::ZERO, Fx::ZERO), Fx::ratio(1, 2)).is_none());
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p nav3d`, expect FAIL**
- [ ] **Step 3: Implement `crates/nav3d/src/{lib,build}.rs` (slope filtering, vertical ceiling clearance check, stair-step portal linking, and `OffMeshLink3d` edges)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p nav3d && cargo clippy -p nav3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[N3-1] Create crates/nav3d with multi-story NavMesh3d builder`**

---

### Task 2: Deterministic 3D A* and Stair-Aware Portal Funnel Pathfinding (`[N3-2a]`)

**Files:**
- Create: `crates/nav3d/src/path.rs`
- Modify: `crates/nav3d/src/lib.rs`
- Test: `crates/nav3d/tests/path3d.rs`

**Interfaces:**
- Consumes: `NavMesh3d`, `Vec3Fx`, `Fx`
- Produces:
  - `pub struct NavPath3d { pub waypoints: Vec<Vec3Fx>, pub used_links: Vec<usize> }`
  - `NavMesh3d::find_path(&self, start: Vec3Fx, goal: Vec3Fx, max_nodes: usize) -> Result<NavPath3d, Nav3dError>` (`<= 220` lines)

- [ ] **Step 1: Write failing test `crates/nav3d/tests/path3d.rs`**

```rust
mod support;

use fixed::{Angle, Fx, Vec3Fx};
use nav3d::NavAgent3d;

#[test]
fn nav3d_astar_and_funnel_route_over_stairs_and_break_ties_deterministically() {
    let agent = NavAgent3d {
        radius: Fx::ratio(2, 5), height: Fx::ratio(18, 10),
        max_slope: Angle::from_degrees(45), max_step: Fx::ratio(35, 100),
    };
    let mesh = support::two_floor_staircase_fixture(&agent);
    let p1 = mesh.find_path(Vec3Fx::ZERO, Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::from_int(-6)), 512).unwrap();
    let p2 = mesh.find_path(Vec3Fx::ZERO, Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::from_int(-6)), 512).unwrap();
    assert_eq!(p1.waypoints, p2.waypoints);
    assert_eq!(*p1.waypoints.last().unwrap(), Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::from_int(-6)));
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p nav3d --test path3d`, expect FAIL**
- [ ] **Step 3: Implement deterministic A* (`BinaryHeap<Reverse<(i64, i64, u32)>>`) and 3D portal funnel string-pulling (preserving vertical step/ramp inflection waypoints) in `path.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p nav3d && cargo clippy -p nav3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[N3-2a] Add deterministic 3D A* and stair-aware funnel pathfinding`**

---

### Task 3: 3D Crowd Separation and Path-Following Steering (`[N3-2b]`)

**Files:**
- Create: `crates/nav3d/src/steering.rs`
- Modify: `crates/nav3d/src/lib.rs`
- Test: `crates/nav3d/tests/steering3d.rs`

**Interfaces:**
- Consumes: `NavPath3d`, `Vec3Fx`, `Fx`
- Produces:
  - `pub struct SteeringAgent3d { pub pos: Vec3Fx, pub vel: Vec3Fx, pub radius: Fx, pub max_speed: Fx }`
  - `pub fn follow_path_3d(agent: &SteeringAgent3d, path: &NavPath3d, waypoint_radius: Fx) -> Vec3Fx` and `pub fn avoid_neighbors_3d(agent: &SteeringAgent3d, desired_vel: Vec3Fx, neighbors: &[SteeringAgent3d]) -> Vec3Fx` (`<= 160` lines)

- [ ] **Step 1: Write failing test `crates/nav3d/tests/steering3d.rs`**

```rust
use fixed::{Fx, Vec3Fx};
use nav3d::{SteeringAgent3d, avoid_neighbors_3d};

#[test]
fn steering3d_separates_head_on_agents_without_vertical_launch() {
    let a = SteeringAgent3d { pos: Vec3Fx::ZERO, vel: Vec3Fx::NEG_Z, radius: Fx::ratio(1, 2), max_speed: Fx::from_int(4) };
    let b = SteeringAgent3d { pos: Vec3Fx::new(Fx::ratio(1, 10), Fx::ZERO, Fx::from_int(-1)), vel: Vec3Fx::Z, radius: Fx::ratio(1, 2), max_speed: Fx::from_int(4) };
    let steered = avoid_neighbors_3d(&a, Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-4)), &[b]);
    assert!(steered.x < Fx::ZERO);
    assert_eq!(steered.y, Fx::ZERO);
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p nav3d --test steering3d`, expect FAIL**
- [ ] **Step 3: Implement `steering.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p nav3d && cargo clippy -p nav3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[N3-2b] Add 3D path-following and local-avoidance crowd steering`**

---

### Task 4: Wire `nav3d` into `agent` `spatial_check` Reachability and `linterna` Facade (`[N3-3]`)

**Files:**
- Modify: `crates/agent/Cargo.toml`, `crates/agent/src/spatial3d/check.rs`, `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs`
- Test: `crates/app/tests/spatial_check_reachability.rs`, `crates/app/tests/suite/main.rs`

**Interfaces:**
- Consumes: `nav3d::{NavAgent3d, NavMesh3d}`, `SpatialWorld3d`, `SpatialRule3d::Reachability`
- Produces:
  - Live `SpatialRule3d::Reachability { from_landmark, to_landmark }` evaluation in `agent::Engine`
  - `linterna` feature `nav3d = ["dep:nav3d", "dep:geom3d"]`
- Gate flags: `--allow-protected-edits crates/agent/Cargo.toml --allow-protected-edits crates/linterna/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/app/tests/spatial_check_reachability.rs` and append `mod spatial_check_reachability` to `crates/app/tests/suite/main.rs`**

```rust
use agent::{Engine, NoProgress, Response, parse_command};
use serde_json::json;

#[test]
fn spatial_check_reachability_detects_blocked_3d_doorway() {
    let mut engine = Engine::new(app::registry::preview_registry());
    let Response::Opened { session, .. } = engine
        .execute(parse_command(&json!({"command": "open", "game": "arena_3d", "seed": 1}).to_string()).unwrap(), &NoProgress)
        .unwrap()
    else { panic!("expected Opened") };

    let query = |s: &str, e: &mut Engine| -> bool {
        let cmd = json!({
            "command": "spatial_check",
            "session": s,
            "checks": [{"kind": "reachability", "from_landmark": "player_spawn", "to_landmark": "exit"}]
        });
        match e.execute(parse_command(&cmd.to_string()).unwrap(), &NoProgress).unwrap() {
            Response::SpatialChecked { ok, .. } => ok,
            other => panic!("unexpected {other:?}"),
        }
    };
    assert!(query(&session, &mut engine));

    let Response::Opened { session: blocked, .. } = engine
        .execute(
            parse_command(&json!({
                "command": "open", "game": "arena_3d", "seed": 1,
                "sets": ["/scene/nodes/door_blocker/pos/1=\"0.5\""]
            }).to_string()).unwrap(),
            &NoProgress,
        )
        .unwrap()
    else { panic!("expected Opened") };
    assert!(!query(&blocked, &mut engine));
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p app --test app_tests -- spatial_check_reachability::`, expect FAIL**
- [ ] **Step 3: Implement `Reachability` evaluation in `crates/agent/src/spatial3d/check.rs` and `linterna::nav3d` re-export**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent -p app -p linterna && cargo check -p linterna --no-default-features`, expect PASS**
- [ ] **Step 5: Commit `[N3-3] Connect nav3d to agent spatial_check reachability and linterna facade`**

---

### Task 5: `TickCtx::emit_at_3d`, `Shell` Index Rebasing, and Listener-Relative 3D Positional Audio (`[N3-4]`)

**Files:**
- Modify: `crates/game/src/event_position.rs`, `crates/game/src/ctx.rs`, `crates/game/src/session.rs`, `crates/game/src/replay.rs`, `crates/game/src/moment.rs`, `crates/netplay/src/timeline/history.rs`
- Modify (protected): `crates/game/tests/moment_link.rs`
- Create: `crates/audio/src/spatial3d.rs`
- Modify: `crates/audio/src/events.rs`, `crates/audio/src/lib.rs`, `crates/runtime/src/game_runner.rs`, `crates/web/src/player.rs`
- Test: `crates/game/tests/event_positions_3d.rs`, `crates/game/tests/suite/main.rs`, `crates/audio/tests/spatial_3d.rs`, `crates/audio/tests/suite/main.rs`

**Interfaces:**
- Consumes: `WorldPos3`, `QuatFx`, `Falloff`, `AudioPlayer`, `Shell`, `TickCtx::at_seed_tick`
- Produces:
  - `EventPosition3d(pub WorldPos3)` and `pub type EventPositions3d = BTreeMap<usize, EventPosition3d>;`
  - `TickCtx::emit_at_3d(&mut self, kind: &'static str, id: u32, value: i32, position: WorldPos3)` with `positions_3d` event-index rebasing by `offset = self.output.events.len()` inside `TickCtx::at_seed_tick` (so `Shell<G>` games preserve exact 3D event indices!)
  - `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub event_positions_3d: BTreeMap<u32, EventPositions3d>` on `GameReplay` (initialized in `moment.rs`, `netplay/src/timeline/history.rs`, and `moment_link.rs`, and omitted from serialized JSON whenever empty so all 2D replays stay byte-identical)
  - `pub fn spatial_gain_and_pan_3d(listener_pos: WorldPos3, listener_rot: QuatFx, source_pos: WorldPos3, falloff: Falloff) -> Option<(f32, f32)>` and `AudioPlayer::handle_event_records_at_3d`
- Gate flag: `--allow-protected-edits crates/game/tests/moment_link.rs`

- [ ] **Step 1: Write failing tests `crates/game/tests/event_positions_3d.rs` and `crates/audio/tests/spatial_3d.rs` (plus `suite/main.rs` entries)**

```rust
use audio::{Falloff, spatial_gain_and_pan_3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};

#[test]
fn audio_3d_pans_listener_relative_azimuth_and_shell_rebases_emit_at_3d() {
    let falloff = Falloff { inner: 2, outer: 10 };
    assert_eq!(spatial_gain_and_pan_3d(WorldPos3::ORIGIN, QuatFx::IDENTITY, WorldPos3::ORIGIN, falloff), Some((1.0, 0.0)));
    let overhead = WorldPos3::from_units(Fx::ZERO, Fx::ONE, Fx::ZERO);
    assert_eq!(spatial_gain_and_pan_3d(WorldPos3::ORIGIN, QuatFx::IDENTITY, overhead, falloff), Some((1.0, 0.0)));
    let east = WorldPos3::from_units(Fx::from_int(4), Fx::ZERO, Fx::ZERO);
    let (_, pan_id) = spatial_gain_and_pan_3d(WorldPos3::ORIGIN, QuatFx::IDENTITY, east, falloff).unwrap();
    assert!((pan_id - 1.0).abs() < 1e-4);
    let face_east = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN.neg());
    let (_, pan_turned) = spatial_gain_and_pan_3d(WorldPos3::ORIGIN, face_east, east, falloff).unwrap();
    assert!(pan_turned.abs() < 1e-3);
}
```

And in `crates/game/tests/event_positions_3d.rs`: assert a `Shell<ThreeDSoundGame>` tick that emits a shell event followed by `ctx.emit_at_3d("boom", 1, 0, pos)` records `pos` at rebased index `1`, round-trips through `save_game_replay` / `load_game_replay`, and omits `"event_positions_3d"` completely from JSON when no 3D event fired.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p game --test game_tests -- event_positions_3d::`, expect FAIL**
- [ ] **Step 3: Implement `emit_at_3d`, `TickCtx::at_seed_tick` rebasing, `GameReplay::event_positions_3d`, and `audio::spatial3d`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p game -p netplay -p audio -p runtime`, expect PASS**
- [ ] **Step 5: Commit `[N3-4] Add TickCtx::emit_at_3d with Shell rebasing and 3D positional audio`**

---

### Task 6: Autonomous `goals::Bot<Arena3d>` and 3D Guide Documentation (`[N3-5]`)

**Files:**
- Modify: `crates/samples/Cargo.toml`, `crates/samples/src/arena_3d.rs`, `crates/app/src/registry.rs`, `docs/GUIDE.md`
- Test: `crates/samples/tests/arena_3d_goals_bot.rs`, `crates/samples/tests/suite/main.rs`

**Interfaces:**
- Consumes: `linterna::nav3d::*`, `linterna::goals::{Bot, Intent}`, `fixed::Rng`, `TickCtx::emit_at_3d`, `Arena3d`
- Produces:
  - `"goals"` and `"nav3d"` enabled on `linterna` in `crates/samples/Cargo.toml`
  - `pub struct Arena3dPathBot` implementing `linterna::goals::Bot<Arena3d>` (`Bot::start` and `Bot::intent(&mut self, state, tick, rng) -> Intent` driving `Intent.player` movement and `Intent.aim` yaw/pitch), registered on `arena_3d` in `crates/app/src/registry.rs` under `#[cfg(feature = "fixtures")]`
  - 2.5D and 3D authoring + MCP spatial verification chapter in `docs/GUIDE.md`
- Gate flag: `--allow-protected-edits crates/samples/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/samples/tests/arena_3d_goals_bot.rs` and append `mod arena_3d_goals_bot` to `crates/samples/tests/suite/main.rs`**

```rust
use linterna::fixed::Rng;
use linterna::game::Inputs;
use linterna::game::session::Session;
use linterna::goals::Bot;
use samples::arena_3d::{Arena3d, Arena3dPathBot, Config};

#[test]
fn goals_bot_completes_multistory_arena3d_deterministically() {
    let run = |seed: u32| {
        let cfg = Config::default();
        let mut session = Session::<Arena3d>::new(cfg.clone(), seed, 60).unwrap();
        let mut bot = Arena3dPathBot::start(&cfg, session.state(), 0);
        let mut rng = Rng::new(seed, 0);
        for _ in 0..600 {
            let intent = bot.intent(session.state(), session.tick_index(), &mut rng);
            let mut inputs = Inputs::default();
            inputs.players[0] = intent.player;
            inputs.aim[0] = intent.aim;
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
- [ ] **Step 3: Enable `linterna/{goals,nav3d}` in `samples/Cargo.toml`, implement `Bot<Arena3d>` for `Arena3dPathBot`, register under `#[cfg(feature = "fixtures")]` in `app::registry`, and document 2.5D/3D in `docs/GUIDE.md`**
- [ ] **Step 4: Run full workspace verification**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p nav3d -p audio -p agent -p samples -p app && cargo check -p app --no-default-features && cargo check -p samples --no-default-features --lib --bins && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check && cargo deny check`
Expected: PASS.

- [ ] **Step 5: Commit `[N3-5] Add NavMesh3d goals::Bot for Arena3d and 2.5D/3D guide section`**
