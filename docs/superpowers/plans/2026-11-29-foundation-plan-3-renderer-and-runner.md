# Foundation Plan 3: sprite renderer, windowed runner and captures (CPU simulation path)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Render the CPU simulation of Plan 1 in a window at the display rate with one instanced draw, measure frame times, and capture PNGs headlessly, so the horde can be seen, driven and measured.

**Architecture:** A new `render` crate owns the presentation layer (the only place floats touch world data): camera-relative conversion, interpolation between ticks, generated sprites, a `wgpu` instanced sprite pipeline that draws to a window surface or to an offscreen texture, and PNG readback. A new `app` binary owns the windowed runner (`winit` 0.30) and the headless `capture` and `bench-frames` commands. The GPU simulation (Plan 2) later plugs into the same renderer by writing instances on the GPU; this plan uploads instances from the CPU each frame.

**Tech Stack:** `wgpu` 30.0.x (Metal backend on this Mac), `winit` 0.30.13, `pollster`, `bytemuck`, `png`, `rayon`, `clap`, `anyhow`, plus the Plan 1 crates `fixed` and `sim`.

**Spec:** `docs/superpowers/specs/2026-11-29-horde-foundation-design.md`, Sections 5.5 and 5.6.

**Ordering note:** this plan runs after Plan 1 and before Plan 2 (owner wants a demo today; the renderer does not depend on the GPU simulation).

## Global Constraints

- All Plan 1 Global Constraints apply (stable 1.95.0, edition 2024, `#![forbid(unsafe_code)]`, approved dependencies only, tests in `crates/<crate>/tests/`, commit and writing rules, branches `step/F-NN-<name>` off `horde-foundation`, at most 300 changed non-test source lines per step, every step passes `cargo xtask gate`).
- Floats are allowed in `render` and `app`, never in `fixed` or `sim`. Nothing in `render` or `app` writes simulation state.
- `wgpu` features: only those stable and supported on Metal. No subgroups. Texture format for the window surface: the surface's preferred sRGB format. Offscreen format: `Rgba8UnormSrgb`.
- Sprite instances are exactly 16 bytes (`#[repr(C)]`, `bytemuck::Pod`).
- The sim tick rate comes from the scenario; rendering runs at the display rate and interpolates between the last two ticks.
- Frame budget for 120 Hz: 8.33 ms.

## Review Focus

1. Window resize and minimize (zero-size surface) must not panic or stop the simulation; rendering pauses while minimized and resumes on restore. Pinned in Task R5.
2. Entities exactly on chunk boundaries and in negative chunks must render at the right place relative to the camera (no jump of 1024 units). Pinned in Task R1.
3. A frame where several sim ticks are due (the window was stalled) must run at most a capped number of ticks (8) and drop the rest of the backlog rather than spiral. Pinned in Task R5.
4. Capturing at a size larger than the window, or with no window at all, must work. Pinned in Task R4.
5. Zero alive enemies (all dead) must draw only the player without errors. Pinned in Task R3.

---

### Task R1: `render` crate: presentation math and instance packing

**Files:** Create `crates/render/Cargo.toml`, `crates/render/src/lib.rs`, `crates/render/src/present.rs`, `crates/render/src/instance.rs`. Test `crates/render/tests/present.rs`.

**Interfaces:**
- Produces: `pub fn relative_units(p: WorldPos, origin: WorldPos) -> [f32; 2]` (the exact integer `origin.delta_to(p)` raw values, divided by 65536.0; for chunk differences beyond `MAX_CHUNK_DELTA` the result is clamped, which is fine because such sprites are off screen); `pub fn lerp2(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2]`; `#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)] pub struct SpriteInstance { pub pos: [f32; 2], pub packed: u32, pub extra: u32 }` with `pub fn new(pos: [f32; 2], sprite: u8, frame: u8, tint: u8, scale_q4: u8) -> SpriteInstance` (`packed = sprite | frame << 8 | tint << 16 | scale_q4 << 24`; `extra` reserved, 0) and accessors `sprite()`, `frame()`, `tint()`, `scale_q4()`; `pub struct Camera { pub center: WorldPos, pub half_extent_units: [f32; 2] }` with `pub fn fit_arena(r: &Resolved, aspect: f32) -> Camera`, `pub fn follow(player: WorldPos, half_height_units: f32, aspect: f32) -> Camera`, `pub fn contains(&self, rel: [f32; 2], margin: f32) -> bool` (rel is relative to `center`).

