# 3D Track 2: 2.5D and 3D Renderer Core Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver a portable, depth-buffered 2.5D and 3D rendering pipeline over `wgpu` (including WebGL2 and headless lavapipe) integrated into `Game`, with 3D cameras, camera-relative interpolation, greybox primitives, 2.5D billboards and extruded tilemaps, directional shadows, AgX tonemapping, 2D HUD overlays, diagnostic AOV readbacks, and playable 2.5D and 3D samples.

**Architecture:** `crates/game` gains a GPU-free `d3` module (`DrawList3d`, `Camera3d`, `DrawItem3d`, `Material3d`, `Environment3d`, `PointerMode3d`, `LookTracker`, `SpatialWorld3d`) and additive default methods on `Game` (`view`, `draw`, `draw_3d`, `pointer_3d`, `spatial_3d`, `ghost_3d`) with zero edits to `Inputs` or frozen test files. `crates/port` reports `Features::d3` and `shadow_maps_3d`. `crates/render_core` builds camera-relative interpolated `Frame3d` batches, and `crates/render` executes shadow, opaque/alpha-mask (`Depth24Plus`), sky, sorted-transparent, AgX tonemap, and 2D `Space::Screen` HUD passes plus `Depth`/`Normal`/`ObjectId` diagnostic captures.

**Tech Stack:** Safe Rust 2024, `wgpu` 30, `naga` 30 (GLSL ES 3.00 portable WGSL), `bytemuck`, `fixed` (Track 1).

**Spec:** `docs/superpowers/specs/2026-12-22-25d-3d-architecture-design.md`

## Global Constraints

- Prerequisite: Track 1 (`2026-12-22-3d-track-1-fixed-math.md`, `D3-1` to `D3-7`) merged to `develop`.
- Every step changes at most **300 lines** of non-test Rust/WGSL engine source (600 lines in `samples`), with zero edits to existing frozen `.rs` test files.
- Every new WGSL shader in `crates/render` must pass `render::shader::portable_violations` (`naga` translation to WebGL2 GLSL ES 3.00, `<= 8` inter-stage `@location`s, `<= 4` bind groups, uniform buffers only, shift-mask byte unpacking).
- **The `d3` feature:** 3D code in `render_core` (`frame3d`, `mesh3d_gen`), `render` (`d3`, its shaders and `Capturer` 3D methods) and `runtime` (3D presentation) is behind a non-default `d3` feature in each crate, added in `[R3-3]`, `[R3-5a]` and `[R3-11a]`, and forwarded by `linterna` (`[R3-11b]`) and `samples` (`[R3-12]`). The types in `game::d3` and the `GameFrame` list fields are always compiled. A test file that uses gated code starts with `#![cfg(feature = "d3")]`; the gate runs each crate with its extra features on, so these tests always run there.
- When `DrawList3d` is empty, `GameFrame` takes the exact existing 2D path with zero depth-texture allocations and byte-identical 2D golden PNGs.
- All crates with non-empty `default` features (`linterna`, `runtime`, `samples`) must continue passing `cargo check -p <name> --no-default-features`.
- No em dashes or emojis anywhere.

## Review Focus

- `Camera3d::view_plane_ray` on ultrawide (21:9), standard (16:9), and portrait (9:19.5) viewports: clicking an off-center 3D box at `(4, 0, -10)` must produce the exact same world hit when the host supplies aspect-scaled `(x_over_half_h, y_over_half_h)` in `MouseInput.pos`; pinned in Task 2 (`view_plane_ray_hits_same_world_point_across_aspect_ratios`).
- `LookTracker` first-sample baseline snap, right-handed yaw sign, and `Shell` pause transitions: first seen `MouseInput.pos` sample must snap the baseline without jumping, moving mouse right (`+dx`) must yield negative `+Y` yaw delta (turning `-Z` toward `+X`), and pausing/unpausing `Shell` must preserve the runner's monotonic look accumulator without camera jumps; pinned in Task 2 (`look_tracker_snaps_first_sample_and_turns_right_handed`) and Task 13.
- Camera-relative precision at `chunk = [50_000, 0, -50_000]` (~51,200 km from origin): two boxes 0.5 metres apart near `camera.eye` must interpolate in `Frame3d` with sub-millimetre `f32` precision instead of collapsing to 0 due to `f32` precision loss; pinned in Task 4 (`frame3d_camera_relative_positions_stay_submillimetre_far_from_origin`).
- 2.5D cutout billboard intersecting a 3D floor and casting/receiving 3D directional shadows: transparent corner texels of an `AlphaMode3d::Mask` sprite must discard before writing `Depth24Plus` so no invisible rectangular depth halo clips geometry behind the character; pinned in Task 10 (`cutout_billboard_discards_transparent_texels_in_depth_and_shadow`).
- Pure 2D game rendering regression check: rendering an empty `DrawList3d` alongside 2D sprites, lights, and `Space::Screen` UI must produce the exact byte-for-byte RGBA output of the pre-3D `Capturer`; pinned in Task 12 (`empty_3d_list_keeps_2d_capture_byte_identical`).

## File Structure

- Create: `crates/game/src/serde_3d.rs`, `crates/game/src/d3/mod.rs`, `crates/game/src/d3/camera.rs`, `crates/game/src/d3/draw.rs`, `crates/game/src/d3/pointer.rs`, `crates/game/src/d3/spatial.rs`
- Modify: `crates/game/src/lib.rs`, `crates/game/src/shell.rs`
- Modify: `crates/port/src/lib.rs`
- Create: `crates/render_core/src/frame3d.rs`, `crates/render_core/src/mesh3d_gen.rs`
- Modify: `crates/render_core/src/game_frame.rs`, `crates/render_core/src/lib.rs`
- Create: `crates/render/src/d3/mod.rs`, `crates/render/src/d3/pipelines.rs`, `crates/render/src/d3/shaders.wgsl`, `crates/render/src/d3/shadow.wgsl`, `crates/render/src/d3/billboard.wgsl`, `crates/render/src/d3/tonemap.wgsl`, `crates/render/src/d3/terrain.rs`, `crates/render/src/d3/aov.rs`
- Modify: `crates/render/src/compose.rs`, `crates/render/src/capture.rs`, `crates/render/src/lib.rs`
- Modify: `crates/runtime/src/input/mod.rs`, `crates/runtime/src/input/desktop/mod.rs`, `crates/runtime/src/input/desktop/window.rs`, `crates/runtime/src/input/state.rs`, `crates/runtime/src/rewind.rs`, `crates/runtime/src/game_runner.rs`, `crates/runtime/src/plans.rs`, `crates/runtime/src/screenshot.rs`, `crates/runtime/src/clip.rs`
- Modify: `crates/web/src/player.rs`, `crates/linterna/src/lib.rs`, `crates/app/src/online_window.rs`, `crates/web/src/online/play.rs`
- Modify (protected, for the `d3` feature): `crates/{render_core,render,runtime,linterna,samples,app}/Cargo.toml`
- Create: `crates/samples/src/tactics_25d.rs`, `crates/samples/src/arena_3d.rs`, `crates/samples/src/bin/tactics_25d.rs`, `crates/samples/src/bin/arena_3d.rs`

---

### Task 0: Serde and Schema Helpers for the 3D Fixed-Point Types (`[R3-0]`)

`Game::State` must be `Serialize`, and `fixed` has no dependencies, so the 3D types get helper modules in `game`, as `WorldPos` has in `game::serde_pos`. Every later 3D state type (`Character3dState`, `AnimState3d`, `FixedPhysics3d` checkpoints, `EventPosition3d`) uses them.

**Files:**
- Create: `crates/game/src/serde_3d.rs`
- Modify: `crates/game/src/lib.rs`
- Test: `crates/game/tests/serde_3d.rs`, `crates/game/tests/suite/main.rs`

