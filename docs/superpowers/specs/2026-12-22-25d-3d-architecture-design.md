# Linterna 2.5D and 3D architecture design

Status: draft for owner approval, 2026-12-22. Branch `docs/25d-3d-design` from `develop` `997ea2b4`. Approach B chosen.

## Intent and why

Linterna is growing from a deterministic 2D engine into a full 2D, 2.5D, and 3D game engine capable of replacing Godot, Unity, and Unreal for games built, tested, and operated 100% by AI agents.

Traditional 3D engines assume a human sitting inside a visual viewport dragging gizmos, sculpting in external GUI tools, and eyeballing lighting or collisions from a mouse-driven camera. When AI agents drive those engines through bolted-on plugins, they suffer from single-camera spatial blindness (floating props, interpenetrating geometry, occluded actors), non-deterministic float physics that prevent exact replay verification, and slow edit-compile-launch loops.

Linterna already has the foundation an agent-native engine needs: tick-for-tick integer determinism, fast headless `Session` execution, `fork` and `seek`, rollback `netplay`, design-by-goals (`goals`), portable `wgpu` rendering, multi-platform ports and builders (macOS, Linux, Web, iOS, Android), and a unified MCP/REPL/library `agent` protocol. Beside it, the sibling project Arcilla (`../render`) already provides safe-Rust, MCP-driven 3D asset creation, rigging, procedural PBR material baking, animation, and Khronos glTF 2.0 `.glb` export.

This design adds 2.5D and full 3D to Linterna by extending the unified `Game` loop with modular, opt-in 3D crates, a portable depth-buffered 3D renderer, a clean-room `.glb` pipeline matched to Arcilla, greybox blockout primitives, and first-class 3D spatial perception and verification tools in `linterna mcp`.

## Goals

- **Full 3D and native 2.5D on one spatial foundation:** Support true 3D games (third-person, first-person, platformers, tactics, vehicle/action, low-poly and stylized PBR) and 2.5D games (HD-2D billboards in 3D worlds, tilted tactics cameras, extruded tile maps, 3D-lit side-scrollers) on the same 3D camera, depth buffer, and lighting pipeline.
- **Zero regression for 2D:** Pure 2D games keep today's `Game`, `DrawList`, `SpriteRenderer`, state hashes, golden captures, compile times, and WASM payload sizes unchanged when 3D features are off.
- **100% float-free 3D simulation:** All 3D gameplay state, transforms, collision, physics, skeletal poses, navigation, and `.glb` simulation extracts use fixed-point and integer arithmetic (`#![forbid(unsafe_code)]`), preserving cross-platform replay parity, rollback netcode (`netplay::sync_test`), `fork`/`seek`, and `goals` search across x86_64, ARM64, and `wasm32-unknown-unknown`.
- **100% AI-agent spatial control:** Give agents fast greybox primitives and declarative `.scene3d.json` level composition (with `JsonSchema` and RFC 6901 pointer overrides), multi-view contact-sheet captures, depth/normal/ID diagnostic passes, pixel and ray picking, occlusion reports, and automated spatial assertions (grounding, clearance, overlap witnesses, nav reachability, camera framing).
- **Seamless Arcilla `.glb` interchange:** Ingest Khronos glTF 2.0 `.glb` files exported by Arcilla (`../render`) with zero axis hacks, preserving baked PBR maps (`base_color`, `normal`, `metallic_roughness`, `emissive`), alpha modes, skinning, TRS animation clips, morph targets, LODs, and semantic extras (`renderForward`, landmarks, equipment sockets, collision tags).
- **Modular crates and trait seams:** Keep heavy 3D subsystems in independent opt-in workspace crates behind Cargo features and backend traits (`Physics3dBackend`, `port::Features`), each building cleanly with `--no-default-features` and landing in gated steps of at most 300 non-test lines.

## Non-goals

- **In-engine 3D sculpting, UV unwrapping, or offline path-traced texture baking:** Arcilla (`../render`) owns high-craft 3D asset authoring and baking over its own MCP server. Linterna provides fast parametric greybox/CSG blockout shapes for level layout and gameplay prototyping, and imports `.glb` for finished art.
- **Human GUI scene editor:** No mouse-driven gizmo editor window will be built. Visual inspection happens through `linterna mcp` captures, diagnostic passes, contact sheets, and live hot-reloaded `.scene3d.json` previews in the runner window.
- **Photoreal AAA ray-tracing hardware requirements:** No hardware RT cores, mesh shaders, or desktop-only DX12/Vulkan lock-in. Every shipped 3D game must run cleanly on the Portable Baseline Tier (macOS Metal, Linux Vulkan and headless lavapipe, iOS, Android, WebGPU, and WebGL2).
- **Open-world planetary streaming in v1:** Chunked `WorldPos3` supports large worlds (`+-2^41` units without precision loss), while background disk/network asset streaming beyond `world::stream` and `content` packs is deferred until a game needs it.

## Anti-goals (failure even if it technically works)

- **Any floating-point instruction influencing `Game::State` or `StateHash`:** Decoding `.glb` bounds, rigs, or animations through host `f32`/`f64` math in simulation crates, or wrapping an external float physics engine in default simulation paths.
- **Single-camera blindness for agents:** Shipping 3D rendering without multi-view contact sheets, depth/ID readback, and machine-checked grounding/overlap queries, forcing agents to guess 3D depth from one 2D PNG.
- **Default programmer-art 3D visuals:** Unlit or uniform-0.5-roughness plastic meshes floating in a black void with no directional shadows, no sky/ground hemisphere ambient, no contact grounding, or raw sRGB clipping instead of filmic tonemapping.
- **Cross-polluting 2D and 3D pipelines:** Forcing 2D games through a depth buffer, or faking 2.5D by extending quadratic 2D `iso_depth_order` instead of using the hardware depth buffer.
- **Monolithic un-gated drops:** Any design that requires >300-line engine steps, mass edits to frozen test files, or unapproved third-party crates.

## Constraints

1. **Process and merge gate (`docs/PROCESS.md`):**
   - Every implementation step changes at most **300 lines** of non-test Rust and WGSL source (600 in game crates) on a `step/<task-id>-s<N>-<short-name>` branch from `develop`, red-then-green, verified on Hetzner via `gogate` (never Modal).
   - Existing `.rs` files under `crates/*/tests/**` and `xtask/tests/**` are immutable unless explicitly authorized by `--allow-protected-edits <path>`.
   - Gate rules (`FLOAT_FREE_CRATES`, `DETERMINISM_CRATES`, new workspace members) take effect only from the remote judge (`develop`), so any gate registration step merges into `develop` with a `GATE_EPOCH` bump *before* the steps that rely on it (PROCESS 6.1h).
   - Every crate with non-empty `default` features must pass `cargo check -p <crate> --no-default-features` on its library and binaries (PROCESS 6.1.9).
