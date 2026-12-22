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
- When `DrawList3d` is empty, `GameFrame` takes the exact existing 2D path with zero depth-texture allocations and byte-identical 2D golden PNGs.
- All crates with non-empty `default` features (`linterna`, `runtime`, `samples`) must continue passing `cargo check -p <name> --no-default-features`.
- No em dashes or emojis anywhere.

## Review Focus

- `Camera3d::view_plane_ray` on ultrawide (21:9), standard (16:9), and portrait (9:19.5) viewports: clicking an off-center 3D box at `(4, 0, -10)` must produce the exact same world hit when the host supplies aspect-scaled `(x_over_half_h, y_over_half_h)` in `MouseInput.pos`; pinned in Task 2 (`view_plane_ray_hits_same_world_point_across_aspect_ratios`).
- `LookTracker` first-tick pointer-lock engagement and `Shell` pause transitions: engaging `PointerMode3d::LockedLook` when `MouseInput.pos` was previously at `(640, 360)` screen coordinates must snap the baseline without a 640-turn camera jump; pinned in Task 2 (`look_tracker_snaps_on_first_captured_tick_and_combines_aim`).
- Camera-relative precision at `chunk = [50_000, 0, -50_000]` (~51,200 km from origin): two boxes 0.5 metres apart near `camera.eye` must interpolate in `Frame3d` with sub-millimetre `f32` precision instead of collapsing to 0 due to `f32` precision loss; pinned in Task 4 (`frame3d_camera_relative_positions_stay_submillimetre_far_from_origin`).
- 2.5D cutout billboard intersecting a 3D floor and casting/receiving 3D directional shadows: transparent corner texels of an `AlphaMode3d::Mask` sprite must discard before writing `Depth24Plus` so no invisible rectangular depth halo clips geometry behind the character; pinned in Task 8 (`cutout_billboard_discards_transparent_texels_in_depth_and_shadow`).
- Pure 2D game rendering regression check: rendering an empty `DrawList3d` alongside 2D sprites, lights, and `Space::Screen` UI must produce the exact byte-for-byte RGBA output of the pre-3D `Capturer`; pinned in Task 10 (`empty_3d_list_keeps_2d_capture_byte_identical`).

## File Structure

- Create: `crates/game/src/d3/mod.rs`, `crates/game/src/d3/camera.rs`, `crates/game/src/d3/draw.rs`, `crates/game/src/d3/pointer.rs`, `crates/game/src/d3/spatial.rs`
- Modify: `crates/game/src/lib.rs`, `crates/game/src/shell.rs`
- Modify: `crates/port/src/lib.rs`
- Create: `crates/render_core/src/frame3d.rs`, `crates/render_core/src/mesh3d_gen.rs`
- Modify: `crates/render_core/src/game_frame.rs`, `crates/render_core/src/lib.rs`
- Create: `crates/render/src/d3/mod.rs`, `crates/render/src/d3/shaders.wgsl`, `crates/render/src/d3/shadow.wgsl`, `crates/render/src/d3/billboard.wgsl`, `crates/render/src/d3/tonemap.wgsl`, `crates/render/src/d3/terrain.rs`, `crates/render/src/d3/aov.rs`
- Modify: `crates/render/src/compose.rs`, `crates/render/src/capture.rs`, `crates/render/src/lib.rs`
- Modify: `crates/runtime/src/input/state.rs`, `crates/runtime/src/game_runner.rs`, `crates/web/src/player.rs`
- Modify: `crates/linterna/src/lib.rs`
- Create: `crates/samples/src/tactics_25d.rs`, `crates/samples/src/arena_3d.rs`, `crates/samples/src/bin/tactics_25d.rs`, `crates/samples/src/bin/arena_3d.rs`

---

### Task 1: `game::d3` Draw List, Materials, Lights, and `Game` Defaults (`[R3-1]`)