**Interfaces:**
- Consumes: `WorldPos3`, `Vec3Fx`, `QuatFx::{components_q30, from_q30_exact}`
- Produces: `game::{serde_pos3, serde_vec3, serde_quat}` for `#[serde(with = "...")]`, with `WorldPos3Schema`, `Vec3FxSchema` and `QuatFxSchema` for `#[schemars(with = "...")]`. Positions are `{ "chunk": [x, y, z], "local": [x, y, z] }` with raw `i32` locals and rebase on load; vectors are `[x, y, z]` raw `i32`; quaternions are `[x, y, z, w]` raw Q2.30, and loading one that is not a canonical unit quaternion is an error

- [ ] **Step 1: Write failing test `crates/game/tests/serde_3d.rs` and append `mod serde_3d` to `crates/game/tests/suite/main.rs`**

```rust
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Body {
    #[serde(with = "game::serde_pos3")]
    pos: WorldPos3,
    #[serde(with = "game::serde_vec3")]
    vel: Vec3Fx,
    #[serde(with = "game::serde_quat")]
    rot: QuatFx,
}

#[test]
fn positions_vectors_and_quaternions_round_trip_exactly() {
    let body = Body {
        pos: WorldPos3 { chunk: [-3, 0, 7], local: [Fx::ONE, Fx::ZERO, Fx(5)] },
        vel: Vec3Fx::new(Fx(-1), Fx(i32::MAX), Fx(i32::MIN)),
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(37)),
    };
    let text = serde_json::to_string(&body).unwrap();
    assert_eq!(serde_json::from_str::<Body>(&text).unwrap(), body);
    let mut bad = serde_json::to_value(&body).unwrap();
    bad["rot"] = serde_json::json!([0, 0, 0, 0]);
    assert!(serde_json::from_value::<Body>(bad).is_err());
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p game --test game_tests -- serde_3d::`, expect FAIL to compile**
- [ ] **Step 3: Implement `serde_3d.rs` after the pattern of `serde_pos.rs` (`<= 120` lines)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p game && cargo clippy -p game --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[R3-0] Add serde helpers for WorldPos3, Vec3Fx and QuatFx`**

---

### Task 1: `game::d3` Cameras, `ModelPack`, Draw List, and `Game` Defaults (`[R3-1]`)

**Files:**
- Create: `crates/game/src/d3/mod.rs`, `crates/game/src/d3/camera.rs`, `crates/game/src/d3/draw.rs`
- Modify: `crates/game/src/lib.rs`
- Test: `crates/game/tests/draw_3d_api.rs`, `crates/game/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Fx`, `Angle`, `Vec2Fx`, `Vec3Fx`, `WorldPos3`, `QuatFx`, `Color`, `Rgba`, `SpriteId`, `Viewport`, `progress::DrawCtx`
- Produces:
  - `pub enum Projection3d { Perspective { fov_y: Angle, near: Fx, far: Fx }, Orthographic { half_height: Fx, near: Fx, far: Fx } }`
  - `pub struct Camera3d { pub eye: WorldPos3, pub orientation: QuatFx, pub projection: Projection3d, pub viewport: Viewport }` with `Camera3d::look_at(eye: WorldPos3, target: WorldPos3, up: Vec3Fx, projection: Projection3d) -> Camera3d`
  - `pub struct ModelPack { pub blobs: &'static [&'static [u8]] }`, `#[derive(Clone, Copy)] pub struct Mesh3dId { pub pack: &'static ModelPack, pub index: u16 }` with hand-written `PartialEq` (`std::ptr::eq(self.pack, other.pack) && self.index == other.index`), `Eq`, `Hash` (pack address and index) and `Debug` (index only), as `SpriteId` does, so pairing items each frame never reads the packed model bytes
  - `pub struct Pose3d { pub pos: WorldPos3, pub rot: QuatFx }`, `Primitive3d`, `AlphaMode3d`, `Shading3d`, `Material3d`, `BillboardMode`, `Light3dKind`, `Sky3d`, `Fog3d`, `Tonemap3d`, `Environment3d`
  - `pub enum DrawItem3d { Primitive { .. }, Mesh { pose, scale, mesh: Mesh3dId, submesh: Option<u16>, material_override, cast_shadows }, SkinnedMesh { pose, scale, mesh: Mesh3dId, group_mask: u64, skin_pose: SkinPoseId, morph_weights: MorphWeightsId, material_override, cast_shadows }, Billboard { .. }, TileExtrusion { .. }, HeightField { .. }, Light { .. } }`
  - `pub struct DrawList3d` (`pub const EMPTY: DrawList3d`, `new`, `clear`, `is_empty`, `set_camera(Camera3d)`, `add_camera(Camera3d)` up to 4 viewports, `cameras(&self) -> &[Camera3d]`, `set_environment(Environment3d)`, `push(&mut self, id: u32, item: DrawItem3d)` storing `(id, false, item)`, `push_snapped(&mut self, id: u32, item: DrawItem3d)` storing `(id, true, item)`, `push_skin_pose(&mut self, &[Affine3]) -> SkinPoseId`, `push_morph_weights(&mut self, &[(u16, Fx)]) -> MorphWeightsId`, `skin_pose(&self, SkinPoseId) -> &[Affine3]`, `morph_weights(&self, MorphWeightsId) -> &[(u16, Fx)]`, `items(&self) -> &[(u32, bool, DrawItem3d)]`)
  - Default bodies on `Game::{view, draw, draw_3d, draw_3d_with, ghost_3d}`

- [ ] **Step 1: Write failing test `crates/game/tests/draw_3d_api.rs` and append `mod draw_3d_api` to `crates/game/tests/suite/main.rs`**

```rust
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{DrawItem3d, DrawList3d, Material3d, Mesh3dId, ModelPack, Pose3d, Primitive3d};
use game::session::Session;
use game::{Color, ConfigError, Game, Inputs, StateHasher, TickCtx};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Cube {
    #[serde(with = "game::serde_pos3")]
    pos: WorldPos3,
}

struct CubeGame;
impl Game for CubeGame {
    type Config = ();
    type State = Cube;
    const NAME: &'static str = "cube_3d";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<Cube, ConfigError> { Ok(Cube { pos: WorldPos3::ORIGIN }) }
    fn tick(s: &mut Cube, _: &Inputs, _: &mut TickCtx) { s.pos = s.pos.offset(Vec3Fx::NEG_Z); }
    fn hash(s: &Cube, h: &mut StateHasher) {
        for c in s.pos.chunk { h.write_i32(c); }
        for l in s.pos.local { h.write_fx(l); }
    }
    fn draw_3d(s: &Cube, out: &mut DrawList3d) {
        out.push(1, DrawItem3d::Primitive {
            pose: Pose3d { pos: s.pos, rot: QuatFx::IDENTITY },
            scale: Vec3Fx::ONE,
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::White),
            cast_shadows: true,
        });
    }
}

#[test]
fn pure_3d_game_needs_no_2d_boilerplate_and_defaults_non_plastic_roughness() {
    let mut session = Session::<CubeGame>::new((), 1, 60).unwrap();
    session.step(&Inputs::default());
    let mut list = DrawList3d::new();
    CubeGame::draw_3d(session.state(), &mut list);
    assert_eq!(list.items().len(), 1);
    assert_eq!(Material3d::pbr(Color::White).roughness, 180);
    // Equality is by pack address: equal bytes in another pack are another mesh.
    static A: ModelPack = ModelPack { blobs: &[&[1, 2, 3]] };
    static B: ModelPack = ModelPack { blobs: &[&[1, 2, 3]] };
    assert_eq!(Mesh3dId { pack: &A, index: 0 }, Mesh3dId { pack: &A, index: 0 });
    assert_ne!(Mesh3dId { pack: &A, index: 0 }, Mesh3dId { pack: &B, index: 0 });
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p game --test game_tests -- draw_3d_api::`
Expected: FAIL to compile (`game::d3` and `Game::draw_3d` missing).