- [ ] **Step 1: Write the failing test:** `size_of::<SpriteInstance>() == 16`; `SpriteInstance::new([1.0, 2.0], 3, 4, 5, 16)` round-trips through the accessors; `relative_units` of a position in chunk `[-1, 0]` at local x `1023.5` against an origin in chunk `[0, 0]` at local x `0.5` is `[-1.0, 0.0]`; `lerp2([0.0,0.0],[2.0,4.0],0.25) == [0.5,1.0]`; `fit_arena` on a 2x2-chunk arena with aspect 1.5 contains all four arena corners; `follow(..., 32.0, 1.5)` contains a point 47 units right of the player and not one 49 units right.
- [ ] **Step 2: Run** `cargo test -p render --test present`. Expected: compile error.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p render`; then the gate.
- [ ] **Step 5: Commit** `[F-23] Add the render crate presentation math and sprite instances`.

### Task R2: Generated sprites

**Files:** Create `crates/render/src/sprites.rs`. Test `crates/render/tests/sprites.rs`.

**Interfaces:**
- Produces: `pub const SPRITE_SIZE: u32 = 32;`, `pub const SPRITE_FRAMES: u32 = 4;`, `pub enum SpriteKind { Enemy = 0, Player = 1 }`, `pub fn generate_sprite_layers() -> Vec<[u8; 32 * 32 * 4]>` returning `2 * SPRITE_FRAMES` RGBA layers, layer index `kind * SPRITE_FRAMES + frame`. Enemy: a filled circle of radius 14 px in a warm red with a 2 px darker outline and two eyes whose position shifts by frame (a 4-frame bob); Player: a filled circle of radius 15 px in cyan with a white outline and a pulsing inner ring by frame. Pixels outside the shape have alpha 0; inside alpha 255 (alpha-tested, never blended).

- [ ] **Step 1: Write the failing test:** layer count 8; every layer's centre pixel has alpha 255 and corner pixel alpha 0; enemy and player centre colours differ; frame 0 and frame 1 of the enemy differ in at least one pixel; every alpha is 0 or 255.
- [ ] **Step 2: Run**, expect compile error. **Step 3: Implement.** **Step 4: Run** tests and the gate.
- [ ] **Step 5: Commit** `[F-24] Add generated enemy and player sprites`.

### Task R3: The GPU context and the instanced sprite pipeline, offscreen

**Files:** Create `crates/render/src/gpu.rs`, `crates/render/src/pipeline.rs`, `crates/render/src/shaders/sprite.wgsl`, `crates/render/src/readback.rs`. Test `crates/render/tests/offscreen.rs`.

**Interfaces:**
- Produces: `pub struct Gpu { pub instance: wgpu::Instance, pub adapter: wgpu::Adapter, pub device: wgpu::Device, pub queue: wgpu::Queue }` with `pub fn new_headless() -> anyhow::Result<Gpu>` (high-performance adapter, `pollster::block_on`) and `pub fn adapter_summary(&self) -> String`. `pub struct SpriteRenderer` with `pub fn new(gpu: &Gpu, target_format: wgpu::TextureFormat) -> SpriteRenderer` (uploads the R2 layers as a `D2Array` texture, nearest filtering), `pub fn draw(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, camera: &Camera, instances: &[SpriteInstance], clear: [f64; 4])` (one instanced draw of 6 vertices per instance generated from `vertex_index`, an instance buffer grown by doubling and reused, a uniform buffer holding the camera scale; the fragment shader samples the layer `sprite * 4 + frame` and `discard`s alpha below 0.5; world radius of a sprite is `scale_q4 / 16` units); `pub fn render_offscreen(gpu: &Gpu, renderer: &mut SpriteRenderer, size: [u32; 2], camera: &Camera, instances: &[SpriteInstance]) -> anyhow::Result<RgbaImage>` and `pub struct RgbaImage { pub width: u32, pub height: u32, pub pixels: Vec<u8> }` with `pub fn pixel(&self, x: u32, y: u32) -> [u8; 4]` and `pub fn write_png(&self, path: &Path) -> anyhow::Result<()>` (readback handles the 256-byte row alignment). The background clear colour is `[0.05, 0.05, 0.08, 1.0]`.

- [ ] **Step 1: Write the failing test** (runs on this Mac's GPU): offscreen 256x256, camera centred at the origin with half extent 16x16 units, one enemy instance at `[0,0]` with `scale_q4 = 64` (4 units): the centre pixel is opaque and red-dominant; the corner pixel equals the clear colour (within 2 per channel after sRGB); an empty instance list renders only the clear colour; two renders of the same input give identical pixels; a PNG written to the system temp dir decodes to the same size.
- [ ] **Step 2: Run** `cargo test -p render --test offscreen`, expect compile error. **Step 3: Implement.** **Step 4: Run** tests and the gate.
- [ ] **Step 5: Commit** `[F-25] Add the instanced sprite pipeline with offscreen rendering`.

### Task R4: Building instances from the CPU simulation

**Files:** Create `crates/render/src/from_sim.rs`. Test `crates/render/tests/from_sim.rs`.

**Interfaces:**
- Consumes: `sim::World`, `sim::Horde` (Plan 1 Task 11).
- Produces: `pub fn build_instances(prev: &World, curr: &World, t: f32, camera: &Camera, out: &mut Vec<SpriteInstance>)`: for every alive slot in `curr`, position `lerp2(relative_units(prev pos, camera.center), relative_units(curr pos, camera.center), t)` (if the slot was dead in `prev`, use `curr` only, so respawns do not streak); skip sprites outside `camera.contains(rel, margin = sprite radius)`; frame is `(tick / 8 + id) % 4`; tint 0; `scale_q4` from `enemy.radius` (`radius * 2 * 16` rounded, at least 1). The player is appended last with `SpriteKind::Player`. Built in parallel with `rayon` into per-chunk vectors concatenated in slot order (so output order is deterministic). `out` is cleared and reused.

- [ ] **Step 1: Write the failing test:** a 3-enemy world (one dead) gives 3 instances (2 enemies plus the player last); `t = 0.0` and `t = 1.0` give prev and curr positions; a slot dead in `prev` and alive in `curr` uses curr position at `t = 0.0`; an enemy outside a follow camera is culled; output is identical across two calls and across thread pools of 1 and 8 threads (use `sim::with_thread_count`).
- [ ] **Step 2: Run**, expect compile error. **Step 3: Implement.** **Step 4: Run** tests and the gate.
- [ ] **Step 5: Commit** `[F-26] Build sprite instances from the CPU simulation with interpolation`.

### Task R5: The `app` binary: windowed runner

**Files:** Create `crates/app/Cargo.toml`, `crates/app/src/main.rs`, `crates/app/src/runner.rs`, `crates/app/src/clock.rs`, `crates/app/src/stats.rs`. Test `crates/app/tests/clock.rs`, `crates/app/tests/stats.rs`.

**Interfaces:**
- Produces: CLI `linterna run --scenario <path> [--threads single|multi] [--camera arena|follow] [--uncapped] [--scripted]`. A `winit` 0.30 `ApplicationHandler` creates one window (title `Horde`, initial size 1512x982 logical, resizable) and a surface; `--uncapped` picks `PresentMode::Immediate` if supported, else `Mailbox`, else `Fifo`, and prints which. `pub struct TickClock { tick_rate: u32, accumulator_ns: u64 }` with `pub fn new(tick_rate: u32) -> TickClock` and `pub fn advance(&mut self, elapsed_ns: u64) -> (u32, f32)` returning the number of ticks to run now (at most 8; backlog beyond 8 ticks is dropped) and the interpolation fraction in `[0, 1)`. `pub struct FrameStats` with `pub fn record(&mut self, frame_ns: u64)`, `pub fn summary(&self) -> StatsSummary { median_ns, p99_ns, max_ns, count }` over a rolling window of the last 600 frames (nearest-rank percentiles). Keyboard: WASD or arrow keys move the player (overriding the script while held) unless `--scripted`; `C` toggles the camera; `Space` pauses the simulation; `Escape` closes the window and exits the app's own event loop. Every 30 frames the window title shows `Horde  <alive> alive  frame <median> / <p99> ms  tick <last tick ms> ms  <camera>`. A resize reconfigures the surface; a zero-size window skips rendering without pausing the clock-driven simulation.
- The runner keeps the previous and current `World` (cloned after each tick into a reused buffer) for interpolation.

- [ ] **Step 1: Write the failing tests:** `TickClock::new(60)` advanced by 16,666,667 ns gives 1 tick; by 8,333,333 ns twice gives 0 then 1; by 1 s gives 8 ticks and the backlog is dropped (the next 1 ns advance gives 0); the fraction is in `[0, 1)` always (proptest over random elapsed values). `FrameStats` over 1..=100 ms gives median 50 ms and p99 99 ms; it keeps only the last 600.
- [ ] **Step 2: Run** `cargo test -p app`, expect compile error. **Step 3: Implement** the clock, stats and runner.
- [ ] **Step 4: Run** tests and the gate; then manually run `cargo run --release -p app -- run --scenario scenarios/swarm-100k.json` and record in the LOG that the window opens, the horde chases the player, and the title shows frame times (a screenshot via `linterna capture` from Task R6 is the evidence once it exists).
- [ ] **Step 5: Commit** `[F-27] Add the windowed runner with fixed ticks and interpolation`.

### Task R6: Headless `capture` and `bench-frames`

**Files:** Create `crates/app/src/capture.rs`, `crates/app/src/bench_frames.rs`. Test `crates/app/tests/capture.rs`.

**Interfaces:**
- Produces: `linterna capture --scenario <path> --tick <N> --out <file.png> [--size WxH (default 1920x1080)] [--camera arena|follow] [--threads ...]` simulating headlessly to tick N and writing one PNG, printing JSON `{"tick": N, "hash": "<16 hex>", "path": "...", "alive": n}`; `linterna bench-frames --scenario <path> [--frames 1200] [--warmup 240] [--camera arena|follow] [--threads multi]` opening a borderless full-screen window at native resolution, uncapped present mode, running the normal runner loop, then printing JSON `{"scenario", "frames", "present_mode", "resolution": [w, h], "frame_ns": {"median", "p99", "max"}, "tick_ns": {"median", "p99", "max"}, "sim": "cpu-multi"}` and exiting. `pub fn capture(scenario: &Scenario, tick: u32, size: [u32; 2], camera: CameraMode, threads: Threads) -> anyhow::Result<(RgbaImage, CaptureInfo)>` is the library entry the test uses.

- [ ] **Step 1: Write the failing test:** capturing `crates/sim/tests/data/minimal.json` at tick 30 at 640x360 twice gives identical pixels and the same hash as `sim::run` at tick 30; a 4096x2304 capture (larger than any window) succeeds.
- [ ] **Step 2: Run**, expect compile error. **Step 3: Implement.**
- [ ] **Step 4: Run** tests and the gate. Then run `linterna bench-frames` on `swarm-100k`, `swarm-1m` and `clump-1m` with `--camera arena`, and `linterna capture` of each at tick 600, and paste the JSON into the LOG. These numbers are the first real measurements; quote them only from that output.
- [ ] **Step 5: Commit** `[F-28] Add headless capture and full-screen frame benchmarks`.
