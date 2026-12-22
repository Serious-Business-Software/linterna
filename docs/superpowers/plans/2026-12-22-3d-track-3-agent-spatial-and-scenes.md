# 3D Track 3: Agent 3D Spatial Control and Declarative Scenes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give AI agents zero-recompile declarative 3D scene composition (`crates/scene3d` + `.scene3d.json`) and complete 3D spatial perception and verification (`sheet_4up` multi-view captures, AOV passes, `inspect_3d` pixel picking and occlusion reports, and `spatial_check` grounding/intersection/framing assertions) across `linterna mcp`, `linterna repl`, and `agent::Engine`.

**Architecture:** `"scene3d"` is already pre-registered in `FLOAT_FREE_CRATES` by Track 1 (`D3-G`). Build `crates/scene3d` as a float-free hierarchical 3D scene graph with `.scene3d.json` schema validation, exact decimal parsing (`Fx::from_decimal`), `ContentSet` / `Config` overrides, greybox CSG blockout helpers, and 1-line `DrawList3d` + `SpatialWorld3d` emitters. Extend `DynSession` and `agent::Command` with additive optional 3D `capture` parameters plus `inspect_3d` and `spatial_check`, preserving byte-identical answers for all existing 2D commands.

**Tech Stack:** Safe Rust 2024 (`#![forbid(unsafe_code)]`), `fixed`, `game`, `content`, `render`, `agent`, `rmcp`, `serde`, `serde_json`, `schemars`.

**Spec:** `docs/superpowers/specs/2026-12-22-25d-3d-architecture-design.md`

## Global Constraints

- Prerequisites: Track 1 (including `D3-G` + `GATE_EPOCH` bump) and Track 2 merged to `develop`.
- New crate `crates/scene3d` starts without `autotests = false` / `[[test]]` in `Cargo.toml` (`protected.rs` `MANIFEST_KEYS` rule on new workspace members).
- `.scene3d.json` parses all numbers via `Fx::from_decimal` / integer strings, never through `f64`, and scenes remain fixed for the lifetime of a `Session` (overrides apply at `open` and `branch` only).
- Existing 2D `capture` calls (omitting `camera_3d` and `pass`) must produce the exact JSON structure and text description tested by `crates/app/tests/front_end_parity.rs`.
- Every step changes at most **300 lines** of non-test source. No em dashes or emojis.

## Review Focus

- `scene3d_json_rejects_cycles_duplicates_and_out_of_range_decimals` pinned in Task 2.
- `inspect_3d_distinguishes_occluded_object_from_offscreen_object` pinned in Task 5.
- `spatial_check_grounding_finds_elevated_support_and_flags_floating_or_sinking` pinned in Task 6.
- `capture_2d_response_stays_byte_compatible` pinned in Task 4.
- `agent_branch_with_scene3d_override_replays_and_seeks_cleanly` pinned in Task 7.

## File Structure

- Create: `crates/scene3d/Cargo.toml`, `crates/scene3d/src/lib.rs`, `crates/scene3d/src/graph.rs`, `crates/scene3d/src/format.rs`, `crates/scene3d/src/blockout.rs`, `crates/scene3d/src/emit.rs`
- Modify: `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs` (add `scene3d` / `d3` feature & re-export)
- Modify: `crates/agent/src/registry.rs`, `crates/agent/src/command.rs`, `crates/agent/src/parse.rs`
- Create: `crates/agent/src/spatial3d/mod.rs`, `crates/agent/src/spatial3d/sheet.rs`, `crates/agent/src/spatial3d/inspect.rs`, `crates/agent/src/spatial3d/check.rs`
- Modify: `crates/app/src/mcp.rs`, `crates/app/src/repl.rs`, `crates/app/src/registry.rs`

---

### Task 1: `crates/scene3d` Hierarchical 3D Scene Graph (`[S3-1]`)

**Files:**
- Create: `crates/scene3d/Cargo.toml`, `crates/scene3d/src/lib.rs`, `crates/scene3d/src/graph.rs`
- Test: `crates/scene3d/tests/graph.rs`

**Interfaces:**
- Consumes: `WorldPos3`, `Vec3Fx`, `QuatFx`, `Affine3`, `StateHasher`
- Produces:
  - `pub struct Node3dId(pub u32)`, `pub struct Transform3d { pub pos: Vec3Fx, pub rot: QuatFx, pub scale: Vec3Fx }` (`IDENTITY`)
  - `pub struct Scene3d` (`origin: WorldPos3`, deterministic `BTreeMap`/slot arena of `Node3d` with name lookup, `spawn`, `spawn_child`, `set_transform`, `reparent` refusing cycles, `despawn_subtree`, `world_affine(Node3dId) -> Option<Affine3>`, `world_pose(Node3dId) -> Option<(WorldPos3, QuatFx, Vec3Fx)>`, `hash_into(&self, &mut StateHasher)`)