2. **Safety and dependencies (`static_checks.rs`, `deny.toml`):**
   - `#![forbid(unsafe_code)]` in every new crate.
   - Zero new third-party dependencies required. The existing `APPROVED` allowlist (`wgpu`, `naga`, `bytemuck`, `png`, `miniz_oxide`, `serde`, `serde_json`, `schemars`, `thiserror`, `anyhow`, `rayon`, `sha2`) covers 3D math, clean-room `.glb` parsing, texture decoding, GPU rendering, and MCP schemas.
3. **Portable shader profile (`render::shader::portable_violations`):**
   - All baseline 3D WGSL shaders must translate cleanly through `naga` to **GLSL ES 3.00** (WebGL2), use at most **8 inter-stage `@location` attributes**, at most **4 bind groups**, avoid storage buffers in the baseline tier, and unpack packed `u32` bytes via bit shifts rather than `unpack4x8unorm` or `textureNumLayers`.

## Approaches considered (chosen: B)

| Approach | Summary | Trade-offs | Decision |
| --- | --- | --- | --- |
| **A. Separate `Game3d` stack** | Keep `Game` 2D-only; add a parallel `Game3d` trait, `Session3d`, and `render3d`. | Zero touch on `game` or `render`, clean 3D-only signatures; but duplicates or wraps `Session`, `Replay`, `Netplay`, `Shell`, `Ui`, `Goals`, `Saves`, `Store`, `runtime`, `web`, and `agent`, and makes 2.5D + 2D HUD mixing awkward. | Rejected |
| **B. Unified `Game` loop + additive 3D pass + modular crates** | Keep one `Game` trait (adding defaults for 2D-only hooks, an additive `draw_3d` pass, and `Game::pointer_3d` + `d3::LookTracker` over existing `MouseInput.pos` and `Inputs::aim`), while placing 3D assets, scene graphs, physics, skinning, and nav in opt-in modular crates behind Cargo features and `port::Features::d3`. | Reuses replays, rollback netplay, `goals`, `ui`, `Shell`, stores, ports, and `linterna mcp` on day one; renders 2.5D and 3D+HUD naturally; zero 3D cost when `d3` is off; leaves `Inputs`, `PlayerInput`, `MouseInput`, and `Space` struct/enum shapes untouched so **zero frozen test files need edits**. Costs a small GPU-free `game::d3` data module. | **Chosen** |
| **C. Everything-is-3D core** | Migrate 2D `WorldPos`, `DrawList`, and `SpriteRenderer` onto one 3D coordinate and depth-buffered render pipeline. | Single spatial model everywhere; but triggers massive `--allow-protected-edits` churn across hundreds of frozen 2D tests and golden captures, adds depth/sorting overhead to pure 2D games, and breaks the simple 2D `port::Canvas` triangle fallback. | Rejected |
| **D. Embedded 3D authoring + runtime monolith** | Fold Arcilla-style SDF sculpting, UV unwrapping, and PBR baking directly into Linterna crates. | Single MCP server for raw modeling and gameplay; but duplicates `../render` (Arcilla), bloats WASM builds and gate compile times, and mixes float-heavy offline baking with deterministic runtime crates. | Rejected |

## Architecture design

### 1. Coordinate system, handedness, and 2.5D mapping

- **3D world and local space:** Right-handed, **`+X` right, `+Y` up, `-Z` forward** (into the screen from an unrotated camera at the origin). Front-facing triangles wind **counter-clockwise (CCW)**. Tangent-space normal maps use **`+R` = +X, `+G` = +Y (OpenGL / glTF convention), `+B` = +Z**.
  - *Why:* Matches Khronos glTF 2.0 camera space (`-Z` forward, `+Y` up) and `wgpu`/OpenGL view conventions directly. Note that Khronos glTF 2.0 (Section 3.4) and Arcilla (`ForwardAxis::PositiveZ` when `renderForward` is omitted) author character and prop meshes facing **`+Z`** at rest; `assets3d` normalizes authored model front (`+Z` default, or explicit `extras.renderForward`) into Linterna's `-Z` local entity forward once at pack/import time so `QuatFx::IDENTITY`, `Camera3d`, and `QuatFx::look_rotation` all share `-Z` forward everywhere at runtime.
- **Units:** 1 world unit (`Fx::ONE`, raw `65536`) is 1 metre in 3D physics (`gravity` default `(0, -9.81, 0)`), spatial audio, and `.glb` vertex positions.
- **Canonical 2D / 2.5D ground-plane bridge:** When a 2D `world::TileMap` or 2D `WorldPos` `(x_2d, y_2d)` is placed into 3D space (for extruded tile maps, heightfields, or 2.5D billboards), 2D `+X` (east/right) maps to **`+X`**, 2D `+Y` (north/up-screen) maps to **`-Z`**, and tile/actor elevation maps to **`+Y`**:
  - `WorldPos::to_3d(elevation: Fx) -> WorldPos3` maps `(x, y)` at `elevation` to `(x, elevation, -y)`.
  - `WorldPos3::ground_2d() -> (WorldPos, Fx)` recovers `((x, -z), y)`.
  - *Why:* `(+X) x (+Y) = +Z` stays right-handed, while an overhead or tilted tactics camera looking north (`-Z`) sees `+X` to the right and `+Y_2d` (`-Z`) up the screen, matching existing 2D `world` pathfinding, raycasts, and Tiled imports without mirroring.

### 2. Fixed-point 3D math (`crates/fixed`)

`crates/fixed` (zero dependencies, already in `FLOAT_FREE_CRATES` and `DETERMINISM_CRATES`) gains five modules:

1. **`Vec3Fx { x: Fx, y: Fx, z: Fx }`:**
   - Wrapping `add`, `sub`, `neg`, `scale` (matching `Vec2Fx`), plus saturating `add_sat`, `sub_sat`, `scale_sat`, `dot_wide(self, other) -> i128` (exact Q32.32 sum in `i128`), `dot(self, other) -> Fx` (`(dot_wide >> 16) as i32` so 3-term sums never overflow `i64`), `cross(self, other) -> Vec3Fx` (intermediate `i128`, saturating to `Fx`), `length_sq_raw(self) -> u128`, `length_raw(self) -> u64`, `length(self) -> Fx` (via `isqrt_u128`, saturating at `Fx(i32::MAX)`), and `normalize_or_zero(self) -> Vec3Fx`.