- [ ] **Step 3: Implement `crates/game/src/d3/{mod,draw}.rs` and `Game` trait defaults**

Keep `DrawList3d::EMPTY` `const`-constructible (`Vec::new()` fields and `Option::None` camera/env) so `&DrawList3d::EMPTY` works in `GameFrame::still`.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 cargo test -p game && cargo clippy -p game --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/game/src/d3 crates/game/src/lib.rs crates/game/tests/draw_3d_api.rs crates/game/tests/suite/main.rs
git commit -m "[R3-1] Add game::d3 draw list types and pure-3D Game trait defaults"
```

---

### Task 2: `Camera3d::view_plane_ray`, `PointerMode3d`, `LookTracker`, `SpatialWorld3d`, and `Shell<G>` Forwarding (`[R3-2]`)

**Files:**
- Modify: `crates/game/src/d3/camera.rs`, `crates/game/src/d3/mod.rs`, `crates/game/src/lib.rs`, `crates/game/src/shell.rs`
- Create: `crates/game/src/d3/pointer.rs`, `crates/game/src/d3/spatial.rs`
- Test: `crates/game/tests/camera_and_pointer_3d.rs`, `crates/game/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Camera3d`, `Projection3d`, `WorldPos`, `WorldPos3`, `Vec2Fx`, `Vec3Fx`, `QuatFx`, `Angle`, `Fx`, `Aabb3`, `Ray3`, `Inputs`, `Viewport`, `Shell`
- Produces:
  - `Camera3d::view_plane_ray(&self, plane_pos: WorldPos, max_dist: Fx) -> Option<(WorldPos3, Ray3)>` supporting both `Projection3d::Perspective` and `Projection3d::Orthographic`
  - `pub enum PointerMode3d { ViewPlane { viewport: Viewport }, LockedLook }`
  - `pub struct LookTracker` (derives `Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema`) with `reset(&mut self)`, `hash_into(&self, h: &mut StateHasher)`, and deterministic `step(&mut self, inputs: &Inputs, slot: usize, stick_turn_per_sec: Angle, tick_rate: u32) -> [i64; 2]` (`[d_yaw, d_pitch]` in signed `Angle` units, where `+dx` right produces negative `+Y` yaw delta so `QuatFx::from_axis_angle(Vec3Fx::Y, ...)` turns `-Z` right toward `+X`)
  - `pub struct SpatialWorld3d` (`ColliderRole3d`, `SpatialShape3d`, `SpatialBody3d`, `Landmark3d`, `NavTri3d`) and `Game::{pointer_3d, spatial_3d}`
  - `Shell<G>` forwarding of `draw_3d`, `draw_3d_with`, `spatial_3d`, and `ghost_3d` during `ShellPhase::Playing | ShellPhase::Replaying` (matching `Shell::draw_on` so replaying a finished run renders the 3D scene beneath the `"REPLAY"` overlay), plus `Shell::pointer_3d` forwarding only during `ShellPhase::Playing` (returning `None` on `Title`, `Paused`, `Replaying`, `Settings`, and `Ended`)

- [ ] **Step 1: Write failing test `crates/game/tests/camera_and_pointer_3d.rs` and append `mod camera_and_pointer_3d` to `crates/game/tests/suite/main.rs`**

```rust
use fixed::{Angle, Fx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{Camera3d, LookTracker, Projection3d};
use game::{Inputs, MouseInput};

#[test]
fn view_plane_ray_hits_same_world_point_across_aspect_ratios() {
    let persp = Camera3d::look_at(
        WorldPos3::ORIGIN,
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        Vec3Fx::Y,
        Projection3d::Perspective { fov_y: Angle::from_degrees(90), near: Fx::ratio(1, 10), far: Fx::from_int(100) },
    );
    let plane_pos = WorldPos::from_units(Fx::ratio(1, 2), Fx::ratio(1, 4)); // exact in Q16.16
    let (origin, ray) = persp.view_plane_ray(plane_pos, Fx::from_int(50)).unwrap();
    assert_eq!(origin, WorldPos3::ORIGIN);
    let [dx, dy, dz] = ray.dir_q30.map(i64::from);
    // One Q16.16 unit of error in tan(fov / 2) moves these by about 1 << 14.
    assert!((dx * 2 - (-dz)).abs() <= 1 << 15);
    assert!((dy * 4 - (-dz)).abs() <= 1 << 15);

    let ortho = Camera3d::look_at(
        WorldPos3::ORIGIN,
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        Vec3Fx::Y,
        Projection3d::Orthographic { half_height: Fx::from_int(5), near: Fx::ZERO, far: Fx::from_int(100) },
    );
    let (o_origin, o_ray) = ortho.view_plane_ray(plane_pos, Fx::from_int(50)).unwrap();
    assert_eq!(o_origin, WorldPos3::from_units(Fx::ratio(5, 2), Fx::ratio(5, 4), Fx::ZERO));
    assert_eq!(o_ray.dir_q30, [0, 0, -(1 << 30)]);
}

#[test]
fn look_tracker_snaps_first_sample_and_turns_right_handed() {
    let mut tracker = LookTracker::default();
    let mut inputs = Inputs {
        mouse: Some(MouseInput { pos: WorldPos::from_units(Fx::from_int(640), Fx::from_int(360)), buttons: 0, wheel: 0 }),
        ..Inputs::default()
    };
    assert_eq!(tracker.step(&inputs, 0, Angle::QUARTER_TURN, 60), [0, 0]);
    // Moving mouse +1/4 turn right rotates right-handed +Y yaw by -QUARTER_TURN (-Z -> +X).
    inputs.mouse.as_mut().unwrap().pos = WorldPos::from_units(Fx::from_int(640) + Fx::ratio(1, 4), Fx::from_int(360));
    let [dyaw, dpitch] = tracker.step(&inputs, 0, Angle::QUARTER_TURN, 60);
    assert_eq!(dyaw, -i64::from(Angle::QUARTER_TURN.bits()));
    assert_eq!(dpitch, 0);
    assert_eq!(tracker.step(&inputs, 0, Angle::QUARTER_TURN, 60), [0, 0]);
}
```

Also include `shell_forwards_draw_3d_while_playing_and_replaying_and_unlocks_pointer_outside_playing` in `camera_and_pointer_3d.rs`, stepping a `Shell<ThreeDTestGame>` from `Title -> Playing -> Ended -> Replaying` and asserting `draw_3d` emits items in both `Playing` and `Replaying` while `Shell::pointer_3d` is `Some(...)` only in `Playing`.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p game --test game_tests -- camera_and_pointer_3d::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `view_plane_ray` (both `Perspective` and `Orthographic`), `pointer.rs`, `spatial.rs`, and `Shell<G>` 3D forwarding**

For `Projection3d::Orthographic { half_height, .. }`, compute `ray_origin = self.eye.offset(self.orientation.rotate(Vec3Fx::new(plane_xy.x.mul_sat(half_height), plane_xy.y.mul_sat(half_height), Fx::ZERO)))` and `ray_dir = self.orientation.rotate(Vec3Fx::NEG_Z)`. In `LookTracker::step`, read `inputs.net.and_then(|n| n.pointers[slot]).or_else(|| (slot == 0).then_some(inputs.mouse).flatten())`: when `None`, keep existing baseline unchanged so temporary unlocked `mouse: None` ticks never lose baseline; when `Some(m)`, snap baseline on first seen sample and negate `dx` for right-handed `+Y` yaw.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 cargo test -p game && cargo clippy -p game --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/game/src/d3 crates/game/src/lib.rs crates/game/src/shell.rs crates/game/tests/camera_and_pointer_3d.rs crates/game/tests/suite/main.rs
git commit -m "[R3-2] Add Camera3d ray unprojection, PointerMode3d, LookTracker, and SpatialWorld3d"
```

---

### Task 3: `port::Features` 3D Flags and Procedural Greybox Mesh Generator (`[R3-3]`)

**Files:**
- Modify: `crates/port/src/lib.rs`
- Create: `crates/render_core/src/mesh3d_gen.rs`
- Modify: `crates/render_core/src/lib.rs`, `crates/render_core/Cargo.toml`
- Test: `crates/render_core/tests/mesh3d_gen.rs`
- Gate flag: `--allow-protected-edits crates/render_core/Cargo.toml`

**Interfaces:**
- Consumes: `game::d3::Primitive3d`, `Fx`
- Produces:
  - `render_core` feature `d3 = []` gating `mesh3d_gen` and, from `[R3-4]`, `frame3d`
  - `port::Features::{pub d3: bool, pub shadow_maps_3d: bool}` (`CanvasRenderer` keeps both `false`)
  - `#[repr(C)] pub struct Vertex3d { pub pos: [f32; 3], pub normal: [f32; 3], pub uv: [f32; 2], pub tangent: [f32; 4] }` (`bytemuck::Pod, Zeroable`, 48 bytes)
  - `pub struct GeneratedMesh3d { pub vertices: Vec<Vertex3d>, pub indices: Vec<u16> }`
  - `pub fn generate_primitive_mesh(shape: Primitive3d) -> GeneratedMesh3d` (unit dimensions centered at origin, CCW winding, outward unit normals, valid orthonormal tangents, non-overlapping UVs for `Box`, `Sphere` 24x16, `Capsule`, `Cylinder` 24-sided, `Cone`, `Ramp`, `Plane`)

- [ ] **Step 1: Write failing test `crates/render_core/tests/mesh3d_gen.rs`**

```rust
#![cfg(feature = "d3")]

use fixed::Fx;
use game::d3::Primitive3d;
use port::{CanvasRenderer, Renderer, soft::SoftCanvas};
use render_core::mesh3d_gen::generate_primitive_mesh;

#[test]
fn all_greybox_primitives_wind_ccw_outward_and_canvas_reports_no_3d() {
    let shapes = [
        Primitive3d::Box,
        Primitive3d::Sphere,
        Primitive3d::Capsule { half_height: Fx::ratio(1, 2), radius: Fx::ratio(1, 4) },
        Primitive3d::Cylinder,
        Primitive3d::Cone,
        Primitive3d::Ramp,
        Primitive3d::Plane,
    ];
    for s in shapes {
        let m = generate_primitive_mesh(s);
        assert!(!m.indices.is_empty() && m.indices.len() % 3 == 0);
        for tri in m.indices.chunks_exact(3) {
            let [a, b, c] = [m.vertices[tri[0] as usize], m.vertices[tri[1] as usize], m.vertices[tri[2] as usize]];
            let e1 = [b.pos[0] - a.pos[0], b.pos[1] - a.pos[1], b.pos[2] - a.pos[2]];
            let e2 = [c.pos[0] - a.pos[0], c.pos[1] - a.pos[1], c.pos[2] - a.pos[2]];
            let cross = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let avg_n = [a.normal[0] + b.normal[0] + c.normal[0], a.normal[1] + b.normal[1] + c.normal[1], a.normal[2] + b.normal[2] + c.normal[2]];
            assert!(cross[0] * avg_n[0] + cross[1] * avg_n[1] + cross[2] * avg_n[2] > 0.0, "{s:?} wound CW");
        }
    }
    let soft = CanvasRenderer::new(SoftCanvas::new());
    assert!(!soft.features().d3);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p render_core --features d3 --test mesh3d_gen`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `port::Features` flags and `mesh3d_gen.rs`**

Keep `mesh3d_gen.rs` under 240 lines using shared ring/lat-long helpers for `Sphere`, `Capsule`, `Cylinder`, and `Cone`.

- [ ] **Step 4: Run tests across `render_core` and `port`**

Run: `CARGO_INCREMENTAL=0 cargo test -p render_core -p port --features d3 && cargo clippy -p render_core -p port --features d3 --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/port/src/lib.rs crates/render_core/Cargo.toml crates/render_core/src/mesh3d_gen.rs crates/render_core/src/lib.rs crates/render_core/tests/mesh3d_gen.rs
git commit -m "[R3-3] Add port 3D feature flags and CCW greybox primitive mesh generator"
```

---

### Task 4: Camera-Relative `Frame3d` Interpolation and `GameFrame` Wiring (`[R3-4]`)

**Files:**
- Create: `crates/render_core/src/frame3d.rs`
- Modify: `crates/render_core/src/game_frame.rs`, `crates/render_core/src/lib.rs`
- Test: `crates/render_core/tests/frame3d_interp.rs`

**Interfaces:**
- Consumes: `DrawList3d`, `Camera3d`, `WorldPos3`, `QuatFx`, `Frustum3`
- Produces:
  - `GameFrame<'a>` fields `pub prev_3d: &'a DrawList3d, pub curr_3d: &'a DrawList3d` (`GameFrame::still` sets both to `&DrawList3d::EMPTY`; new `GameFrame::still_3d` and `GameFrame::has_3d(&self) -> bool`)
  - `pub struct Frame3d` (`viewport_px: [u32; 4]`, `camera_view_proj: [[f32; 4]; 4]`, `camera_rot: [[f32; 4]; 4]`, `opaque_draws: Vec<Instance3d>`, `transparent_draws: Vec<Instance3d>` sorted back-to-front by camera-space `-z`, `billboards: Vec<BillboardInstance3d>`, `lights: LightsUniform3d`, `env: EnvUniform3d`)
  - `pub fn build_frame_3d(prev: &DrawList3d, curr: &DrawList3d, alpha: f32, aspect: f32) -> Option<Frame3d>` for camera 0 filling the target
  - `pub fn build_frames_3d(prev: &DrawList3d, curr: &DrawList3d, alpha: f32, target: [u32; 2]) -> Vec<Frame3d>`, one per camera in `curr.cameras()` order: each has its own `viewport_px: [u32; 4]`, the aspect of that rectangle, its own culling, camera-relative offsets and transparent sort; the renderer uses this one

- [ ] **Step 1: Write failing test `crates/render_core/tests/frame3d_interp.rs`**

```rust
#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d, Projection3d};
use render_core::frame3d::{build_frame_3d, build_frames_3d};

#[test]
fn frame3d_camera_relative_positions_stay_submillimetre_far_from_origin() {
    let base = WorldPos3 { chunk: [50_000, 0, -50_000], local: [Fx::ONE, Fx::ZERO, Fx::ONE] };
    let cam = Camera3d::look_at(
        base,
        base.offset(Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10))),
        Vec3Fx::Y,
        Projection3d::Perspective { fov_y: Angle::from_degrees(60), near: Fx::ratio(1, 10), far: Fx::from_int(100) },
    );
    let (mut prev, mut curr) = (DrawList3d::new(), DrawList3d::new());
    prev.set_camera(cam);
    curr.set_camera(cam);
    let mk = |z: Fx| DrawItem3d::Primitive {
        pose: Pose3d { pos: base.offset(Vec3Fx::new(Fx::ZERO, Fx::ZERO, z)), rot: QuatFx::IDENTITY },
        scale: Vec3Fx::ONE, shape: Primitive3d::Box, material: Material3d::pbr(Color::Red), cast_shadows: false,
    };
    prev.push(7, mk(Fx::from_int(-4)));
    curr.push(7, mk(Fx::ratio(-9, 2))); // -4.5 m
    let frame = build_frame_3d(&prev, &curr, 0.25, 16.0 / 9.0).expect("active 3D frame");
    assert!((frame.opaque_draws[0].cam_rel_pos[2] - (-4.125)).abs() < 1e-4);
}

#[test]
fn each_split_screen_camera_gets_its_own_frame() {
    let (left, right) = split_screen_cameras(); // full-height halves; the right eye is 3 m east of the left
    let mut list = DrawList3d::new();
    list.set_camera(left);
    list.add_camera(right);
    list.push(1, box_at(WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-5))));
    let frames = build_frames_3d(&list, &list, 0.0, [320, 180]);
    assert_eq!(frames.len(), 2);
    assert_eq!((frames[0].viewport_px, frames[1].viewport_px), ([0, 0, 160, 180], [160, 0, 160, 180]));
    let x = |i: usize| frames[i].opaque_draws[0].cam_rel_pos[0];
    assert!((x(0) - x(1) - 3.0).abs() < 1e-4);
}
```

Write `split_screen_cameras` and `box_at` as private helpers in the same file.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p render_core --features d3 --test frame3d_interp`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `frame3d.rs` and additive `GameFrame` fields**

Compute `camera.eye` first (interpolating `prev.cameras()` to `curr.cameras()` per viewport in camera-relative fixed-point + float `slerp`), then subtract `curr_cam_eye` via `WorldPos3::delta_raw` before converting `i64` Q48.16 raw deltas (`raw as f64 / 65536.0`, narrowed to `f32` only after subtraction!) so large chunk offsets never hit `f32` precision loss. Update `GameFrame::is_legacy(&self)` to require `!self.has_3d()` so 3D frames never take the 2D-only legacy shortcut, and update internal `GameFrame { .. }` constructors (`crates/render`, `crates/runtime/src/{game_runner,plans,screenshot,clip}.rs`, `crates/web`) to pass `prev_3d` and `curr_3d`.

- [ ] **Step 4: Run tests across `render_core`, `port`, and `render`**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render_core -p port --features d3 && cargo check --workspace`
Expected: PASS; every existing `GameFrame::still` test compiles unchanged.

- [ ] **Step 5: Commit**

```bash
git add crates/render_core/src/frame3d.rs crates/render_core/src/game_frame.rs crates/render_core/src/lib.rs crates/render crates/runtime crates/web crates/render_core/tests/frame3d_interp.rs
git commit -m "[R3-4] Add camera-relative Frame3d interpolation and GameFrame 3D lists"
```

---

### Task 5: `Renderer3d` GPU Buffers, Primitive Cache, and Pipeline Layout (`[R3-5a]`)

**Files:**
- Create: `crates/render/src/d3/mod.rs`, `crates/render/src/d3/pipelines.rs`
- Modify: `crates/render/src/lib.rs`, `crates/render/Cargo.toml`
- Gate flag: `--allow-protected-edits crates/render/Cargo.toml`
- Test: `crates/render/tests/d3_pipeline_init.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `GeneratedMesh3d`, `Gpu`, `Vertex3d`
- Produces:
  - `render` feature `d3 = ["render_core/d3"]` gating `render::d3` and everything that calls it
  - `pub struct Renderer3d` owning lazily-sized `Depth24Plus` attachment, uploaded 7-primitive vertex/index + wireframe `LineList` edge-index caches, uniform buffers (camera, lights, material), and bind group layouts (kept under 220 lines)

- [ ] **Step 1: Write failing test `crates/render/tests/d3_pipeline_init.rs` and append `mod d3_pipeline_init` to `crates/render/tests/suite/main.rs`**

```rust
#![cfg(feature = "d3")]

use render::d3::Renderer3d;
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;

#[test]
fn renderer3d_initializes_on_headless_gpu_without_allocating_depth_until_used() {
    let gpu = Gpu::new_headless().unwrap();
    let r = Renderer3d::new(&gpu, OFFSCREEN_FORMAT);
    assert!(!r.has_depth_allocation());
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_pipeline_init::`, expect FAIL**
- [ ] **Step 3: Implement `crates/render/src/d3/{mod,pipelines}.rs` (`<= 220` lines)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_pipeline_init:: && cargo clippy -p render --features d3 --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[R3-5a] Add Renderer3d GPU primitive caches and Depth24Plus attachment state`**

---

### Task 6: Portable `wgpu` 3D `shaders.wgsl` and Offscreen Greybox Rendering (`[R3-5b]`)

**Files:**
- Create: `crates/render/src/d3/shaders.wgsl`
- Modify: `crates/render/src/d3/mod.rs`, `crates/render/src/compose.rs`, `crates/render/src/capture.rs`
- Test: `crates/render/tests/d3_primitives_capture.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Renderer3d`, `Frame3d`, `render::shader::portable_violations`
- Produces:
  - `pub const SHADERS_3D_WGSL: &str` passing `portable_violations` (`<= 8` locations, `<= 4` bind groups, WebGL2 GLSL ES 3.00 clean)
  - `Capturer::capture_3d(&mut self, list_3d: &DrawList3d, list_2d: &DrawList, size: [u32; 2]) -> anyhow::Result<RgbaImage>`

- [ ] **Step 1: Write failing test `crates/render/tests/d3_primitives_capture.rs` and append `mod d3_primitives_capture` to `crates/render/tests/suite/main.rs`**

```rust
#![cfg(feature = "d3")]

use render::capture::Capturer;
use render::d3::SHADERS_3D_WGSL;

#[test]
fn portable_3d_shader_occludes_by_hardware_depth_regardless_of_push_order() {
    assert!(render::shader::portable_violations(SHADERS_3D_WGSL).is_empty());
    let mut cap = Capturer::new().unwrap();
    // Push near red box (z = -4) BEFORE far larger blue box (z = -8): center must stay red, outer ring blue.
    let img = cap.capture_two_box_depth_test_fixture([320, 180]).unwrap();
    let center = img.pixel(160, 90);
    let edge = img.pixel(120, 90);
    assert!(center[0] > 150 && center[2] < 60, "center={center:?}");
    assert!(edge[2] > 150 && edge[0] < 60, "edge={edge:?}");
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_primitives_capture::`, expect FAIL**
- [ ] **Step 3: Implement `d3/shaders.wgsl` and draw recording in `d3/mod.rs`, `compose.rs`, and `capture.rs` (`<= 240` lines)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_primitives_capture:: && cargo clippy -p render --features d3 --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[R3-5b] Render depth-buffered 3D greybox primitives through portable WGSL`**

---

### Task 7: Direct GGX PBR, Multi-Light Uniforms, Hemisphere Ambient, and `Toon` Shading (`[R3-6a]`)

**Files:**
- Modify: `crates/render/src/d3/shaders.wgsl`, `crates/render/src/d3/mod.rs`
- Test: `crates/render/tests/d3_pbr_and_toon.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Light3dKind` (1 directional + up to 8 point/spot lights), `Shading3d` (`Pbr`, `Toon`, `Unlit`)
- Produces:
  - Cook-Torrance GGX direct PBR + sky/ground hemisphere ambient + `Shading3d::Toon` stepped diffuse/rim shading (`<= 220` lines)

- [ ] **Step 1: Write failing test `crates/render/tests/d3_pbr_and_toon.rs` and append `mod d3_pbr_and_toon` to `crates/render/tests/suite/main.rs`**

Assert `render::shader::portable_violations(render::d3::SHADERS_3D_WGSL).is_empty()`, render a glossy `Primitive3d::Sphere` (`roughness: 32`) vs a matte `Primitive3d::Sphere` (`roughness: 230`) under a directional key light via `Capturer::capture_3d` asserting peak highlight luma exceeds the matte sphere by at least `35`, and render a `Shading3d::Toon` sphere asserting quantized diffuse band steps across its lit hemisphere.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_pbr_and_toon::`, expect FAIL**
- [ ] **Step 3: Implement GGX PBR, 8-light uniform loop, hemisphere ambient, and `Toon` mode in `shaders.wgsl`**
- [ ] **Step 4: Run tests and clippy, expect PASS**
- [ ] **Step 5: Commit `[R3-6a] Add GGX PBR, 8-light uniform array, hemisphere ambient, and Toon shading`**

---

### Task 8: Sky Gradient Pass, Exponential Fog, and AgX/ACES Filmic Tonemapping (`[R3-6b]`)

**Files:**
- Create: `crates/render/src/d3/tonemap.wgsl`
- Modify: `crates/render/src/d3/mod.rs`, `crates/render/src/d3/pipelines.rs`
- Test: `crates/render/tests/d3_sky_fog_tonemap.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Environment3d` (`Sky3d`, `Fog3d`, `Tonemap3d`), `effect_format(&caps)`
- Produces:
  - `pub const TONEMAP_3D_WGSL: &str` passing `portable_violations`, full-screen sky triangle at depth `1.0`, distance/height fog, and AgX / ACES resolve pass (`<= 220` lines)

- [ ] **Step 1: Write failing test `crates/render/tests/d3_sky_fog_tonemap.rs` and append `mod d3_sky_fog_tonemap` to `crates/render/tests/suite/main.rs`**

Assert `render::shader::portable_violations(render::d3::TONEMAP_3D_WGSL).is_empty()`, render a scene with `Sky3d::Gradient`, exponential `Fog3d`, `Tonemap3d::AgX`, an overbright (`intensity = 8.0`) red-orange lit foreground sphere, and a far grey box (`z = -40`), asserting top-row sky pixels match the zenith gradient, the far box blends toward the fog color, and the overbright highlight desaturates smoothly without harsh `[255, 0, 0]` single-channel clipping.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_sky_fog_tonemap::`, expect FAIL**
- [ ] **Step 3: Implement sky pass, fog, and `tonemap.wgsl` HDR-to-sRGB resolve**
- [ ] **Step 4: Run tests and clippy, expect PASS**
- [ ] **Step 5: Commit `[R3-6b] Add 3D sky pass, atmospheric fog, and portable AgX/ACES tonemapping`**

---

### Task 9: Directional `Depth24Plus` Shadow Mapping (`[R3-7]`)

**Files:**
- Create: `crates/render/src/d3/shadow.wgsl`
- Modify: `crates/render/src/d3/mod.rs`, `crates/render/src/d3/shaders.wgsl`
- Test: `crates/render/tests/d3_shadows.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: Primary shadowed `Light3dKind::Directional`, `Quality` (`2048` on `Full`, `1024` on `Reduced`)
- Produces:
  - Orthographic tight-frustum directional `Depth24Plus` shadow pass (`cast_shadows == true` items), slope-scaled depth bias + normal offset bias, and 4-tap PCF comparison sampling (`texture_depth_2d` + `sampler_comparison`, portable to GLSL ES 3.00!)

- [ ] **Step 1: Write failing test `crates/render/tests/d3_shadows.rs` and append `mod d3_shadows` to `crates/render/tests/suite/main.rs`**

Assert `shadow.wgsl` passes `portable_violations`, and a pillar with `cast_shadows: true` casts a measurably darker shadow stripe across a ground plane along the directional light vector while lit ground beside it stays bright (and zero self-shadow acne appears on an angled ramp).

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_shadows::`
Expected: FAIL.

- [ ] **Step 3: Implement directional shadow map pass and 4-tap PCF sampling**

Use `wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 }` plus world-normal receiver offset to prevent ramp shadow acne across Vulkan/lavapipe, Metal, and WebGL2.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_shadows:: && cargo clippy -p render --features d3 --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/render/src/d3 crates/render/tests/d3_shadows.rs crates/render/tests/suite/main.rs
git commit -m "[R3-7] Add portable Depth24Plus directional shadow mapping with 4-tap PCF"
```

---

### Task 10: 2.5D `Billboard` Sprites in 3D Space with Depth Cutout and `#normal` Lighting (`[R3-8]`)

**Files:**
- Create: `crates/render/src/d3/billboard.wgsl`
- Modify: `crates/render/src/d3/mod.rs`
- Test: `crates/render/tests/d3_billboard_25d.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `DrawItem3d::Billboard`, `game::Atlas` (`normal_of`), `BillboardMode` (`Spherical`, `CylindricalY`, `Fixed`), `AlphaMode3d`
- Produces:
  - 2.5D sprite quads sampling the uploaded `Atlas` (and `#normal` tangent normals when mapped), writing `Depth24Plus` with `discard` on `AlphaMode3d::Mask`, casting directional cutouts into the shadow map when `cast_shadows == true`, and blending back-to-front on `AlphaMode3d::Blend`

- [ ] **Step 1: Write failing test `crates/render/tests/d3_billboard_25d.rs` and append `mod d3_billboard_25d` to `crates/render/tests/suite/main.rs`**

Include `cutout_billboard_discards_transparent_texels_in_depth_and_shadow`: place an L-shaped opaque sprite billboard (`AlphaMode3d::Mask { cutoff: 128 }`) in front of a bright yellow 3D wall; assert opaque sprite pixels occlude the wall, transparent sprite corner pixels show the yellow wall cleanly (zero rectangular depth halo!), and the billboard casts an L-shaped shadow onto the 3D floor.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_billboard_25d::`
Expected: FAIL.

- [ ] **Step 3: Implement `billboard.wgsl` and 2.5D atlas binding in `Renderer3d`**

Reuse `SpriteRenderer`'s uploaded `atlas_view` (and GL 2D layer fallback where needed), passing `portable_violations`.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_billboard_25d:: && cargo clippy -p render --features d3 --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/render/src/d3 crates/render/tests/d3_billboard_25d.rs crates/render/tests/suite/main.rs
git commit -m "[R3-8] Add 2.5D depth-tested billboards with cutout shadows and normal maps"
```

---

### Task 11: `TileExtrusion` and `HeightField` 2.5D/3D Terrain Caching (`[R3-9]`)

**Files:**
- Create: `crates/render/src/d3/terrain.rs`
- Modify: `crates/game/src/d3/draw.rs`, `crates/render/src/d3/mod.rs`
- Test: `crates/render/tests/d3_tile_extrusion.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `TileExtrusionSpec` (grid dimensions, per-cell integer height steps + atlas/color material indices + `revision: u64`) and `HeightFieldSpec` (grid heights in `Fx` + `revision: u64`)
- Produces:
  - Cached GPU chunk vertex/index buffers keyed by `(id, revision)` generating only exposed top and cliff side faces (culling hidden internal shared walls!) with crisp per-face normals and atlas UVs

- [ ] **Step 1: Write failing test `crates/render/tests/d3_tile_extrusion.rs` and append `mod d3_tile_extrusion` to `crates/render/tests/suite/main.rs`**

Assert a 4x4 stepped `TileExtrusion` builds zero internal faces between equal-height adjacent cells, renders distinct top-lit vs side-shaded cliff faces in `Capturer`, and reuses its GPU buffer without re-uploading when `revision` is unchanged.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_tile_extrusion::`
Expected: FAIL.

- [ ] **Step 3: Implement `terrain.rs` mesh builder and `(id, revision)` GPU cache**

Evict stale `(id, revision)` entries unused for 2 consecutive frames so memory stays bounded.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_tile_extrusion:: && cargo clippy -p render --features d3 --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/game/src/d3/draw.rs crates/render/src/d3 crates/render/tests/d3_tile_extrusion.rs crates/render/tests/suite/main.rs
git commit -m "[R3-9] Add cached 3D TileExtrusion and HeightField terrain rendering"
```

---

### Task 12: 2D `Space::Screen` HUD `LoadOp::Load` Composition Over 3D and Diagnostic AOV Captures (`[R3-10]`)

**Files:**
- Create: `crates/render/src/d3/aov.rs`
- Modify: `crates/render/src/compose.rs`, `crates/render/src/pipeline.rs`, `crates/render/src/capture.rs`
- Test: `crates/render/tests/d3_hud_and_aovs.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `GameFrame`, `SpriteRenderer` (`Space::Screen` batches), `Renderer3d`
- Produces:
  - `pub enum CapturePass3d { Color, Depth, WorldNormal, ObjectId, Wireframe }` (`Wireframe` rendered via portable `wgpu::PrimitiveTopology::LineList` edge index buffers, never non-portable `PolygonMode::Line`)
  - `pub struct DepthReadback { pub image: RgbaImage, pub depth_metres: Vec<f32>, pub near: f32, pub far: f32 }`
  - `pub struct IdReadback { pub image: RgbaImage, pub ids: Vec<Option<u32>> }`
  - `Capturer::{capture_pass_3d, capture_depth_3d, capture_ids_3d}` (`ids` holds the full `u32` draw IDs) and deterministic `draw_id_to_rgb(id: u32) -> [u8; 3]`
  - Non-clearing `wgpu::LoadOp::Load` 2D `Space::Screen` HUD/UI/text overlay pass in `Composer`/`SpriteRenderer` preserving the tonemapped 3D scene beneath it, and skipping `Pass::Camera` (and 2D `Lighting::record` ambient multiplication) whenever `frame.has_3d()` and 2D `Space::World` is empty so `Game::ambient < 255` never double-darkens the tonemapped 3D colour buffer

- [ ] **Step 1: Write failing test `crates/render/tests/d3_hud_and_aovs.rs` and append `mod d3_hud_and_aovs` to `crates/render/tests/suite/main.rs`**

Include `empty_3d_list_keeps_2d_capture_byte_identical`, assert a `Space::Screen` HUD rectangle + text label composites over a 3D box with `frame.ambient = 64` without clearing or 2D-ambient-darkening the 3D box pixels around the HUD, and assert all four diagnostic passes (`Depth` metric `4.0 +- 0.02` m, `ObjectId` `Some(42)`, and two boxes with IDs `0x0000_0001` and `0x0100_0001` read back as those two different IDs, `WorldNormal` `+Z` `[128, 128, 255]`, and `Wireframe` lit edges / dark interior on WebGL2-portable `LineList`) read back accurately.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_hud_and_aovs::`
Expected: FAIL.

- [ ] **Step 3: Implement 3D+2D HUD composition in `compose.rs` and `d3/aov.rs` diagnostic passes**

A draw ID is a full `u32` and does not fit beside a hit flag in `Rgba8Unorm`, so the `ObjectId` pass writes the item's index in `DrawList3d::items()` as 24 bits of RGB with `alpha = 255` on a hit and `alpha = 0` on sky, unblended; `capture_ids_3d` maps each index back to its draw ID on the CPU, colours `image` with `draw_id_to_rgb`, and refuses a list of more than `1 << 24` items. Encode linear camera-Z depth into `Rgba8Unorm` 24-bit fixed-point `(depth - near) / (far - near)` so `capture_depth_3d` works identically on WebGL2 and headless lavapipe without float readback extensions.

- [ ] **Step 4: Run ALL `render` tests to verify zero 2D regressions**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 && cargo clippy -p render --features d3 --all-targets -- -D warnings`
Expected: 100% of existing and new `render` tests PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/render/src/d3/aov.rs crates/render/src/compose.rs crates/render/src/capture.rs crates/render/tests/d3_hud_and_aovs.rs crates/render/tests/suite/main.rs
git commit -m "[R3-10] Composite 2D HUD over 3D frames and add Depth/Normal/ObjectId captures"
```

---

### Task 12b: Split-Screen Viewports (`[R3-10b]`)

**Files:**
- Modify: `crates/render/src/d3/mod.rs`, `crates/render/src/compose.rs`, `crates/render/src/capture.rs`
- Test: `crates/render/tests/d3_split_screen.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `render_core::frame3d::build_frames_3d`, `Frame3d::viewport_px`
- Produces: `Renderer3d` draws every `Frame3d` (one to four) with `set_viewport` and `set_scissor_rect` for its rectangle into the shared colour and depth targets, fitting the shadow map per camera, then tonemaps once and draws the 2D HUD once over the whole target. The 3D diagnostic captures cover every viewport too (`<= 200` lines)

- [ ] **Step 1: Write failing test `crates/render/tests/d3_split_screen.rs` and append `mod d3_split_screen` to `crates/render/tests/suite/main.rs`**

Include `two_cameras_draw_in_their_own_halves`: two half-width cameras look in opposite directions, one at an unlit red box and one at an unlit blue box, captured at `320x180`. Assert pixel `(80, 90)` is red, `(240, 90)` is blue, no blue pixel lies left of `x = 160` and no red pixel right of it, and a one-camera list renders exactly as before this step.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_split_screen::`, expect FAIL (the right half is empty)**
- [ ] **Step 3: Record one scissored pass set per `Frame3d`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 && cargo clippy -p render --features d3 --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[R3-10b] Draw up to four 3D cameras in split-screen viewports`**

---

### Task 13: Desktop and Mobile `runtime` Wiring (`draw_3d`, `Rewind::draw_3d_on`, and `PointerMode3d`) (`[R3-11a]`)

**Files:**
- Modify: `crates/runtime/src/input/mod.rs`, `crates/runtime/src/input/desktop/mod.rs`, `crates/runtime/src/input/desktop/window.rs`, `crates/runtime/src/input/state.rs`, `crates/runtime/src/rewind.rs`, `crates/runtime/src/game_runner.rs`, `crates/runtime/src/plans.rs`, `crates/runtime/src/screenshot.rs`, `crates/runtime/src/clip.rs`, `crates/runtime/Cargo.toml`
- Test: `crates/runtime/tests/pointer_mode_3d.rs`
- Gate flag: `--allow-protected-edits crates/runtime/Cargo.toml`

**Interfaces:**
- Consumes: `Game::{draw_3d_with, pointer_3d, ghost_3d}`, `PointerMode3d`, `GameFrame`, `winit::event::DeviceEvent::MouseMotion`
- Produces:
  - `runtime` feature `d3 = ["render/d3"]` (not in `default`); without it the runners pass the lists along and `render` ignores them
  - `Plans::frame_3d` pairing `[&DrawList; 2]` and `[&DrawList3d; 2]` while keeping `Plans::frame` untouched (preserving frozen `crates/runtime/tests/runner_frames_carry_the_plan.rs`)
  - Double-buffered `DrawList3d` (`prev_3d`, `curr_3d`) in `GameRunner`, `Screenshots`, and `clip`
  - `Rewind::shows` checking `G::ghost` or `G::ghost_3d`, plus `Rewind::draw_3d_on(&self, out: &mut DrawList3d)` rendering a translucent 3D ghost sphere marker at `G::ghost_3d`
  - Raw desktop `DeviceEvent::MouseMotion` plumbing (`ApplicationHandler::device_event` on `GameRunner<G>`, gated on window focus + active cursor grab with `CursorGrabMode::Locked` -> `Confined` fallback when `ExternalError::NotSupported`), `PointerMode3d::ViewPlane { viewport }` aspect-scaled coordinate conversion, and `PointerMode3d::LockedLook` monotonic `WorldPos` accumulator (retaining accumulator state across `Shell` pause / modal `UiTree` transitions and omitting `mouse` when unlocked in `LockedLook` so unpausing never jumps)

- [ ] **Step 1: Write failing test `crates/runtime/tests/pointer_mode_3d.rs`**

Assert `Plans::frame_3d` carries both 2D and 3D lists while `Plans::frame` stays unchanged, `Rewind::draw_3d_on` emits a 3D ghost sphere when `G::ghost_3d` is `Some`, `ViewPlane` maps cursor pixel `(960, 180)` on a `1280x720` full viewport to `(Fx::ratio(8, 9), Fx::ratio(1, 2))`, and `LockedLook -> raw MouseMotion delta -> Shell Pause (cursor click at 640, 280) -> Resume` produces `[0, 0]` `LookTracker` jump on the first resumed playing tick.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p runtime --features d3 --test pointer_mode_3d`, expect FAIL**
- [ ] **Step 3: Implement `Plans::frame_3d`, `Rewind::draw_3d_on`, raw `DeviceEvent::MouseMotion` grab plumbing, and `PointerMode3d` state machine (`<= 270` lines)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p runtime --features d3 && cargo check -p runtime --no-default-features`, expect PASS**
- [ ] **Step 5: Commit `[R3-11a] Wire Plans::frame_3d, Rewind::draw_3d_on, and desktop LockedLook in runtime`**

---

### Task 14: Browser `web::Player` and `linterna` Facade 3D Re-Exports (`[R3-11b]`)

**Files:**
- Modify: `crates/web/src/player.rs`, `crates/linterna/src/lib.rs`, `crates/linterna/Cargo.toml`
- Test: `crates/linterna/tests/screenshot_3d.rs`, `crates/linterna/tests/suite/main.rs`, `xtask/tests/d3_is_opt_in.rs`, `xtask/tests/suite/main.rs`
- Gate flag: `--allow-protected-edits crates/linterna/Cargo.toml`

**Interfaces:**
- Consumes: `Game::draw_3d_with`, `Game::pointer_3d`, `PointerMode3d`, `Plans::frame_3d`
- Produces:
  - `linterna` feature `d3 = ["runtime?/d3"]`, not in `default`. Tracks 3 and 4 add `scene3d` and `assets3d` to it
  - Browser Pointer Lock + touch-drag `PointerMode3d`, `Rewind::draw_3d_on`, and double-buffered `DrawList3d` in `crates/web/src/player.rs`
  - `linterna::d3` and `linterna::prelude::{Camera3d, DrawItem3d, DrawList3d, LookTracker, Material3d, Mesh3dId, ModelPack, PointerMode3d, Pose3d, Primitive3d, Projection3d, QuatFx, Vec3Fx, WorldPos3}`

- [ ] **Step 1: Write failing test `crates/linterna/tests/screenshot_3d.rs` and append `mod screenshot_3d` to `crates/linterna/tests/suite/main.rs`**

Build a minimal 3D `Game` using only `linterna::prelude::*` (`Camera3d`, `DrawList3d`, `DrawItem3d::Primitive`, `LookTracker`, `PointerMode3d`), capture a frame via `linterna::screenshot::Screenshots`, and assert non-background lit 3D pixels composite cleanly beneath a 2D `Space::Screen` label.

Also write `xtask/tests/d3_is_opt_in.rs` (and its suite entry): run `cargo tree --offline -e normal,features` for `-p linterna` with default features and for `-p web --target wasm32-unknown-unknown`, and assert neither lists `render feature "d3"`, `scene3d` or `assets3d`, while `-p linterna --features d3` does list `render feature "d3"`. It fails on the parent, where `linterna` has no such feature.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p linterna --features d3 --test linterna_tests -- screenshot_3d::`, expect FAIL**
- [ ] **Step 3: Implement `web/src/player.rs` 3D wiring and `linterna/src/lib.rs` re-exports (`<= 180` lines)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p linterna -p web --features d3 && cargo check -p web --target wasm32-unknown-unknown && cargo check -p linterna --no-default-features`, expect PASS**
- [ ] **Step 4b: Build `web` for `wasm32-unknown-unknown` with `--release` on the commit before `[R3-0]` and on this one; record both `.wasm` sizes in the step's `docs/LOG.md` entry, and stop if this one is more than 1% larger**
- [ ] **Step 5: Commit `[R3-11b] Wire DrawList3d and PointerMode3d in web player and linterna facade`**

---

### Task 15: Online Rollback Window and Web Online 3D Wiring (`[R3-11c]`)

**Files:**
- Modify: `crates/app/src/online_window.rs`, `crates/web/src/online/play.rs`, `crates/app/Cargo.toml` (`runtime` with `features = ["d3"]`: `app` is the developer tool, not a shipped 2D game)
- Test: `crates/app/tests/online_window_3d_frame.rs`, `crates/app/tests/suite/main.rs`
- Gate flag: `--allow-protected-edits crates/app/Cargo.toml`

**Interfaces:**
- Consumes: `Game::draw_3d`, `Plans::frame_3d`, `DrawList3d`
- Produces:
  - Double-buffered `[DrawList3d; 2]` + `Plans::frame_3d` presentation in `crates/app/src/online_window.rs` and `crates/web/src/online/play.rs` so windowed and browser rollback multiplayer games (`linterna online`) draw 3D scenes identically to local play (`<= 120` lines)

- [ ] **Step 1: Write failing test `crates/app/tests/online_window_3d_frame.rs` and append `mod online_window_3d_frame` to `crates/app/tests/suite/main.rs`**

Assert stepping a rollback `OnlineMatch` on a minimal 3D `Game` and building the online runner's `GameFrame` populates `frame.has_3d() == true` with the active `Camera3d` and 3D items.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p app --test app_tests -- online_window_3d_frame::`, expect FAIL**
- [ ] **Step 3: Wire `[DrawList3d; 2]` and `Plans::frame_3d` into `crates/app/src/online_window.rs` and `crates/web/src/online/play.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p app -p web && cargo check -p web --target wasm32-unknown-unknown && cargo check -p app --no-default-features`, expect PASS**
- [ ] **Step 5: Commit `[R3-11c] Wire double-buffered DrawList3d into desktop and web online rollback runners`**

---

### Task 16: Playable 2.5D Tactics and 3D Arena Samples (`[R3-12]`)

**Files:**
- Create: `crates/samples/src/tactics_25d.rs`, `crates/samples/src/arena_3d.rs`, `crates/samples/src/bin/tactics_25d.rs`, `crates/samples/src/bin/arena_3d.rs`
- Modify: `crates/samples/src/lib.rs`, `crates/samples/Cargo.toml`, `crates/app/Cargo.toml`
- Gate flags: `--allow-protected-edits crates/samples/Cargo.toml --allow-protected-edits crates/app/Cargo.toml`
- Test: `crates/samples/tests/samples_25d_and_3d.rs`, `crates/samples/tests/suite/main.rs`

**Interfaces:**
- Consumes: `linterna::prelude::*`, `world::TileMap`, `TileExtrusion`, `Billboard`, `LookTracker`, `PointerMode3d`
- Produces:
  - `samples::tactics_25d::Tactics25d` and `samples::arena_3d::Arena3d`, with `src/bin/{tactics_25d,arena_3d}.rs` auto-discovered by Cargo and guarded with `#[cfg(all(feature = "window", feature = "d3"))]` and a fallback `main()` for every other case (as `src/bin/dodge.rs` does for `window`) so `cargo check -p samples --no-default-features --lib --bins` passes
  - `samples` feature `d3 = ["linterna/d3"]`, not in `default`, gating both modules, and `features = ["d3"]` on `app`'s `samples` dependency. `web` also depends on `samples` for its 2D garden game and leaves the feature off

- [ ] **Step 1: Write failing test `crates/samples/tests/samples_25d_and_3d.rs` and append `mod samples_25d_and_3d` to `crates/samples/tests/suite/main.rs`**

Assert both `Tactics25d` and `Arena3d` run 300 deterministic ticks identically across repeated runs (`assert_eq!(play(), play())`), `seek` and `verify` replay hash-for-hash, and `Capturer` renders non-blank, depth-occluded frames for both.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p samples --features d3 --test samples_tests -- samples_25d_and_3d::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `Tactics25d` and `Arena3d` samples**

Note: Game crates depending on `linterna` have a 600-line step allowance (`PROCESS.md` 6.1.1), or split into `R3-12a` (`Tactics25d`) and `R3-12b` (`Arena3d`) if desired so each stays under 300 lines.

- [ ] **Step 4: Run full Track 2 verification**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p samples -p render -p render_core -p game --features d3 && cargo check -p samples --no-default-features --lib --bins && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check`
Expected: All tests PASS, zero warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/samples crates/app/Cargo.toml docs/LOG.md
git commit -m "[R3-12] Add playable Tactics25d and Arena3d deterministic samples"
```