- Gate flag: `--allow-new-member scene3d`

- [ ] **Step 1: Write failing test `crates/scene3d/tests/graph.rs`**

Assert parent-child TRS composition matches `Affine3::then`, `reparent` onto a descendant returns `Err(Scene3dError::Cycle)`, and `hash_into` is deterministic across equivalent construction sequences.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p scene3d`
Expected: FAIL (crate does not exist yet).

- [ ] **Step 3: Create `crates/scene3d` with `#![forbid(unsafe_code)]` and `[lints] workspace = true`**

Include dependencies `fixed`, `game`, `content`, `serde`, `serde_json`, `schemars`, `thiserror` (and dev-dependency `proptest`) in `Cargo.toml` upfront so later tasks in Track 3 need zero manifest edits.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 cargo test -p scene3d && cargo clippy -p scene3d --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/scene3d
git commit -m "[S3-1] Create float-free crates/scene3d hierarchical 3D scene graph"
```

---

### Task 2: `.scene3d.json` Format, Exact Decimal Parser, and Prefab Overrides (`[S3-2]`)

**Files:**
- Create: `crates/scene3d/src/format.rs`
- Modify: `crates/scene3d/src/lib.rs`
- Test: `crates/scene3d/tests/format.rs`

**Interfaces:**
- Consumes: `Fx::from_decimal`, `Angle::from_degrees_fx`, `QuatFx`, `ContentSet`, `Scene3d`
- Produces:
  - `pub struct Scene3dDoc` (`Serialize, Deserialize, JsonSchema`, `#[serde(deny_unknown_fields)]`) supporting nodes with `"name"`, `"parent"`, `"pos": [DecimalFx; 3]`, `"rot_deg": [DecimalFx; 3]` or `"quat_q30": [i32; 4]`, `"scale": [DecimalFx; 3]`, `"payload"` (`Primitive`, `Billboard`, `Model`, `Light`, `CameraBookmark`, `Landmark`, `PrefabRef`), `"material"`, and `"collider"` (`Static`, `Dynamic`, `Trigger`, `None`)
  - `Scene3d::from_doc(&Scene3dDoc, &ContentSet) -> Result<Scene3d, Scene3dError>` and `Scene3dDoc::from_json_str(&str) -> Result<Scene3dDoc, Scene3dError>`

- [ ] **Step 1: Write failing test `crates/scene3d/tests/format.rs`**

Include `scene3d_json_rejects_cycles_duplicates_and_out_of_range_decimals`, nested `PrefabRef` instantiation with local offset overrides, and `schemars::schema_for!(Scene3dDoc)` round-trip validation.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p scene3d --test format`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `format.rs` using `Fx::from_decimal` string/raw-number parsing (never `f64`)**

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 cargo test -p scene3d && cargo clippy -p scene3d --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/scene3d/src/format.rs crates/scene3d/src/lib.rs crates/scene3d/tests/format.rs
git commit -m "[S3-2] Add .scene3d.json schema, exact decimal loader, and prefab composition"
```

---

### Task 3: Greybox CSG Blockout Builders and `DrawList3d` / `SpatialWorld3d` Emission (`[S3-3]`)

**Files:**
- Create: `crates/scene3d/src/blockout.rs`, `crates/scene3d/src/emit.rs`
- Modify: `crates/scene3d/src/lib.rs`, `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs`
- Test: `crates/scene3d/tests/blockout_and_emit.rs`

**Interfaces:**
- Consumes: `Scene3d`, `DrawList3d`, `SpatialWorld3d`
- Produces:
  - `BlockoutBuilder` helpers (`room_shell`, `corridor`, `stair_run`, `ramp`, `pillar_row`, `doorway_wall` composed into clean convex/box nodes with matched visual and `SpatialShape3d` colliders)
  - `Scene3d::draw(&self, out: &mut DrawList3d)` (stable `DrawId` per `Node3dId`) and `Scene3d::describe_spatial(&self, out: &mut SpatialWorld3d)`
  - `linterna` Cargo feature `d3 = ["dep:scene3d"]` (default on, compiling cleanly when `--no-default-features` turns it off)
- Gate flags: `--allow-protected-edits crates/linterna/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/scene3d/tests/blockout_and_emit.rs`**