2. **`WorldPos3 { chunk: [i32; 3], local: [Fx; 3] }`:**
   - Same 1024-unit chunk layout as `WorldPos` (`CHUNK_SHIFT = 26`, `CHUNK_MASK = (1 << 26) - 1`).
   - `rebase`, `offset(Vec3Fx)`, `from_units(Fx, Fx, Fx)`, `delta_to(other) -> Vec3Fx` (clamped to `+-MAX_CHUNK_DELTA` = `+-15` chunks), and `delta_raw(other) -> [i64; 3]` (exact unclamped Q48.16 delta when chunk delta fits in `i32`, for camera-relative projection and long-range raycasts).
3. **`QuatFx { x: i32, y: i32, z: i32, w: i32 }` (Q2.30 fixed-point unit quaternion):**
   - `ONE = 1 << 30` (`1_073_741_824`). Unit quaternion components lie in `[-1, 1]`, so Q2.30 provides 30 bits of precision (matching 32-bit `Angle` and avoiding the cumulative drift Q16.16 suffers in multi-bone chains).
   - **Canonical hemisphere rule:** Every constructor and `normalize` enforces `w > 0` (or when `w == 0`, the first non-zero component of `x, y, z` is positive; `(0, 0, 0, 0)` normalizes to `IDENTITY = (0, 0, 0, ONE)`). Two equivalent 3D rotations therefore have identical bytes, state hashes, and shortest-arc interpolations.
   - Operations: `IDENTITY`, `from_axis_angle(axis: Vec3Fx, angle: Angle)` (normalizes axis; zero axis returns `IDENTITY`), `from_yaw_pitch_roll(yaw: Angle, pitch: Angle, roll: Angle)` (intrinsic `Y` then `X` then `Z`, matching glTF/camera conventions), `mul(self, other) -> QuatFx` (Q4.60 in `i128`, shifted by 30, re-normalized), `conjugate`, `rotate(self, v: Vec3Fx) -> Vec3Fx` (`v + 2w(q_v x v) + 2(q_v x (q_v x v))` in `i128`), `look_rotation(forward: Vec3Fx, up: Vec3Fx) -> QuatFx`, `nlerp(a, b, t: Fx) -> QuatFx`, and `slerp(a, b, t: Fx) -> QuatFx` (integer CORDIC `atan2` + `Angle::sin`, falling back to `nlerp` when `dot > 1 - 2^-12`).
4. **`Affine3`:**
   - 3x3 basis columns `[Vec3Fx; 3]` plus `translation: Vec3Fx`, saturating with `Sat` (`_c` clamp-counting variants matching 2D `Affine`): `IDENTITY`, `from_trs(translation: Vec3Fx, rotation: QuatFx, scale: Vec3Fx)`, `then(child: Affine3) -> Affine3`, `apply(Vec3Fx) -> Vec3Fx`, `apply_vector(Vec3Fx) -> Vec3Fx`, `det_raw`, `inverse() -> Option<Affine3>`.
5. **`Aabb3 { min: Vec3Fx, max: Vec3Fx }`, `Ray3 { origin: Vec3Fx, dir_q30: [i32; 3], max_dist: Fx }`, and `Plane3` / `Frustum3`:**
   - Exact integer slab ray-AABB intersection, AABB overlap and signed clearance per axis, and 6-plane frustum culling in camera-relative `Vec3Fx` space.

### 3. Unified `Game` seam, 3D inputs, and `game::d3` (`crates/game`)

`Game` stays the single trait across the workspace:

- **Ergonomic defaults on `Game`:**
  - `fn view(_state: &Self::State) -> View` gains a default (`View { center: WorldPos::default(), half_height: Fx::from_int(10) }`), and `fn draw(_state: &Self::State, _out: &mut DrawList)` gains an empty default `{}`. Existing 2D games implement both and behave byte-for-byte as before; a pure 3D game implements `draw_3d` (plus optional `draw` for its 2D HUD) without writing dummy 2D methods.
  - `fn draw_3d(_state: &Self::State, _out: &mut d3::DrawList3d) {}` and `fn draw_3d_with(state: &Self::State, _ctx: &progress::DrawCtx, out: &mut d3::DrawList3d) { Self::draw_3d(state, out); }` (`Shell<G>` forwards `draw_3d`, `draw_3d_with`, `spatial_3d`, and `ghost_3d` to `G` while playing).
  - `fn spatial_3d(_state: &Self::State, _out: &mut d3::SpatialWorld3d) {}` (default no-op; plain-data collider, static/dynamic grounding role, named landmark, and walkable nav-triangle report so `agent::Engine` can run `spatial_check` and `pass: "colliders" | "navmesh"` across type-erased `DynSession` without `game` depending on `scene3d`, `physics3d`, or `nav3d`).
  - `fn pointer_3d(_state: &Self::State) -> Option<d3::PointerMode3d> { None }` (declares per tick how pointer/touch input maps into 3D: `None` keeps today's 2D `Game::mouse_space`; `Some(PointerMode3d::ViewPlane { viewport })` records aspect-scaled 3D view-plane coordinates inside `viewport` for unlocked cursor ray-picking; `Some(PointerMode3d::LockedLook)` engages desktop/Web Pointer Lock and touch drag-look, recording monotonic accumulated yaw/pitch turns; `Shell` forces `None` while on the title screen, paused, or ended, and runners suppress `LockedLook` while a modal `Game::ui` dialog is open).
  - `fn ghost_3d(_state: &Self::State) -> Option<WorldPos3> { None }` (for 3D development rewind branch markers).
- **3D look/aim and aspect-safe 3D picking (`Inputs` with zero frozen-test edits):**
  - **`Inputs`, `PlayerInput`, `MouseInput`, and `Space` keep their exact existing fields and variants**, avoiding edits to any frozen test file or `netplay` wire v1 packet layout.
  - **Accumulated 3D look (`PointerMode3d::LockedLook` + `d3::LookTracker`):** When `Game::pointer_3d` returns `Some(PointerMode3d::LockedLook)`, runners engage cursor grab / Pointer Lock and accumulate pointer and touch-drag look motion into a monotonic virtual `WorldPos` stored in `MouseInput.pos` (`1` `Fx::ONE` unit = `1` full turn; moving right increases `pos.x`, which maps to negative right-handed `+Y` yaw so `-Z` rotates toward `+X`). When unlocked or paused into `Shell`, runners preserve the monotonic accumulator unchanged and omit `mouse` while in `LockedLook` (or switch cleanly back on resume without resetting the accumulator), preventing any unpause camera jump. In online play, `NetInputs::pointers[slot]` already transports each player's `MouseInput`. Right gamepad stick deflection continues to populate `Inputs::aim[slot]` unchanged. A pure deterministic helper `d3::LookTracker` stored in `Game::State` computes per-tick signed `[i64; 2]` `Angle` deltas (`[d_yaw, d_pitch]`) from `&Inputs` alone by combining `pos.delta_to(prev_pos)` (snapping on the first seen `MouseInput` sample) with tick-rate-scaled `Inputs::aim[slot]`.
  - **Rollback prediction immunity:** Because `netplay::predict` repeats `pointer.pos` unchanged on predicted frames, `pos.delta_to(prev_pos)` evaluates to `(0, 0)` during packet delay (zero runaway camera spin), and when the true packet arrives, rollback applies the exact accumulated turn with zero lost motion.
  - **Aspect-safe 3D mouse picking (`PointerMode3d::ViewPlane { viewport }`):** When `Game::pointer_3d(state) == Some(PointerMode3d::ViewPlane { viewport })`, the host maps the cursor inside `viewport` into **aspect-scaled view-plane coordinates** stored in `MouseInput.pos` (`chunk = [0, 0]`, `local = [Fx(x_over_half_h), Fx(y_over_half_h)]`, where `y` lies in `[-1, 1]` bottom-to-top and `x` lies in `[-aspect, +aspect]` left-to-right, matching 2D `camera_for_view`). Inside `Game::tick`, `Camera3d::view_plane_ray(pos: WorldPos, max_dist: Fx) -> Option<(WorldPos3, Ray3)>` unprojects both `Perspective` (ray direction offset) and `Orthographic` (ray origin offset across the view plane) deterministically across any window aspect ratio.
- **`game::d3` plain-data draw list (zero GPU dependencies):**
  - Every 3D item is pushed as `(DrawId, snap: bool, DrawItem3d)`, mirroring 2D `DrawList`. `DrawList3d` supports up to four `Camera3d` viewports (`set_camera` for camera 0, `add_camera` for split-screen viewports).
  - **`ModelPack` and `Mesh3dId`:** Mirroring 2D `Atlas` and `SpriteId`, `ModelPack { pub blobs: &'static [&'static [u8]] }` embeds packed `.l3d` bytes and `Mesh3dId { pub pack: &'static ModelPack, pub index: u16 }` carries its pack reference directly inside `DrawItem3d`, so `Renderer3d` lazily decodes and uploads `.l3d` models on first draw across every runner, web player, and headless `Capturer` without runner-specific upload plumbing.
  - **`Camera3d`:** `eye: WorldPos3`, `orientation: QuatFx` (with `Camera3d::look_at(eye, target, up, projection)` helper), `projection: Projection3d` (`Perspective { fov_y: Angle, near: Fx, far: Fx }` or `Orthographic { half_height: Fx, near: Fx, far: Fx }`), `viewport: Viewport` (reusing `game::render::Viewport` for split-screen 3D).
  - **`DrawItem3d`:**
    - `Primitive { pose: Pose3d, scale: Vec3Fx, shape: Primitive3d, material: Material3d, cast_shadows: bool }` where `Primitive3d` covers greybox blockout shapes: `Box`, `Sphere`, `Capsule { half_height: Fx, radius: Fx }`, `Cylinder`, `Cone`, `Ramp`, `Plane`.
    - `Mesh { pose: Pose3d, scale: Vec3Fx, mesh: Mesh3dId, submesh: Option<u16>, material_override: Option<Material3d>, cast_shadows: bool }` for static imported `.glb` meshes.
    - `SkinnedMesh { pose: Pose3d, scale: Vec3Fx, mesh: Mesh3dId, submesh_mask: u64, skin_pose: SkinPoseId, morph_weights: MorphWeightsId, material_override: Option<Material3d>, cast_shadows: bool }` (`submesh_mask` toggles equipment groups and partitioned submeshes; bone matrices and morph weights sit in arena slices on `DrawList3d`).
    - `Billboard { pos: WorldPos3, size: Vec2Fx, mode: BillboardMode, sprite: SpriteId, frame: u16, tint: Color, alpha_mode: AlphaMode3d, cast_shadows: bool }` (`BillboardMode`: `Spherical`, `CylindricalY`, `Fixed(QuatFx)`): **the 2.5D workhorse**, drawing atlas sprites (and `#normal` maps) inside the depth-buffered, 3D-lit world!
    - `HeightField` and `TileExtrusion`: compact references to immutable/cached terrain or extruded 2D `TileMap` chunks so 2.5D tactics and dungeon maps render in 3D without re-uploading static vertices each tick.
    - `Light { kind: Light3dKind, color: Color, intensity: Fx, shadows: bool }` where `Light3dKind` is `Directional { direction: Vec3Fx }`, `Point { pos: WorldPos3, range: Fx }`, or `Spot { pos: WorldPos3, direction: Vec3Fx, range: Fx, inner_cone: Angle, outer_cone: Angle }`.
  - **`Environment3d` (on `DrawList3d` / `RenderPlan`):**
    - `sky: Sky3d` (`Solid(Color)`, `Gradient { zenith: Color, horizon: Color, nadir: Color }` with hemisphere ambient derivation),
    - `ambient_intensity: Fx`,
    - `fog: Option<Fog3d>` (exponential distance + height falloff, inscattering colour),
    - `tonemap: Tonemap3d` (`Agx` default, `Aces`, `None` for strict unlit/palette stylized matching).
  - **`Material3d`:**
    - `Shading3d::Pbr` (`base_color: Color`, `metallic: u8`, `roughness: u8` defaulted to calibrated non-plastic `180/255` ~ `0.7`, `emissive: Rgba`, `emissive_strength: Fx`, `alpha_mode: AlphaMode3d` (`Opaque`, `Mask { cutoff: u8 }`, `Blend`), `double_sided: bool`, `uv_scale: Vec2Fx`, `uv_offset: Vec2Fx`, optional baked texture map set id from `.glb`),
    - `Shading3d::Toon` (stepped diffuse + specular band + optional rim term for stylized 3D and 2.5D games),
    - `Shading3d::Unlit` (for world-space debug overlays, emissive cards, and special VFX).

### 4. Portable 3D rendering and visual craft bar (`crates/port`, `crates/render_core`, `crates/render`)

- **`port::Features` extension:**
  - Gains `pub d3: bool` and `pub shadow_maps_3d: bool` (`Features` is already `#[non_exhaustive]`).
  - `render`'s `wgpu` backend reports `d3: true` on all `wgpu` targets (Metal, Vulkan, lavapipe, WebGPU, WebGL2). `port::CanvasRenderer` (the 2D triangle software fallback) reports `d3: false`.
- **Camera-relative interpolation in `render_core` (`Frame3d`):**
  - Between ticks `prev` and `curr` at wall-clock fraction `t in 0.0..1.0`, `render_core` pairs 3D items by `(DrawId, discriminant)` (and matching `Mesh3dId` / bone count for `SkinnedMesh`) when `!snap`.
  - **Large-world precision without 64-bit GPU shaders:** Every item's `WorldPos3` subtracts `camera.eye` in chunked fixed-point *first* (`delta_raw`), then converts the small camera-relative offset to `f32` metres and `lerp`s by `t`. Even 1,000,000 metres from `(0, 0, 0)`, vertices near the camera have sub-millimetre `f32` precision on WebGL2 and mobile GPUs.
  - Rotations convert `QuatFx` to unit `[f32; 4]` and shortest-arc `nlerp`/`slerp` by `t`.
- **Frame pass order in `crates/render`:**
  When `Frame3d` is empty, `render` executes today's 2D pipeline untouched (zero depth texture allocation, byte-for-byte identical golden captures). When `Frame3d` is active:
  1. **Directional shadow pass:** Renders shadow-casting opaque, alpha-masked, and cutout-billboard items from the primary shadowed directional light into a `Depth24Plus` shadow map (`2048x2048` default, `1024x1024` on `Quality::Reduced`) with slope-scaled depth bias.
  2. **Opaque and `AlphaMode3d::Mask` 3D pass:** Renders into linear HDR/offscreen colour (`Rgba16Float` where supported, `Rgba8UnormSrgb` fallback on constrained GL) + `Depth24Plus` depth attachment (`LessEqual`, depth write ON). Includes greybox primitives (instanced), static `.glb` meshes, GPU-skinned meshes, terrain/tile extrusions, and alpha-cutout 2.5D billboards (so 2.5D sprite actors intersect 3D walls, floors, and props accurately per pixel and receive 3D shadows!).
  3. **Sky pass:** Full-screen triangle at depth `1.0` (`LessEqual`, depth write OFF) drawing the sky gradient and sun disc where no opaque pixel wrote.
  4. **Transparent (`AlphaMode3d::Blend`) 3D pass:** Back-to-front camera-depth-sorted transparent meshes, glass, 3D particles, and soft-alpha billboards (`LessEqual`, depth write OFF, premultiplied alpha).
  5. **Fog and filmic tonemapping resolve:** Applies atmospheric fog and AgX/ACES tonemapping to the sRGB target.
  6. **2D overlay composition:** Runs today's 2D `Space::World` (if non-empty) and `Space::Screen` passes (`Ui`, `Shell`, text, nine-slices, HUD crosshairs, minimaps, captions) directly on top using `wgpu::LoadOp::Load` (`GameFrame::is_legacy()` requires `!self.has_3d()` so 3D frames never take the 2D-only clear shortcut).
- **Portable Baseline vs Deferred GPU Enhancements:**
  - **Portable Baseline Tier (shipped in Tracks 2 to 7 across all `wgpu` backends, including WebGL2 and CI lavapipe):** All WGSL passes `render::shader::portable_violations` (`<= 8` inter-stage locations, `<= 4` bind groups, uniform buffers only). Supports 1 shadowed directional light (`2048x2048` on `Quality::Full`, `1024x1024` on `Quality::Reduced`, 4-tap PCF) + up to 8 point/spot lights per batch via uniform array + hemisphere sky/ground ambient + vertex/baked AO + normal maps + metallic/roughness/emissive maps + GPU skinning up to **64 bones per draw** via uniform `mat4x3` array (`64 * 3` `vec4<f32>` = 3 KiB, well within WebGL2's 16 KiB minimum UBO limit; larger skeletons split submeshes at pack time), with active top-8 morph target deltas blended on the CPU into a cached dynamic base-vertex buffer prior to GPU skinning, and `Wireframe` captures rendered via portable `PrimitiveTopology::LineList` edge index buffers.
  - **Deferred post-Track-7 presentation enhancements (`Quality::Full` on non-GL WebGPU/Metal/Vulkan):** Cascaded directional shadow maps (2 cascades), 64+ clustered point/spot lights, and screen-space contact AO/bloom are explicitly deferred until after Track 7 lands, and will remain presentation-only (never visible to `Game::tick` or `StateHash`).

### 5. Clean-room `.glb` pipeline and Arcilla contract (`crates/assets3d`, `crates/devtools`)

- **Why clean-room:** `gltf` is not in `APPROVED`, and simulation crates forbid floats. Following `devtools::aseprite`, `devtools::skel_import`, and the wire/graph validation architecture proven in `../render/crates/gltf`, `assets3d` parses Khronos glTF 2.0 `.glb` (and embedded/external `.gltf` + `.bin` + PNG textures) in safe Rust using only `serde_json`, `bytemuck`, `png`, and `sha2`.
- **Float-free simulation extraction (`ieee754`):**
  - Binary `FLOAT` (`5126`) accessors and node transforms (both TRS `"translation"`/`"rotation"`/`"scale"` and 16-float column-major 4x4 `"matrix"` arrays, which Arcilla uses on landmark nodes) for simulation data (primitive bounds/collision hulls, skin inverse-bind matrices, animation keyframe times and TRS values, landmark sockets) are read as `u32` little-endian words and decoded into `Fx` (Q16.16) or `QuatFx` (Q2.30) using **pure integer bit-extraction** (sign, 8-bit exponent, 23-bit significand with round-to-nearest ties-to-even; `NaN`/`Inf` rejected with `Asset3dError`). Zero `f32` tokens exist in `assets3d`, so it lives inside `FLOAT_FREE_CRATES` and behaves identically on every CPU and WASM engine.
- **Supported glTF 2.0 + Arcilla subset:**
  - Geometry: `TRIANGLES` primitives packed into a 7-attribute `.l3d` vertex layout (`pos: [f32; 3]`, `normal: [f32; 3]`, `uv0: [f32; 2]`, `tangent: [f32; 4]`, `color_rgba8: u32`, `uv1: [f32; 2]`, `joints_u8x4: u32`, `weights_unorm16x4: [u32; 2]`, binding at most 8 `@location`s per pipeline), plus up to **256 authored morph targets** per mesh (reading `mesh.extras.targetNames` and `POSITION`/`NORMAL`/`TANGENT` delta accessors; at draw time the Portable Baseline Tier CPU-blends the **top 8 highest-weight active morph targets** into a cached base-vertex buffer prior to 64-bone GPU skinning).
  - Materials: `pbrMetallicRoughness` (`baseColorFactor`, `baseColorTexture`, `metallicFactor`, `roughnessFactor`, `metallicRoughnessTexture` where `G` = roughness, `B` = metallic), `normalTexture` (`+Y` up), `occlusionTexture` (`R` = AO), `emissiveFactor`, `emissiveTexture`, `alphaMode` (`OPAQUE`, `MASK`, `BLEND`), `alphaCutoff`, `doubleSided`, `KHR_materials_emissive_strength`, `KHR_materials_unlit`, and `KHR_texture_transform`.
  - **Rest-forward normalization:** Following Khronos glTF 2.0 Section 3.4 and Arcilla's `ForwardAxis::PositiveZ` default, `assets3d` reads `renderForward` (`"+X" | "-X" | "+Z" | "-Z"`) from `asset.extras["renderForward"]` and `scenes[active_scene].extras["renderForward"]` (failing with `Asset3dError` if both are present and disagree, matching Arcilla's own `glb_import.rs`), defaults to `+Z` when absent, and bakes the model-front rotation once at pack/import time into Linterna's `-Z` local entity forward across vertices, normals, tangents, bone bind poses, root animation tracks, colliders, and landmark sockets.
  - **Arcilla wire extras preserved on import:** Node `extras.renderLandmark` (including 16-float column-major `node.matrix` local transforms) and `socket:*` nodes -> named `Socket3d` attachment points on static meshes or bones; multi-mesh skinned character exports (`"character"`, `"character_static"`, and per-equipment-mesh nodes carrying `extras.renderEquipment: { "id", "parts" }` with per-mesh `mesh.extras.targetNames`) unified into `ModelAsset3d` submeshes and `EquipmentSet3d` submesh masks; and node collider conventions (`*-col`, `*-trimesh`, `*-convex`, `*-trigger`, or explicit `extras.linterna.collider`).
  - **Extension policy (`extensionsRequired` vs `extensionsUsed`):** Any unsupported extension in `extensionsRequired` (or unsupported primitive topology/accessor encoding) **fails loudly by name**. Optional extensions listed only in `extensionsUsed` that Arcilla routinely emits alongside baked PBR maps (`KHR_materials_ior`, `KHR_materials_clearcoat`, `KHR_materials_transmission`, `KHR_materials_sheen`, `KHR_lights_punctual`) degrade cleanly to the core `pbrMetallicRoughness` base maps (`KHR_lights_punctual` nodes may optionally import into `.scene3d.json` light definitions) and are reported in `cargo xtask assets` output; `assets.json` `"models"` entries also support an optional `"strict_extensions": true` / `"ignore": [...]` policy mirroring `skel`.
- **Packing (`cargo xtask assets`):**
  - `assets.json` gains an optional `"models"` section. `cargo xtask assets` validates each `.glb`, splits >64-bone skins into <=64-bone submesh partitions, packs embedded PNG textures, precomputes fixed-point AABBs/convex collision hulls/bone trees, emits typed constants into generated `src/models.rs`, and packs a compact deterministic `.l3d` binary blob for fast startup and `content` pack modding.

### 6. Modular simulation crates (`scene3d`, `geom3d`, `physics3d`, `skel3d`, `nav3d`, `audio`)

Every crate below is **opt-in** via Cargo features on `linterna`, `#![forbid(unsafe_code)]`, in `FLOAT_FREE_CRATES`, and independently testable without a window or GPU:

| Crate | Facade feature | Responsibility and interface seam |
| --- | --- | --- |
| `fixed` (extended) | always on | `Vec3Fx`, `WorldPos3`, `QuatFx`, `Affine3`, `Aabb3`, `Ray3`, `Frustum3`, `ieee754_to_fx` / `ieee754_to_q30`. Zero deps. |
| `assets3d` | `d3` (default off until Track 4 stabilizes, then default on) | Runtime `.l3d` / clean-room `.glb` data model (`ModelData`, `MeshAsset`, `MaterialAsset`, `Socket3d`, `ColliderAsset`), deterministic IEEE-754 integer accessor decoder, wire/graph validator. |
| `scene3d` | `d3` | Fixed-point 3D scene graph (`Scene3d`, `Node3dId`, `Transform3d`), `.scene3d.json` prefab and level format (`JsonSchema` + RFC 6901 pointer overrides), greybox CSG blockout builders, socket parenting, `Scene3d::draw(&mut DrawList3d)`. |
| `geom3d` | `physics3d` / `d3` | Float-free 3D convex and triangle intersection kernels: `Sphere`, `Aabb3`, `Box3` (OBB), `Capsule3`, `ConvexHull3`, static `TriMesh3` BVH, `HeightField3`; deterministic GJK-EPA, SAT, raycast, and swept shape-cast with bounded step budgets. |
| `physics3d` | `physics3d` | Mirrors `crates/physics`: **`Physics3dBackend` trait + `physics3d::conformance` suite** first, then Linterna's fixed-point 3D solver: `Dynamic`/`Kinematic`/`Static` bodies, layers/masks, sensors, **3D kinematic character controller** (walkable slope angle, stair step-up height, ground snap, wall slide, moving platform carry), sleeping, CCD, and ball/hinge/slider/fixed joints. Checkpointable and rollback-ready (`HashState` + `Clone` + `Serialize`). |
| `skel3d` | `skel3d` | Mirrors `crates/skel`: fixed-point 3D bone trees (`QuatFx` + `Vec3Fx`), microsecond TRS keyframe timelines, multi-track crossfades and additive layers, **two-bone limb IK and look-at aim/head IK**, frame events, morph target timelines, Arcilla `Socket3d` and `EquipmentGroup` toggles, `Skeleton3d::draw(&mut DrawList3d)` emitting `SkinPoseId` bone matrices. |
| `nav3d` | `nav3d` | Multi-level 3D navigation: voxelized heightfield / walkable `TriMesh3` navmesh builder (handling multi-story floors, bridges, stairs, slope limits, agent radius/height clearance, and explicit jump/drop off-mesh links), deterministic A* + 3D portal funnel string-pulling, and 3D local avoidance steering. |
| `audio` (extended) | `audio` | `TickCtx::emit_at_3d(kind, id, value, pos: WorldPos3)` (recorded in optional `event_positions_3d` on `Session` / `GameReplay`) and `AudioPlayer::handle_event_records_at_3d` computing deterministic distance falloff and stereo azimuth pan relative to listener `(WorldPos3, QuatFx)`. |

### 7. AI-agent 3D authoring, spatial perception, and verification (`crates/agent`)

To let AI agents build, debug, and polish 3D games 100% autonomously over `linterna mcp` and `linterna repl` without a human viewport:

1. **Declarative `.scene3d.json` levels and replay-safe zero-recompile iteration:**
   - A game can load levels and prefabs from `.scene3d.json` files (embedded or via `ContentSet` / `Config`). Each node names a greybox primitive, a `.glb` model id, a light, a camera bookmark, a spawn/landmark, or a child prefab, with fixed-point decimal transforms (`"pos": ["12.5", "0", "-4.25"]`, `"rot_deg": ["0", "90", "0"]` or `"quat"`), material overrides, and collider tags.
   - **Determinism preservation:** Scene data is fixed for the lifetime of a `Session` run (loaded at `open` or `branch` via `Config` / `ContentSet`, never mutated behind `step`), so `Session::seek`, `GameReplay`, `verify`, and `netplay` stay pure functions of `(Config, seed, LaunchContext, ContentSet, Inputs[0..t])`. Over `linterna mcp`, an agent iterates on layouts without recompiling Rust by passing RFC 6901 `sets` overrides at `open` or `branch` (re-simulating recorded inputs to any target tick in milliseconds), and in the desktop dev window file changes hot-reload by restarting or replaying from tick 0 (matching `Play::config_file`).
2. **Upgraded `capture` for 3D multi-view and diagnostic AOVs:**
   - `capture` gains optional fields (omitted by 2D callers, preserving `front_end_parity.rs` compatibility):
     - `camera_3d`: `"active"` (default), a named scene camera bookmark, an explicit `{ "eye": ..., "look_at": ..., "fov_deg": ... }` / `{ "orbit_target": ..., "yaw_deg": ..., "pitch_deg": ..., "distance": ... }`, `{ "frame_ids": [12, 15] }` (auto-frames target AABBs), or **`"sheet_4up"`** (renders a 2x2 contact sheet: `[active_camera, top_ortho, side_ortho, three_quarter]` in a single PNG, modeled directly on Arcilla's multi-view review protocol).
     - `pass`: `"color"` (default), `"depth"` (normalized metric depth PNG + min/max range in response), `"normal"` (world-space RGB normals), `"id"` (distinct deterministic colour per `DrawId`, matching Arcilla's `part_id_rgb`), `"wireframe"`, `"colliders"`, or `"navmesh"`.
3. **`inspect_3d` (pixel picking and visibility/occlusion accounting):**
   - Given a `session`, optional `camera_3d`, `pixels: [[x, y], ...]`, and optional `targets: [DrawId, ...]`:
   - Returns for each pixel: `{ "pixel": [x, y], "hit": { "draw_id": 42, "world_pos": ["3.25", "1.0", "-8.5"], "depth": "9.12", "normal": ["0", "1", "0"] } }` (or `null` on sky).
   - Returns for each target `DrawId`: projected 2D bounding box `[x0, y0, x1, y1]`, total projected pixels before depth test, frontmost visible pixels after depth test, `visible_fraction`, and top blocking `DrawId`s (modeled on Arcilla's `visual_inspect` so an agent immediately knows *why* an object isn't visible).
4. **`spatial_check` (automated geometric and physical sanity assertions):**
   - Evaluates a session's current 3D scene/physics state against agent-specified or standard rules and returns structured pass/fail witnesses in exact world coordinates:
     - `grounding`: checks whether specified dynamic/prop IDs rest within `[min_clearance, max_clearance]` along `-Y` of supporting geometry (catches floating props and floor-sinking feet immediately).
     - `intersections`: reports unexpected solid AABB / convex / collider penetrations above a tolerance, with penetration depth and world witness point.
     - `reachability`: checks `nav3d` path existence and minimum corridor width/ceiling height between landmark pairs (e.g., player spawn to exit/objective).
     - `framing`: checks that listed IDs lie inside the active camera frustum with at least `min_visible_fraction` unoccluded pixels.

## Phased sub-project roadmap

Each track below is a self-contained sub-project that gets its own contract (when introducing new cross-crate rules) and its own `docs/superpowers/plans/YYYY-MM-DD-<track>.md` implementation plan of <=300-line gated steps. Every track ends with working, headless-tested, agent-playable software on `develop`:

| Track | Scope | Deliverable milestone | Est. gated steps |
| --- | --- | --- | --- |
| **Track 1: `fixed` 3D math, spatial primitives, and float-free gate registration** | `D3-G` registering all six new 3D simulation crates (`scene3d`, `assets3d`, `geom3d`, `physics3d`, `skel3d`, `nav3d`) in `FLOAT_FREE_CRATES` + `D3-G2` `GATE_EPOCH` bump; `Vec3Fx`, `WorldPos3` + 2D ground bridge, `QuatFx` (Q2.30 + canonical sign + `slerp`), `Affine3`, `Aabb3`, `Ray3`, `Frustum3`, `ieee754` exact integer decoder. | 100% float-free 3D math foundation in `crates/fixed` and pre-registered float-free gate enforcement for Tracks 3 to 7. | 9 steps |
| **Track 2: 2.5D and 3D renderer core (`game::d3`, `render_core`, `render`, `port`)** | `Game::draw_3d`, `Game::pointer_3d` + `LookTracker`, `Camera3d`, `Frame3d` camera-relative interpolation, `Depth24Plus` pipeline, greybox primitives, **2.5D `Billboard` sprites and `TileExtrusion`**, directional shadow map + point/spot lights, sky/fog, AgX tonemapping, 2D HUD composition, diagnostic AOV readbacks (`Depth`, `Normal`, `ObjectId`). | Playable 2.5D tactics/dungeon demo and greybox 3D arena sample in `samples`, verified on Metal/lavapipe/WebGL2 with headless PNG captures. | 14 to 18 steps |
| **Track 3: Agent 3D spatial control and `.scene3d.json` (`scene3d`, `agent`)** | `crates/scene3d` node hierarchy + `.scene3d.json` prefabs/levels + RFC 6901 overrides, `capture` 4-up contact sheets and `camera_3d`/`pass` options, `inspect_3d` pixel picking and occlusion reports, `spatial_check` (grounding, intersections, framing). | An AI agent over `linterna mcp` builds, inspects from 4 angles, diagnoses floating/overlapping props, and verifies a 3D greybox level end-to-end. | 10 to 12 steps |
| **Track 4: Clean-room `.glb` pipeline and PBR (`assets3d`, `devtools`, `render`)** | `crates/assets3d` clean-room `.glb` parser/validator (float-free sim extract + GPU vertex/texture buffers), `cargo xtask assets` `"models"` packing + >64-bone submesh splitting, textured metallic-roughness PBR + normal/AO/emissive maps + `Toon` mode, Arcilla `GlbLandmark` sockets and `GlbEquipment` groups. | End-to-end pipeline: export a textured PBR environment and prop set from Arcilla (`../render`), pack with `cargo xtask assets`, and render in Linterna with matching appearance. | 12 to 15 steps |
| **Track 5: 3D collision and physics (`geom3d`, `physics3d`)** | `crates/geom3d` kernels (sphere, OBB, capsule, convex hull, static `TriMesh3` BVH, `HeightField3`, GJK-EPA/SAT, ray/shape casts) + `crates/physics3d` (`Physics3dBackend` trait, conformance suite, fixed-point 3D rigid-body solver, **3D kinematic character controller** with slopes/stairs/ground-snap, joints, sleeping, CCD) + `spatial_check` collider overlap integration. | Playable 3D platformer/action sample with deterministic replays, `fork`/`seek`, and 2-player rollback `netplay::sync_test` parity. | 16 to 22 steps |
| **Track 6: 3D skeletal and morph animation (`skel3d`, `render`)** | `crates/skel3d` fixed-point 3D bone trees from `.glb`, microsecond TRS clip playback, crossfade/additive tracks, two-bone limb IK and look-at IK, morph target blending, `Socket3d` attachment following, portable 64-bone uniform GPU vertex skinning. | Animated, IK-grounded Arcilla character `.glb` running, aiming, equipping items on sockets, and fighting inside the Track 5 3D sample with deterministic hitbox queries. | 12 to 15 steps |
| **Track 7: 3D navigation and spatial audio (`nav3d`, `audio`)** | `crates/nav3d` multi-layer walkable `TriMesh3`/heightfield navmesh builder (stairs, bridges, off-mesh links), A* + 3D funnel pathfinding, 3D crowd steering, `spatial_check` reachability, and deterministic 3D positional audio in `crates/audio`. | AI bots and `goals` playtesters autonomously navigating multi-story 3D levels with spatialized sound. | 8 to 11 steps |

## Decided by the owner

- **Target scope:** Full 3D (plus 2.5D) capable of replacing Godot, Unity, and Unreal, controlled 100% by AI agents.
- **Architectural approach:** Approach B (unified `Game` loop with an additive 3D pass and modular opt-in workspace crates and trait interfaces).
- **Workflow and gating:** Preserve Linterna's small, iterative, gated step workflow (<=300 changed non-test lines per step, TDD red-then-green, Hetzner `gogate` verification).
- **Asset pipeline relationship:** Pair with `../render` (Arcilla) generating `.glb` assets, while giving agents the spatial control and blockout tools inside Linterna that research and Arcilla show are most effective.

## Our calls (for owner review)

- **Coordinate and `.glb` rest-forward convention:** Right-handed `+X` right, `+Y` up, `-Z` forward at runtime (CCW front faces, `+Y`-up normal maps), with 2D `(x, y)` mapping to 3D `(x, elevation, -y)`. Because glTF 2.0 Section 3.4 and Arcilla (`ForwardAxis::PositiveZ`) author models facing `+Z` when `renderForward` is omitted, `assets3d` bakes the model-front rotation (`+Z` default or explicit `extras.renderForward`) into `-Z` local forward once at pack/import time.
- **3D input with zero frozen-test edits:** Keep `Inputs`, `PlayerInput`, `MouseInput`, and `Space` fields/variants unchanged; add `Game::pointer_3d(&Self::State) -> Option<PointerMode3d>` (`ViewPlane` storing aspect-scaled view-plane coordinates in `MouseInput.pos` for `Camera3d::view_plane_ray`, and `LockedLook` storing accumulated pointer-lock / touch-drag turns in `MouseInput.pos`, paired with `d3::LookTracker` + existing `Inputs::aim` and `NetInputs::pointers` so rollback prediction never spins and `netplay` wire v1 works untouched).
- **Type-erased agent spatial inspection (`Game::spatial_3d`):** Add an optional `Game::spatial_3d(&Self::State, &mut SpatialWorld3d)` hook in `game::d3` (mirroring `Game::ui`, populated by 1-line helpers on `scene3d`, `physics3d`, and `nav3d`) so `linterna mcp`'s `spatial_check` and `colliders`/`navmesh` passes work through `DynSession` with zero per-game registry boilerplate.
- **Replay-safe `.scene3d.json` overrides:** Apply `.scene3d.json` overrides at `open` and `branch` (and dev hot-reload from tick 0) rather than mutating scenes mid-`step`, keeping `seek` and `GameReplay` 100% deterministic.
- **Arcilla `.glb` compatibility:** Support up to 256 authored morph targets per mesh (evaluating the top 8 active weights per draw in the Portable Baseline Tier), accept morph `TANGENT` deltas, fail hard on unknown `extensionsRequired`, and gracefully degrade Arcilla's optional `extensionsUsed` (`KHR_materials_ior`, `clearcoat`, `transmission`, `sheen`, `KHR_lights_punctual`, `TEXCOORD_1`) to their baked `pbrMetallicRoughness` base maps.
- **3D rotation type:** `QuatFx` in Q2.30 (`i32` components, `1 << 30` = 1.0) with a canonical `w >= 0` hemisphere rule in `crates/fixed`, rather than Q16.16 quaternions or Euler-only transforms, for drift-free bone chains and unique state hashes.
- **Large-world rendering:** `WorldPos3` reuses 1024-unit fixed-point chunks, and `render_core` subtracts `camera.eye` in fixed-point before `f32` conversion so WebGL2 and mobile GPUs never suffer far-from-origin vertex jitter.
- **Zero new external crates:** Build `.glb` parsing (`assets3d`), 3D collision/physics (`geom3d`, `physics3d`), 3D animation (`skel3d`), and 3D nav (`nav3d`) clean-room on existing `APPROVED` crates, decoding `.glb` simulation floats via pure integer IEEE-754 bit operations so `FLOAT_FREE_CRATES` holds with zero exceptions.
- **Portable Baseline GPU Tier:** Keep all Tracks 2 to 7 3D WGSL within `naga` GLSL ES 3.00 (WebGL2) limits (uniform light arrays, 64-bone uniform skinning with pack-time submesh splitting, `Depth24Plus` shadow map at `2048` on `Quality::Full` and `1024` on `Quality::Reduced`, AgX filmic tonemapping), deferring non-GL cascaded shadows, clustered lights, and SSAO until after Track 7.
- **First implementation plan after approval:** Start immediately with Track 1 (`crates/fixed` 3D math and spatial primitives), followed by Track 2 (2.5D/3D renderer core) and Track 3 (Agent 3D spatial control).

## Left to the builder (per-track plans)

- Exact module file splits inside each crate to keep every step comfortably under the 300-line gate cap.
- Exact WGSL uniform struct packing and bind-group slot indices inside `crates/render`, subject to the portable shader profile (`<= 8` locations, `<= 4` bind groups, 16-byte WebGL2 std140 alignment).
- Exact integer CORDIC / polynomial table constants for `QuatFx::slerp`, provided error stays bounded (`<= 4` Q16.16 ulps on rotated unit vectors) and proptests verify cross-target determinism.
- Exact BVH leaf size and solver iteration defaults in `geom3d` / `physics3d`, tuned against headless native and WASM tick benchmarks.