**Files:**
- Create: `crates/game/src/d3/mod.rs`, `crates/game/src/d3/draw.rs`
- Modify: `crates/game/src/lib.rs`
- Test: `crates/game/tests/draw_3d_api.rs`, `crates/game/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Fx`, `Angle`, `Vec2Fx`, `Vec3Fx`, `WorldPos3`, `QuatFx`, `Color`, `Rgba`, `SpriteId`, `Viewport`
- Produces:
  - `pub struct Pose3d { pub pos: WorldPos3, pub rot: QuatFx }`
  - `pub enum Primitive3d { Box, Sphere, Capsule { half_height: Fx, radius: Fx }, Cylinder, Cone, Ramp, Plane }`
  - `pub enum AlphaMode3d { Opaque, Mask { cutoff: u8 }, Blend }`, `pub enum Shading3d { Pbr, Toon, Unlit }`, `pub struct Material3d { pub shading: Shading3d, pub base_color: Color, pub metallic: u8, pub roughness: u8, pub emissive: Rgba, pub emissive_strength: Fx, pub alpha_mode: AlphaMode3d, pub double_sided: bool, pub uv_scale: Vec2Fx, pub uv_offset: Vec2Fx, pub texture_set: Option<u32> }`
  - `pub enum BillboardMode { Spherical, CylindricalY, Fixed(QuatFx) }`
  - `pub enum Light3dKind { Directional { direction: Vec3Fx }, Point { pos: WorldPos3, range: Fx }, Spot { pos: WorldPos3, direction: Vec3Fx, range: Fx, inner_cone: Angle, outer_cone: Angle } }`
  - `pub struct Sky3d`, `pub struct Fog3d`, `pub enum Tonemap3d { Agx, Aces, None }`, `pub struct Environment3d`
  - `pub enum DrawItem3d { Primitive { .. }, Mesh { .. }, SkinnedMesh { .. }, Billboard { .. }, TileExtrusion { .. }, HeightField { .. }, Light { .. } }`
  - `pub struct DrawList3d` with `pub const EMPTY: DrawList3d`, `new`, `clear`, `is_empty`, `set_camera(Camera3d)`, `set_environment(Environment3d)`, `push(id: u32, item: DrawItem3d)`, `push_snapped(id: u32, item: DrawItem3d)`, `items(&self) -> &[(u32, bool, DrawItem3d)]`
  - Default bodies on `Game::view`, `Game::draw`, `Game::draw_3d`, and `Game::ghost_3d`

- [ ] **Step 1: Write failing test `crates/game/tests/draw_3d_api.rs` and append `mod draw_3d_api` to `crates/game/tests/suite/main.rs`**