Assert a `BlockoutBuilder` room with a doorway, stair run, and props emits deterministic `DrawId`s into `DrawList3d` and matching `Static`/`Dynamic` `Aabb3` colliders and `Landmark3d`s into `SpatialWorld3d`.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p scene3d --test blockout_and_emit`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `blockout.rs`, `emit.rs`, and `linterna` `d3` feature re-export**

- [ ] **Step 4: Run tests and `--no-default-features` check**

Run: `CARGO_INCREMENTAL=0 cargo test -p scene3d -p linterna && cargo check -p linterna --no-default-features && cargo clippy -p scene3d -p linterna --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/scene3d crates/linterna/Cargo.toml crates/linterna/src/lib.rs
git commit -m "[S3-3] Add greybox blockout builders, spatial emission, and linterna d3 feature"
```

---

### Task 4: `DynSession` 3D Forwarding and `capture` Multi-View `sheet_4up` & AOV Passes (`[S3-4]`)

**Files:**
- Modify: `crates/agent/src/registry.rs`, `crates/agent/src/command.rs`, `crates/agent/src/engine.rs`
- Create: `crates/agent/src/spatial3d/mod.rs`, `crates/agent/src/spatial3d/sheet.rs`
- Modify: `crates/agent/src/lib.rs`
- Test: `crates/agent/tests/capture_3d_sheets_and_passes.rs`, `crates/agent/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Game::draw_3d`, `Game::spatial_3d`, `Capturer::{capture_pass_3d, capture_depth_3d, capture_ids_3d}`
- Produces:
  - `DynSession::{draw_3d(&self, &mut DrawList3d), spatial_3d(&self, &mut SpatialWorld3d)}`
  - Optional `#[serde(default)]` fields on `Command::Capture`: `camera_3d: Option<CaptureCamera3d>` (`Active`, `Bookmark(String)`, `LookAt { eye, target, fov_deg }`, `Orbit { target, yaw_deg, pitch_deg, distance }`, `FrameIds(Vec<u32>)`, `Sheet4Up`) and `pass: Option<CapturePassArg>` (`Color`, `Depth`, `Normal`, `Id`, `Wireframe`, `Colliders`, `Navmesh`)

- [ ] **Step 1: Write failing test `crates/agent/tests/capture_3d_sheets_and_passes.rs` and append `mod capture_3d_sheets_and_passes` to `crates/agent/tests/suite/main.rs`**

Include `capture_2d_response_stays_byte_compatible` (verifying 2D `pong` capture JSON keys match pre-3D output) and verify `camera_3d: "sheet_4up"` produces one 2x2 PNG whose four quadrants (`active`, `top_ortho`, `side_ortho`, `three_quarter`) render distinct camera projections, plus `pass: "depth" | "id" | "colliders"`.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent --test agent_tests -- capture_3d_sheets_and_passes::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `DynSession` 3D hooks, `CaptureCamera3d`, 2x2 sheet stitching, and AOV pass routing**

