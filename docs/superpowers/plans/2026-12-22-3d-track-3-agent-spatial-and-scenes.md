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
  - `pub struct Scene3dDoc` (`Serialize, Deserialize, JsonSchema`, `#[serde(deny_unknown_fields)]`) whose `"nodes"` is a map keyed by node name (a non-empty name without `/` or `~`, so `/nodes/<name>/pos/1` is always a valid RFC 6901 pointer), each node having `"parent"` (a node name), `"pos": [DecimalFx; 3]`, `"rot_deg": [DecimalFx; 3]` or `"quat_q30": [i32; 4]`, `"scale": [DecimalFx; 3]`, `"payload"` (`Primitive`, `Billboard`, `Model`, `Light`, `CameraBookmark`, `Landmark`, `PrefabRef`), `"material"`, and `"collider"` (`Static`, `Dynamic`, `Trigger`, `None`)
  - `Scene3d::from_doc(&Scene3dDoc, &ContentSet) -> Result<Scene3d, Scene3dError>` and `Scene3dDoc::from_json_str(&str) -> Result<Scene3dDoc, Scene3dError>`

- [ ] **Step 1: Write failing test `crates/scene3d/tests/format.rs`**

Include `scene3d_json_rejects_cycles_duplicates_and_out_of_range_decimals` (a repeated key in `"nodes"` is refused by a map visitor, because `serde_json` would otherwise keep the last one silently), a node name containing `/` refused, `apply_overrides` moving a node through `/nodes/crate_a/pos/1`, nested `PrefabRef` instantiation with local offset overrides, and `schemars::schema_for!(Scene3dDoc)` round-trip validation.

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
  - `Scene3d::draw(&self, out: &mut DrawList3d)` (stable `u32` draw ID per `Node3dId`) and `Scene3d::describe_spatial(&self, out: &mut SpatialWorld3d)`
  - `linterna` Cargo feature `d3 = ["runtime?/d3", "dep:scene3d"]` (still not in `default`, so a 2D game never compiles it; Track 2's `d3_is_opt_in` test keeps checking that)
- Gate flags: `--allow-protected-edits crates/linterna/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/scene3d/tests/blockout_and_emit.rs`**

Assert a `BlockoutBuilder` room with a doorway, stair run, and props emits deterministic `u32` draw IDs into `DrawList3d` and matching `Static`/`Dynamic` `Aabb3` colliders and `Landmark3d`s into `SpatialWorld3d`.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p scene3d --test blockout_and_emit`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `blockout.rs`, `emit.rs`, and `linterna` `d3` feature re-export**

- [ ] **Step 4: Run tests and `--no-default-features` check**

Run: `CARGO_INCREMENTAL=0 cargo test -p scene3d -p linterna --features d3 && cargo check -p linterna --no-default-features && cargo clippy -p scene3d -p linterna --features d3 --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/scene3d crates/linterna/Cargo.toml crates/linterna/src/lib.rs
git commit -m "[S3-3] Add greybox blockout builders, spatial emission, and linterna d3 feature"
```

---

### Task 4: `DynSession` 3D Forwarding and `capture` Multi-View `sheet_4up` & AOV Passes (`[S3-4]`)

**Files:**
- Modify: `crates/agent/src/registry.rs`, `crates/agent/src/command.rs`, `crates/agent/src/parse.rs`, `crates/agent/src/engine.rs`, `crates/agent/Cargo.toml` (`render` with `features = ["d3"]`), `crates/app/src/mcp.rs`, `docs/AGENT-INTERFACE.md`
- Create: `crates/agent/src/spatial3d/mod.rs`, `crates/agent/src/spatial3d/sheet.rs`
- Modify: `crates/agent/src/lib.rs`
- Test: `crates/agent/tests/capture_3d_sheets_and_passes.rs`, `crates/agent/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Game::draw_3d`, `Game::spatial_3d`, `Capturer::{capture_pass_3d, capture_depth_3d, capture_ids_3d}`
- Produces:
  - `DynSession::{draw_3d(&self, &mut DrawList3d), spatial_3d(&self, &mut SpatialWorld3d)}`
  - `Command::Capture` keeps its exact three fields, because seven frozen test files build it with full struct literals. A new `#[serde(skip)] Command::Capture3d { session, dir, size, camera_3d, pass }` is made by `parse_command` when a `capture` line has `camera_3d` or `pass`, as `SaveCompact` is for `save` with `compact`; a line with neither (or both `null`) still parses to `Command::Capture`. `Capture3d` answers with `Response::Captured`. `mcp.rs` adds the two properties to the `capture` tool's input schema by hand, as it does for `compact`
  - The two keys: `camera_3d: Option<CaptureCamera3d>` (`Active`, `Bookmark(String)`, `LookAt { eye, target, fov_deg }`, `Orbit { target, yaw_deg, pitch_deg, distance }`, `FrameIds(Vec<u32>)`, `Sheet4Up`) and `pass: Option<CapturePassArg>` (`Color`, `Depth`, `Normal`, `Id`, `Wireframe`, `Colliders`, `Navmesh`)
- Gate flag: `--allow-protected-edits crates/agent/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/agent/tests/capture_3d_sheets_and_passes.rs` and append `mod capture_3d_sheets_and_passes` to `crates/agent/tests/suite/main.rs`**

Include `capture_2d_response_stays_byte_compatible` (verifying 2D `pong` capture JSON keys match pre-3D output, and that a `capture` line without the new keys still parses to `Command::Capture`) and verify `camera_3d: "sheet_4up"` produces one 2x2 PNG whose four quadrants (`active`, `top_ortho`, `side_ortho`, `three_quarter`) render distinct camera projections, plus `pass: "depth" | "id" | "colliders"`.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent --test agent_tests -- capture_3d_sheets_and_passes::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `DynSession` 3D hooks, `CaptureCamera3d`, 2x2 sheet stitching, and AOV pass routing**

- [ ] **Step 4: Run `agent` and `app` parity tests**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent -p app && cargo clippy -p agent -p app --all-targets -- -D warnings`
Expected: PASS (`front_end_parity.rs` and every test that builds `Command::Capture` untouched and green).

- [ ] **Step 5: Commit**

```bash
git add crates/agent crates/app docs/AGENT-INTERFACE.md
git commit -m "[S3-4] Add 3D multi-view sheet_4up, camera overrides, and AOV passes to agent capture"
```

---

### Task 5: `inspect_3d` Command, MCP Tool, and Visibility/Occlusion Reports (`[S3-5]`)

**Files:**
- Create: `crates/agent/src/spatial3d/inspect.rs`
- Modify: `crates/agent/src/spatial3d/mod.rs`, `crates/agent/src/command.rs`, `crates/agent/src/parse.rs`, `crates/agent/src/engine.rs`, `crates/app/src/mcp.rs`, `docs/AGENT-INTERFACE.md`
- Modify (protected): `crates/agent/tests/ui_command_count.rs`, `crates/agent/tests/branch_command.rs`, `crates/app/tests/mcp_ui_tool.rs`
- Test: `crates/agent/tests/inspect_3d.rs`, `crates/agent/tests/suite/main.rs`, `crates/app/tests/mcp_inspect_3d_tool.rs`, `crates/app/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Capturer::{capture_depth_3d, capture_ids_3d}`, `Camera3d`, `DrawList3d`
- Produces:
  - `Command::Inspect3d { session: String, size: Option<[u32; 2]>, camera_3d: Option<CaptureCamera3d>, #[serde(default)] pixels: Vec<[u32; 2]>, #[serde(default)] targets: Vec<u32> }`
  - `Response::Inspected3d { tick: u32, has_3d: bool, size: [u32; 2], picks: Vec<PixelPick3d>, visibility: Vec<TargetVisibility3d> }` (when called on a pure-2D session with no active 3D camera, returns `Ok(Response::Inspected3d { has_3d: false, picks: [hit: None, ..], visibility: [] })`, never an error, so the `docs/AGENT-INTERFACE.md` example runs cleanly against 2D `pong` session `s1` in `front_end_parity.rs` without `--previews`)
  - Simultaneous `COMMAND_NAMES`, `mcp::TOOLS`, and `docs/AGENT-INTERFACE.md` update (following `[RB-4]` `48570f8d`, advancing protocol schema counts `18/15 -> 19/16` and MCP tool count `18 -> 19`)
- Gate flags: `--allow-protected-edits crates/agent/tests/ui_command_count.rs --allow-protected-edits crates/agent/tests/branch_command.rs --allow-protected-edits crates/app/tests/mcp_ui_tool.rs`

- [ ] **Step 1: Write failing tests `crates/agent/tests/inspect_3d.rs` and `crates/app/tests/mcp_inspect_3d_tool.rs` (plus `suite/main.rs` entries)**

```rust
#[test]
fn inspect_3d_distinguishes_occluded_object_from_offscreen_object() {
    let report = run_inspect_3d_wall_occlusion_fixture();
    let behind_wall = report.visibility.iter().find(|v| v.draw_id == 10).unwrap();
    let offscreen = report.visibility.iter().find(|v| v.draw_id == 20).unwrap();
    assert!(behind_wall.projected_pixels > 0 && behind_wall.visible_pixels == 0);
    assert_eq!(behind_wall.blockers[0].draw_id, 1);
    assert_eq!(offscreen.projected_pixels, 0);
    assert!(offscreen.blockers.is_empty());
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent --test agent_tests -- inspect_3d::`, expect FAIL**
- [ ] **Step 3: Implement `inspect.rs`, register `"inspect_3d"` in `parse.rs` and `app/src/mcp.rs`, add `docs/AGENT-INTERFACE.md` example on `s1`, bump `18/15 -> 19/16` in `ui_command_count.rs` and `branch_command.rs`, and bump `18 -> 19` in `mcp_ui_tool.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent -p app && cargo clippy -p agent -p app --all-targets -- -D warnings`, expect PASS (`front_end_parity.rs` and `mcp.rs` green)**
- [ ] **Step 5: Commit `[S3-5] Add inspect_3d agent command and MCP tool with occlusion reports`**

---

### Task 6: `spatial_check` Command, MCP Tool, and Grounding/Intersection/Framing Verifier (`[S3-6]`)

**Files:**
- Create: `crates/agent/src/spatial3d/check.rs`
- Modify: `crates/agent/src/spatial3d/mod.rs`, `crates/agent/src/command.rs`, `crates/agent/src/parse.rs`, `crates/agent/src/engine.rs`, `crates/app/src/mcp.rs`, `crates/app/src/repl.rs`, `docs/AGENT-INTERFACE.md`
- Modify (protected): `crates/agent/tests/ui_command_count.rs`, `crates/agent/tests/branch_command.rs`, `crates/app/tests/mcp_ui_tool.rs`
- Test: `crates/agent/tests/spatial_check.rs`, `crates/agent/tests/suite/main.rs`, `crates/app/tests/mcp_spatial_check_tool.rs`, `crates/app/tests/suite/main.rs`

**Interfaces:**
- Consumes: `SpatialWorld3d`, `DrawList3d`, `Camera3d`, `Frustum3`, `Aabb3`
- Produces:
  - `Command::SpatialCheck { session: String, #[serde(default)] checks: Vec<SpatialRule3d> }`
  - `Response::SpatialChecked { tick: u32, has_3d: bool, ok: bool, findings: Vec<SpatialFinding3d> }` (returns `has_3d: false, ok: true, findings: []` on pure-2D sessions so `docs/AGENT-INTERFACE.md`'s example on `s1` passes `front_end_parity.rs` across MCP, REPL, and library; like `verify`, `spatial_check` keeps its own `ok` field in REPL JSON answers so a failing check answers `{"ok": false, "response": "spatial_checked", ...}` with no `"error"`, documented in `crates/app/src/repl.rs` and `docs/AGENT-INTERFACE.md`)
  - Simultaneous `COMMAND_NAMES`, `mcp::TOOLS`, and `docs/AGENT-INTERFACE.md` update (advancing protocol schema counts `19/16 -> 20/17` and MCP tool count `19 -> 20`)
- Gate flags: `--allow-protected-edits crates/agent/tests/ui_command_count.rs --allow-protected-edits crates/agent/tests/branch_command.rs --allow-protected-edits crates/app/tests/mcp_ui_tool.rs`

- [ ] **Step 1: Write failing tests `crates/agent/tests/spatial_check.rs` and `crates/app/tests/mcp_spatial_check_tool.rs` (plus `suite/main.rs` entries)**

```rust
#[test]
fn spatial_check_grounding_finds_elevated_support_and_flags_floating_or_sinking() {
    let checked = run_spatial_check_table_and_floating_crates_fixture();
    assert!(!checked.ok);
    assert!(checked.findings.iter().any(|f| f.ids == vec![2] && f.measure == "0.6000"));
    assert!(!checked.findings.iter().any(|f| f.ids == vec![1])); // crate 1 resting on y=1.2 table passes
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent --test agent_tests -- spatial_check::`, expect FAIL**
- [ ] **Step 3: Implement `check.rs`, register `"spatial_check"` in `parse.rs` and `app/src/mcp.rs`, update `repl.rs` and `docs/AGENT-INTERFACE.md` (`verify` and `spatial_check` both retain their own `ok` field), bump `19/16 -> 20/17` in `ui_command_count.rs` and `branch_command.rs`, and bump `19 -> 20` in `mcp_ui_tool.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p agent -p app && cargo clippy -p agent -p app --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[S3-6] Add spatial_check agent command and MCP tool`**

---

### Task 7: `Arena3d` `.scene3d.json` Integration and Preview Catalog Registration (`[S3-7]`)

**Files:**
- Modify: `crates/samples/src/arena_3d.rs`, `crates/app/src/registry.rs`
- Test: `crates/app/tests/agent_3d_preview_branch.rs`, `crates/app/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Scene3dDoc`, `Arena3d`, `Tactics25d`
- Produces:
  - `Arena3d::Config { scene: Scene3dDoc, .. }` (through `samples`' `d3` feature from `[R3-12]`, which already turns on `linterna/d3`) so RFC 6901 `sets` overrides at `open` and `branch` tune 3D level layouts without recompiling Rust
  - Named scene nodes that later tracks rely on and must keep: landmarks `player_spawn` and `exit` in two rooms joined by one doorway, and `door_blocker`, a `Static` portcullis raised clear of that doorway at `pos` `[_, "6", _]` (at `y = "0.5"` it closes the doorway). `Arena3d::State` keeps `door_blocker: WorldPos3` (`game::serde_pos3`), set from the scene at `init` and hashed
  - `arena_3d` and `tactics_25d` registered under `--previews` in `crates/app/src/registry.rs` inside `#[cfg(feature = "fixtures")]` (preserving `cargo check -p app --no-default-features`)

- [ ] **Step 1: Write failing test `crates/app/tests/agent_3d_preview_branch.rs` and append `mod agent_3d_preview_branch` to `crates/app/tests/suite/main.rs`**

```rust
use agent::{Engine, NoProgress, parse_command};
use serde_json::{Value, json};

fn run(e: &mut Engine, line: Value) -> Value {
    let answer = e.execute(parse_command(&line.to_string()).unwrap(), &NoProgress).unwrap();
    serde_json::to_value(answer).unwrap()
}

#[test]
fn agent_branch_with_scene3d_override_replays_and_seeks_cleanly() {
    let mut e = Engine::new(app::registry::agent_registry_with_previews());
    let source = run(&mut e, json!({"command": "open", "game": "arena_3d", "seed": 1}))["session"].clone();
    run(&mut e, json!({"command": "step", "session": source, "ticks": 60}));
    let source_hash = run(&mut e, json!({"command": "hash", "session": source}))["hash"].clone();

    let branched = run(&mut e, json!({
        "command": "branch", "session": source, "until": 60, "keep": true,
        "sets": ["/scene/nodes/door_blocker/pos/1=\"0.5\""]
    }));
    let branch = branched["session"].clone();
    assert!(branch.is_string(), "keep: true leaves a session: {branched}");

    // The override reached the branch's state, and only the branch's.
    let mut blocker_y = |session: &Value| {
        run(&mut e, json!({"command": "state", "session": session, "pointer": "/door_blocker/local/1"}))["value"].clone()
    };
    assert_eq!(blocker_y(&branch), json!(1 << 15)); // 0.5 in Q16.16
    assert_eq!(blocker_y(&source), json!(6 << 16));

    let h60 = run(&mut e, json!({"command": "hash", "session": branch}));
    assert_eq!((&h60["tick"], &h60["hash"]), (&json!(60), &branched["branch_hash"]));
    assert_ne!(h60["hash"], source_hash);
    run(&mut e, json!({"command": "seek", "session": branch, "tick": 10}));
    let again = run(&mut e, json!({"command": "seek", "session": branch, "tick": 60}));
    assert_eq!(again["hash"], h60["hash"]);
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p app --test app_tests -- agent_3d_preview_branch::`, expect FAIL**
- [ ] **Step 3: Embed `Scene3dDoc` in `Arena3d::Config`, and register `#[cfg(feature = "fixtures")]` previews in `app/src/registry.rs`**
- [ ] **Step 4: Run full Track 3 verification**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p scene3d -p agent -p app -p samples --features d3 && cargo check -p app --no-default-features && cargo check -p samples --no-default-features --lib --bins && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check`
Expected: All tests PASS, including `front_end_parity.rs` and `--no-default-features` checks.

- [ ] **Step 5: Commit `[S3-7] Back Arena3d with Scene3dDoc and register 2.5D/3D agent previews`**