```rust
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d};
use game::session::Session;
use game::{Color, ConfigError, Game, Inputs, StateHasher, TickCtx};

struct CubeGame;
impl Game for CubeGame {
    type Config = ();
    type State = WorldPos3;
    const NAME: &'static str = "cube_3d";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<WorldPos3, ConfigError> { Ok(WorldPos3::ORIGIN) }
    fn tick(s: &mut WorldPos3, _: &Inputs, _: &mut TickCtx) { *s = s.offset(Vec3Fx::NEG_Z); }
    fn hash(s: &WorldPos3, h: &mut StateHasher) {
        for c in s.chunk { h.write_i32(c); }
        for l in s.local { h.write_fx(l); }
    }
    fn draw_3d(s: &WorldPos3, out: &mut DrawList3d) {
        out.push(1, DrawItem3d::Primitive {
            pose: Pose3d { pos: *s, rot: QuatFx::IDENTITY },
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

### Task 2: `Camera3d`, `PointerMode3d`, `LookTracker`, and `SpatialWorld3d` (`[R3-2]`)

**Files:**
- Create: `crates/game/src/d3/camera.rs`, `crates/game/src/d3/pointer.rs`, `crates/game/src/d3/spatial.rs`
- Modify: `crates/game/src/d3/mod.rs`, `crates/game/src/lib.rs`, `crates/game/src/shell.rs`
- Test: `crates/game/tests/camera_and_pointer_3d.rs`, `crates/game/tests/suite/main.rs`

**Interfaces:**
- Consumes: `WorldPos`, `WorldPos3`, `Vec2Fx`, `Vec3Fx`, `QuatFx`, `Angle`, `Fx`, `Aabb3`, `Ray3`, `Inputs`, `Viewport`
- Produces:
  - `pub enum Projection3d { Perspective { fov_y: Angle, near: Fx, far: Fx }, Orthographic { half_height: Fx, near: Fx, far: Fx } }`
  - `pub struct Camera3d { pub eye: WorldPos3, pub orientation: QuatFx, pub projection: Projection3d, pub viewport: Viewport }` with `look_at(eye: WorldPos3, target: WorldPos3, up: Vec3Fx) -> Camera3d` and `view_plane_ray(&self, plane_pos: WorldPos, max_dist: Fx) -> Option<(WorldPos3, Ray3)>` (returning ray origin in world space plus camera-relative `Ray3`)
  - `pub enum PointerMode3d { ViewPlane, LockedLook }`
  - `pub struct LookTracker` (derives `Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema`) with `hash_into(&self, h: &mut StateHasher)` and `step(&mut self, inputs: &Inputs, slot: usize, captured: bool, stick_turn_per_sec: Angle, tick_rate: u32) -> [i64; 2]` (signed `Angle` deltas `[d_yaw, d_pitch]`)
  - `pub struct SpatialWorld3d` (`ColliderRole3d`, `SpatialShape3d`, `SpatialBody3d`, `Landmark3d`, `NavTri3d`) and `Game::pointer_3d`, `Game::spatial_3d` (with `Shell` suppressing `pointer_3d` to `None` outside `ShellPhase::Playing`)

- [ ] **Step 1: Write failing test `crates/game/tests/camera_and_pointer_3d.rs` and append `mod camera_and_pointer_3d` to `crates/game/tests/suite/main.rs`**

```rust
use fixed::{Angle, Fx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{Camera3d, LookTracker, Projection3d};
use game::{Inputs, MouseInput};

#[test]
fn view_plane_ray_hits_same_world_point_across_aspect_ratios() {
    let cam = Camera3d::look_at(
        WorldPos3::ORIGIN,
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        Vec3Fx::Y,
        Projection3d::Perspective { fov_y: Angle::from_degrees(90), near: Fx::ratio(1, 10), far: Fx::from_int(100) },
    );
    // At fov_y = 90 deg, tan(45 deg) = 1, so target (4, 2, -10) projects to view-plane (4/10, 2/10) on EVERY aspect ratio.
    let plane_pos = WorldPos::from_units(Fx::ratio(2, 5), Fx::ratio(1, 5));
    let (_, ray) = cam.view_plane_ray(plane_pos, Fx::from_int(50)).unwrap();
    let t = Fx::from_int(10).div_sat(Fx::from_int(1).add_sat(Fx::ZERO));
    let _ = t;
    // Ray direction ratio x / -z == 0.4 and y / -z == 0.2 within 2 Q30 steps.
    let [dx, dy, dz] = ray.dir_q30.map(i64::from);
    assert!((dx * 10 - (-dz) * 4).abs() <= 32);
    assert!((dy * 10 - (-dz) * 2).abs() <= 32);
}

#[test]
fn look_tracker_snaps_on_first_captured_tick_and_combines_aim() {
    let mut tracker = LookTracker::default();
    let mut inputs = Inputs {
        mouse: Some(MouseInput { pos: WorldPos::from_units(Fx::from_int(640), Fx::from_int(360)), buttons: 0, wheel: 0 }),
        ..Inputs::default()
    };
    assert_eq!(tracker.step(&inputs, 0, true, Angle::QUARTER_TURN, 60), [0, 0]);
    inputs.mouse.as_mut().unwrap().pos = WorldPos::from_units(Fx::from_int(640) + Fx::ratio(1, 4), Fx::from_int(360));
    let [dyaw, dpitch] = tracker.step(&inputs, 0, true, Angle::QUARTER_TURN, 60);
    assert_eq!(dyaw, i64::from(Angle::QUARTER_TURN.bits()));
    assert_eq!(dpitch, 0);
    // Repeated pos (as in netplay::predict) yields zero delta.
    assert_eq!(tracker.step(&inputs, 0, true, Angle::QUARTER_TURN, 60), [0, 0]);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p game --test game_tests -- camera_and_pointer_3d::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `camera.rs`, `pointer.rs`, `spatial.rs`, and `Shell::pointer_3d`**

In `Camera3d::view_plane_ray`, read `plane_xy = WorldPos::default().delta_to(plane_pos)`; for `Perspective`, compute `half = Angle(fov_y.0 >> 1)`, `tan_half = half.sin().div_sat(half.cos())`, local ray dir `(plane_xy.x.mul_sat(tan_half), plane_xy.y.mul_sat(tan_half), -Fx::ONE)`, rotated by `self.orientation`.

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
- Modify: `crates/render_core/src/lib.rs`
- Test: `crates/render_core/tests/mesh3d_gen.rs`

**Interfaces:**
- Consumes: `game::d3::Primitive3d`, `Fx`
- Produces:
  - `port::Features::{pub d3: bool, pub shadow_maps_3d: bool}` (`CanvasRenderer` keeps both `false`)
  - `#[repr(C)] pub struct Vertex3d { pub pos: [f32; 3], pub normal: [f32; 3], pub uv: [f32; 2], pub tangent: [f32; 4] }` (`bytemuck::Pod, Zeroable`, 48 bytes)
  - `pub struct GeneratedMesh3d { pub vertices: Vec<Vertex3d>, pub indices: Vec<u16> }`
  - `pub fn generate_primitive_mesh(shape: Primitive3d) -> GeneratedMesh3d` (unit dimensions centered at origin, CCW winding, outward unit normals, valid orthonormal tangents, non-overlapping UVs for `Box`, `Sphere` 24x16, `Capsule`, `Cylinder` 24-sided, `Cone`, `Ramp`, `Plane`)

- [ ] **Step 1: Write failing test `crates/render_core/tests/mesh3d_gen.rs`**

```rust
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

Run: `CARGO_INCREMENTAL=0 cargo test -p render_core --test mesh3d_gen`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `port::Features` flags and `mesh3d_gen.rs`**

Keep `mesh3d_gen.rs` under 240 lines using shared ring/lat-long helpers for `Sphere`, `Capsule`, `Cylinder`, and `Cone`.

- [ ] **Step 4: Run tests across `render_core` and `port`**

Run: `CARGO_INCREMENTAL=0 cargo test -p render_core -p port && cargo clippy -p render_core -p port --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/port/src/lib.rs crates/render_core/src/mesh3d_gen.rs crates/render_core/src/lib.rs crates/render_core/tests/mesh3d_gen.rs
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
  - `pub struct Frame3d` (`camera_view_proj: [[f32; 4]; 4]`, `camera_rot: [[f32; 4]; 4]`, `opaque_draws: Vec<Instance3d>`, `transparent_draws: Vec<Instance3d>` sorted back-to-front by camera-space `-z`, `billboards: Vec<BillboardInstance3d>`, `lights: LightsUniform3d`, `env: EnvUniform3d`)
  - `pub fn build_frame_3d(prev: &DrawList3d, curr: &DrawList3d, alpha: f32, aspect: f32) -> Option<Frame3d>`

- [ ] **Step 1: Write failing test `crates/render_core/tests/frame3d_interp.rs`**

```rust
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d, Projection3d};
use render_core::frame3d::build_frame_3d;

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
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p render_core --test frame3d_interp`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `frame3d.rs` and additive `GameFrame` fields**

Compute `camera.eye` first (interpolating `prev.camera` to `curr.camera` in camera-relative fixed-point + float `slerp`), then subtract `curr_cam_eye` via `WorldPos3::delta_raw` before converting `i64` Q48.16 raw deltas (`raw as f64 / 65536.0`, narrowed to `f32` only after subtraction!) so large chunk offsets never hit `f32` precision loss. Update the internal `GameFrame { .. }` constructors inside `crates/render` and `crates/runtime` to pass `prev_3d` and `curr_3d`.

- [ ] **Step 4: Run tests across `render_core`, `port`, and `render`**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render_core -p port && cargo check --workspace`
Expected: PASS; every existing `GameFrame::still` test compiles unchanged.

- [ ] **Step 5: Commit**

```bash
git add crates/render_core/src/frame3d.rs crates/render_core/src/game_frame.rs crates/render_core/src/lib.rs crates/render crates/runtime crates/web crates/render_core/tests/frame3d_interp.rs
git commit -m "[R3-4] Add camera-relative Frame3d interpolation and GameFrame 3D lists"
```

---

### Task 5: Portable `wgpu` 3D Depth Pipeline and Greybox Mesh Rendering (`[R3-5]`)

**Files:**
- Create: `crates/render/src/d3/mod.rs`, `crates/render/src/d3/shaders.wgsl`
- Modify: `crates/render/src/compose.rs`, `crates/render/src/capture.rs`, `crates/render/src/lib.rs`
- Test: `crates/render/tests/d3_primitives_capture.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Frame3d`, `GeneratedMesh3d`, `Gpu`, `render::shader::portable_violations`
- Produces:
  - `pub struct Renderer3d` owning `Depth24Plus` attachment, static primitive vertex/index buffer cache, uniform buffers (camera, lights, material/bone uniforms), and `Opaque`/`Mask`/`Blend` `wgpu::RenderPipeline`s
  - `Capturer::capture_3d(&mut self, list_3d: &DrawList3d, list_2d: &DrawList, size: [u32; 2]) -> anyhow::Result<RgbaImage>`

- [ ] **Step 1: Write failing test `crates/render/tests/d3_primitives_capture.rs` and append `mod d3_primitives_capture` to `crates/render/tests/suite/main.rs`**

Assert: (1) `render::shader::portable_violations` returns empty on `shaders.wgsl` (proving WebGL2 GLSL ES 3.00 portability!); (2) rendering a red box at `z = -4` in front of a larger blue box at `z = -8` shows red at the center pixel `(160, 90)` and blue at the outer ring, *regardless of the push order in `DrawList3d`* (proving hardware `Depth24Plus` occlusion!).

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_primitives_capture::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `Renderer3d` and `d3/shaders.wgsl`**

Keep vertex locations to 4 (`pos`, `normal`, `uv`, `tangent`) + 4 per-instance model matrix rows = 8 total attributes (within WebGL2's 16-attribute limit and Linterna's 8-inter-stage-varying limit). Allocate the `Depth24Plus` texture lazily on the first frame where `frame.has_3d()` is true.

- [ ] **Step 4: Run render tests and clippy**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_primitives_capture:: && cargo clippy -p render --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/render/src/d3 crates/render/src/compose.rs crates/render/src/capture.rs crates/render/src/lib.rs crates/render/tests/d3_primitives_capture.rs crates/render/tests/suite/main.rs
git commit -m "[R3-5] Add portable wgpu Depth24Plus 3D pipeline and greybox rendering"
```

---

### Task 6: Calibrated PBR/Toon Lighting, Sky/Hemisphere, Fog, and AgX Tonemapping (`[R3-6]`)

**Files:**
- Create: `crates/render/src/d3/tonemap.wgsl`
- Modify: `crates/render/src/d3/shaders.wgsl`, `crates/render/src/d3/mod.rs`
- Test: `crates/render/tests/d3_lighting_and_tonemap.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Light3dKind` (1 directional + up to 8 uniform point/spot lights), `Environment3d` (`Sky3d`, `Fog3d`, `Tonemap3d`), `Shading3d` (`Pbr`, `Toon`, `Unlit`)
- Produces:
  - Cook-Torrance GGX direct PBR + hemisphere zenith/nadir ambient + `Shading3d::Toon` stepped diffuse/rim + sky gradient pass at depth `1.0` + exponential distance/height fog + AgX / ACES filmic tonemapping resolve pass

- [ ] **Step 1: Write failing test `crates/render/tests/d3_lighting_and_tonemap.rs` and append `mod d3_lighting_and_tonemap` to `crates/render/tests/suite/main.rs`**

Assert: (1) `tonemap.wgsl` and updated `shaders.wgsl` pass `portable_violations`; (2) changing sphere `roughness` from `32` (`0.125`) to `230` (`0.90`) measurably tightens/widens the directional specular highlight peak luma; (3) sky gradient draws behind opaque geometry without overwriting sphere pixels; (4) high-intensity `intensity = Fx::from_int(8)` light resolves smoothly through AgX without harsh single-channel `[255, 0, 0]` hue clipping; (5) distant box blends toward `Fog3d` colour.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_lighting_and_tonemap::`
Expected: FAIL.

- [ ] **Step 3: Implement PBR/Toon lighting, sky pass, fog, and AgX tonemapper**

Render 3D into `effect_format(&caps)` (`Rgba16Float` where available, `Rgba8Unorm` fallback on unextended WebGL2) and resolve through `tonemap.wgsl` into the sRGB scene target.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_lighting_and_tonemap:: && cargo clippy -p render --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/render/src/d3 crates/render/tests/d3_lighting_and_tonemap.rs crates/render/tests/suite/main.rs
git commit -m "[R3-6] Add GGX PBR/Toon lighting, sky gradient, fog, and AgX tonemapping"
```

---

### Task 7: Directional `Depth24Plus` Shadow Mapping (`[R3-7]`)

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

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_shadows::`
Expected: FAIL.

- [ ] **Step 3: Implement directional shadow map pass and 4-tap PCF sampling**

Use `wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 }` plus world-normal receiver offset to prevent ramp shadow acne across Vulkan/lavapipe, Metal, and WebGL2.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_shadows:: && cargo clippy -p render --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/render/src/d3 crates/render/tests/d3_shadows.rs crates/render/tests/suite/main.rs
git commit -m "[R3-7] Add portable Depth24Plus directional shadow mapping with 4-tap PCF"
```

---

### Task 8: 2.5D `Billboard` Sprites in 3D Space with Depth Cutout and `#normal` Lighting (`[R3-8]`)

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

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_billboard_25d::`
Expected: FAIL.

- [ ] **Step 3: Implement `billboard.wgsl` and 2.5D atlas binding in `Renderer3d`**

Reuse `SpriteRenderer`'s uploaded `atlas_view` (and GL 2D layer fallback where needed), passing `portable_violations`.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_billboard_25d:: && cargo clippy -p render --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/render/src/d3 crates/render/tests/d3_billboard_25d.rs crates/render/tests/suite/main.rs
git commit -m "[R3-8] Add 2.5D depth-tested billboards with cutout shadows and normal maps"
```

---

### Task 9: `TileExtrusion` and `HeightField` 2.5D/3D Terrain Caching (`[R3-9]`)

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

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_tile_extrusion::`
Expected: FAIL.

- [ ] **Step 3: Implement `terrain.rs` mesh builder and `(id, revision)` GPU cache**

Evict stale `(id, revision)` entries unused for 2 consecutive frames so memory stays bounded.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_tile_extrusion:: && cargo clippy -p render --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/game/src/d3/draw.rs crates/render/src/d3 crates/render/tests/d3_tile_extrusion.rs crates/render/tests/suite/main.rs
git commit -m "[R3-9] Add cached 3D TileExtrusion and HeightField terrain rendering"
```

---

### Task 10: 2D `Space::Screen` HUD Composition Over 3D and Diagnostic AOV Captures (`[R3-10]`)

**Files:**
- Create: `crates/render/src/d3/aov.rs`
- Modify: `crates/render/src/compose.rs`, `crates/render/src/capture.rs`
- Test: `crates/render/tests/d3_hud_and_aovs.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `GameFrame`, `SpriteRenderer` (`Space::Screen` batches), `Renderer3d`
- Produces:
  - `pub enum CapturePass3d { Color, Depth, WorldNormal, ObjectId, Wireframe }`
  - `pub struct DepthReadback { pub image: RgbaImage, pub depth_metres: Vec<f32>, pub near: f32, pub far: f32 }`
  - `pub struct IdReadback { pub image: RgbaImage, pub ids: Vec<Option<u32>> }`
  - `Capturer::{capture_pass_3d, capture_depth_3d, capture_ids_3d}` and deterministic `draw_id_to_rgb(id: u32) -> [u8; 3]`
  - Automatic 2D `Space::Screen` HUD/UI/text composition on top of the tonemapped 3D frame in `Composer`

- [ ] **Step 1: Write failing test `crates/render/tests/d3_hud_and_aovs.rs` and append `mod d3_hud_and_aovs` to `crates/render/tests/suite/main.rs`**

Include `empty_3d_list_keeps_2d_capture_byte_identical` (proving zero regression on 2D frames), assert a `Space::Screen` health bar + text label composites crisply above a 3D scene, and assert `capture_ids_3d` and `capture_depth_3d` report exact `Some(42)` and metric distance `4.0 +- 0.02` metres at the front face of box `42`.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_hud_and_aovs::`
Expected: FAIL.

- [ ] **Step 3: Implement 3D+2D HUD composition in `compose.rs` and `d3/aov.rs` diagnostic passes**

Encode `ObjectId` in an unblended `Rgba8Unorm` pass (`id == 0` reserved/encoded via alpha=255 flag so `DrawId(0)` distinguishes cleanly from sky `alpha = 0`), and linear camera-Z depth into `Rgba8Unorm` 24-bit fixed-point `(depth - near) / (far - near)` so `capture_depth_3d` works identically on WebGL2 and headless lavapipe without float readback extensions.

- [ ] **Step 4: Run ALL `render` tests to verify zero 2D regressions**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render && cargo clippy -p render --all-targets -- -D warnings`
Expected: 100% of existing and new `render` tests PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/render/src/d3/aov.rs crates/render/src/compose.rs crates/render/src/capture.rs crates/render/tests/d3_hud_and_aovs.rs crates/render/tests/suite/main.rs
git commit -m "[R3-10] Composite 2D HUD over 3D frames and add Depth/Normal/ObjectId captures"
```

---

### Task 11: Desktop, Mobile, and Web Runner Wiring (`draw_3d` and `PointerMode3d`) (`[R3-11]`)

**Files:**
- Modify: `crates/runtime/src/input/state.rs`, `crates/runtime/src/game_runner.rs`, `crates/runtime/src/screenshot.rs`, `crates/web/src/player.rs`, `crates/linterna/src/lib.rs`
- Test: `crates/runtime/tests/pointer_mode_3d.rs`, `crates/linterna/tests/screenshot_3d.rs`, `crates/linterna/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Game::draw_3d`, `Game::pointer_3d`, `PointerMode3d`, `GameFrame`
- Produces:
  - Double-buffered `DrawList3d` (`prev_3d`, `curr_3d`) in `GameRunner`, `web::Player`, `runtime::screenshot::Screenshots`, and `runtime::clip`
  - `PointerMode3d::ViewPlane` aspect-scaled cursor coordinate conversion and `PointerMode3d::LockedLook` cursor-grab / browser Pointer Lock + touch-drag accumulator feeding `MouseInput.pos`
  - Re-export of `game::d3` in `linterna::d3` and `linterna::prelude::{Camera3d, DrawItem3d, DrawList3d, LookTracker, Material3d, PointerMode3d, Pose3d, Primitive3d, Projection3d, QuatFx, Vec3Fx, WorldPos3}`

- [ ] **Step 1: Write failing tests `crates/runtime/tests/pointer_mode_3d.rs` and `crates/linterna/tests/screenshot_3d.rs` (plus `crates/linterna/tests/suite/main.rs`)**

Assert: (1) `PointerMode3d::ViewPlane` maps cursor pixel `(960, 180)` on a `1280x720` window to `(Fx::ratio(8, 9), Fx::ratio(1, 2))`; (2) `PointerMode3d::LockedLook` accumulates raw mouse deltas across ticks without clamping at window edges and releases cursor grab immediately when a modal `UiTree` opens; (3) `linterna::screenshot::save_png` captures a 3D `Session` headlessly through the public facade.

- [ ] **Step 2: Run tests to verify they fail**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p runtime --test pointer_mode_3d && CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p linterna --test linterna_tests -- screenshot_3d::`
Expected: FAIL.

- [ ] **Step 3: Implement runner `DrawList3d` double-buffering and `PointerMode3d` routing**

Ensure `cargo check -p linterna --no-default-features` and `cargo check -p runtime --no-default-features` both pass cleanly.

- [ ] **Step 4: Run tests across `runtime`, `web`, and `linterna`**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p runtime -p linterna && cargo check -p web --target wasm32-unknown-unknown && cargo check -p linterna --no-default-features`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/runtime crates/web crates/linterna crates/runtime/tests/pointer_mode_3d.rs crates/linterna/tests/screenshot_3d.rs crates/linterna/tests/suite/main.rs
git commit -m "[R3-11] Wire DrawList3d and PointerMode3d across desktop, web, and facade"
```

---

### Task 12: Playable 2.5D Tactics and 3D Arena Samples (`[R3-12]`)

**Files:**
- Create: `crates/samples/src/tactics_25d.rs`, `crates/samples/src/arena_3d.rs`, `crates/samples/src/bin/tactics_25d.rs`, `crates/samples/src/bin/arena_3d.rs`
- Modify: `crates/samples/src/lib.rs`, `crates/samples/Cargo.toml` (`--allow-protected-edits crates/samples/Cargo.toml` for the two `[[bin]]` targets)
- Test: `crates/samples/tests/samples_25d_and_3d.rs`, `crates/samples/tests/suite/main.rs`

**Interfaces:**
- Consumes: `linterna::prelude::*`, `world::TileMap`, `TileExtrusion`, `Billboard`, `LookTracker`, `PointerMode3d`
- Produces:
  - `samples::tactics_25d::Tactics25d`: HD-2D elevated tile battlefield (`TileExtrusion` cliffs + `CylindricalY` cutout `Billboard` units + directional shadows + `PointerMode3d::ViewPlane` tile picking + 2D `Space::Screen` turn HUD)
  - `samples::arena_3d::Arena3d`: First-person greybox 3D arena (`PointerMode3d::LockedLook` + `LookTracker` + ramps/pillars/collectibles + directional/point lights + sky/fog + 2D HUD)

- [ ] **Step 1: Write failing test `crates/samples/tests/samples_25d_and_3d.rs` and append `mod samples_25d_and_3d` to `crates/samples/tests/suite/main.rs`**

Assert both `Tactics25d` and `Arena3d` run 300 deterministic ticks identically across repeated runs (`assert_eq!(play(), play())`), `seek` and `verify` replay hash-for-hash, and `Capturer` renders non-blank, depth-occluded frames for both.

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p samples --test samples_tests -- samples_25d_and_3d::`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `Tactics25d` and `Arena3d` samples**

Note: Game crates depending on `linterna` have a 600-line step allowance (`PROCESS.md` 6.1.1), or split into `R3-12a` (`Tactics25d`) and `R3-12b` (`Arena3d`) if desired so each stays under 300 lines.

- [ ] **Step 4: Run full Track 2 verification**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p samples -p render -p render_core -p game && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check`
Expected: All tests PASS, zero warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/samples docs/LOG.md
git commit -m "[R3-12] Add playable Tactics25d and Arena3d deterministic samples"
```