- [ ] **Step 4: Run `agent` and `app` parity tests**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent -p app && cargo clippy -p agent -p app --all-targets -- -D warnings`
Expected: PASS (`front_end_parity.rs` untouched and green!).

- [ ] **Step 5: Commit**

```bash
git add crates/agent crates/app
git commit -m "[S3-4] Add 3D multi-view sheet_4up, camera overrides, and AOV passes to agent capture"
```

---

### Task 5: `inspect_3d` Pixel Picking and Visibility/Occlusion Reports (`[S3-5]`)

**Files:**
- Create: `crates/agent/src/spatial3d/inspect.rs`
- Modify: `crates/agent/src/spatial3d/mod.rs`, `crates/agent/src/command.rs`, `crates/agent/src/engine.rs`
- Test: `crates/agent/tests/inspect_3d.rs`, `crates/agent/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Capturer::{capture_depth_3d, capture_ids_3d}`, `Camera3d`, `DrawList3d`
- Produces:
  - `Command::Inspect3d { session: String, size: Option<[u32; 2]>, camera_3d: Option<CaptureCamera3d>, #[serde(default)] pixels: Vec<[u32; 2]>, #[serde(default)] targets: Vec<u32> }`
  - `Response::Inspected3d { tick: u32, size: [u32; 2], picks: Vec<PixelPick3d>, visibility: Vec<TargetVisibility3d> }` (`PixelPick3d`: `pixel`, `hit: Option<{ draw_id, world_pos: [String; 3], depth: String, normal: [String; 3] }>`; `TargetVisibility3d`: `draw_id`, `screen_bounds: Option<[u32; 4]>`, `projected_pixels: u32`, `visible_pixels: u32`, `visible_fraction: String`, `blockers: Vec<{ draw_id: u32, occluded_pixels: u32 }>`)

- [ ] **Step 1: Write failing test `crates/agent/tests/inspect_3d.rs` and append `mod inspect_3d` to `crates/agent/tests/suite/main.rs`**

Include `inspect_3d_distinguishes_occluded_object_from_offscreen_object` and verify `picks` recovers the world-space hit point within `0.05` metres of a box face at `(0, 1, -6)`.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent --test agent_tests -- inspect_3d::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `inspect.rs` using `ObjectId` + `Depth` + solo/unoccluded target mask rasterization**

For requested `targets` (capped at 32 per call, matching Arcilla's sparse probe cap), evaluate projected screen coverage and compare against the full-scene `IdReadback` + `DepthReadback` to count `visible_pixels` and tally `blockers` where `scene_depth < target_depth`.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent && cargo clippy -p agent --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/agent
git commit -m "[S3-5] Add agent inspect_3d pixel picking and occlusion accounting"
```

---

### Task 6: `spatial_check` Automated Grounding, Intersection, and Framing Verification (`[S3-6]`)

**Files:**
- Create: `crates/agent/src/spatial3d/check.rs`
- Modify: `crates/agent/src/spatial3d/mod.rs`, `crates/agent/src/command.rs`, `crates/agent/src/engine.rs`
- Test: `crates/agent/tests/spatial_check.rs`, `crates/agent/tests/suite/main.rs`

**Interfaces:**
- Consumes: `SpatialWorld3d`, `DrawList3d`, `Camera3d`, `Frustum3`, `Aabb3`
- Produces:
  - `Command::SpatialCheck { session: String, #[serde(default)] checks: Vec<SpatialRule3d> }` (default when empty: run standard `Grounding`, `Intersections`, and `Framing` checks on all dynamic/prop bodies)
  - `SpatialRule3d` variants: `Grounding { ids: Option<Vec<u32>>, max_gap: Option<String>, max_penetration: Option<String> }`, `Intersections { max_penetration: Option<String> }`, `Framing { ids: Vec<u32>, min_visible_fraction: Option<String> }`, `Reachability { from_landmark: String, to_landmark: String }` (returns clean `unsupported_no_navmesh` when `SpatialWorld3d::nav_tris` is empty, ready for Track 7)
  - `Response::SpatialChecked { tick: u32, ok: bool, findings: Vec<SpatialFinding3d> }` (each finding carries `rule`, `ids`, `measure`, `witness_pos: [String; 3]`, and plain explanation)

- [ ] **Step 1: Write failing test `crates/agent/tests/spatial_check.rs` and append `mod spatial_check` to `crates/agent/tests/suite/main.rs`**

Include `spatial_check_grounding_finds_elevated_support_and_flags_floating_or_sinking` (crate resting on a table at `y = 1.2` passes; crate floating at `y = 1.8` fails with `gap = "0.6"`; two overlapping crates fail `Intersections` with exact overlap witness coordinates).

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent --test agent_tests -- spatial_check::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `check.rs` in pure fixed-point `Fx` / `Aabb3` math**

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent && cargo clippy -p agent --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/agent
git commit -m "[S3-6] Add agent spatial_check grounding, intersection, and framing verifier"
```

---

### Task 7: MCP Tool Wiring, `Arena3d` `.scene3d.json` Integration, and End-to-End Parity (`[S3-7]`)

**Files:**
- Modify: `crates/app/src/mcp.rs`, `crates/app/src/registry.rs`, `crates/samples/src/arena_3d.rs`, `docs/AGENT-INTERFACE.md`
- Test: `crates/app/tests/agent_3d_mcp_parity.rs`, `crates/app/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Command::{Capture, Inspect3d, SpatialCheck}`, `Scene3dDoc`, `Arena3d`
- Produces:
  - MCP tool exposure for `inspect_3d`, `spatial_check`, and 3D `capture` options in `linterna mcp`
  - `Arena3d` level backed by `Scene3dDoc` embedded in `Arena3d::Config` (so `sets` overrides and `branch` tune level nodes with zero Rust recompilation!) and registered under `--previews`

- [ ] **Step 1: Write failing test `crates/app/tests/agent_3d_mcp_parity.rs` and append `mod agent_3d_mcp_parity` to `crates/app/tests/suite/main.rs`**

Include `agent_branch_with_scene3d_override_replays_and_seeks_cleanly` and verify `inspect_3d`, `spatial_check`, and `capture` (`sheet_4up`) return identical structured responses through MCP, REPL, and Rust `agent::Engine`.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p app --test app_tests -- agent_3d_mcp_parity::`
Expected: FAIL.

- [ ] **Step 3: Wire MCP schemas, register `arena_3d` and `tactics_25d` previews, and document commands in `docs/AGENT-INTERFACE.md`**

- [ ] **Step 4: Run full Track 3 verification**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p scene3d -p agent -p app -p samples && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check`
Expected: All tests PASS, including `front_end_parity.rs`.

- [ ] **Step 5: Commit**

```bash
git add crates/app crates/samples docs/AGENT-INTERFACE.md
git commit -m "[S3-7] Expose 3D inspection and spatial_check over MCP and REPL with parity tests"
```
