# Horde benchmark and engine foundation: design

Date: 2026-11-29. Owner: Aaron. Status: draft for owner approval.

## 1. Intent

We are building our own game engine in Rust to replace Godot for 2D (and later 3D) games. Two things set it apart:

1. **It is the fastest engine we can build, using the least computer resources.** It must simulate and render a "ridiculous" number of sprites and enemies at once.
2. **It is AI-first.** AI agents (through MCP, a CLI and the library) are its primary users. It has no editor UI. Everything an agent needs is text, schemas, structured queries and on-demand images.

This first milestone is the **horde benchmark**: a program that simulates and renders 100,000 to 10,000,000 enemies chasing a player. It proves the core performance claim and the determinism claim before anything else is built. The owner chose to build it as the real foundation of the engine, not a throwaway, and at the same level of quality as the owner's Hamper project (`../macOS apps/Hamper`, see `tools/parity/gate.py` and `docs/parity/PLAN.md` there). The owner's standing instruction is to optimize for the best product and ignore implementation complexity.

## 2. Goals, non-goals, anti-goals

### Goals

1. Simulate and render as many enemies as possible on this Mac, measured at 100k, 1M and 10M, and report the largest count that fits in one 120 Hz frame (8.33 ms).
2. The simulation is **bit-identical** across a single-threaded CPU run, a multithreaded CPU run and a GPU run, every tick, for every scenario.
3. Every run is reproducible from a scenario file, a seed and an input log, and any past tick can be re-simulated and re-rendered.
4. An agent can drive and observe the program without a human: run, pause, step, hash, query aggregates, capture screenshots and keyframe grids, and pick the entity under a pixel, through both a CLI and an MCP server that share one command set.
5. A one-command merge gate, modelled on Hamper's, decides when any change is done.
6. The crates built here are the engine's real crates. Nothing is written to be thrown away.

### Non-goals for this milestone

- Platforms other than this Mac (no iOS, Android, Windows or web builds yet). Everything still goes through `wgpu` and `winit`, so nothing here may assume Metal beyond what `wgpu` exposes.
- A general ECS for rich entities. The benchmark has one player and the horde. The simulation API must leave room for an ECS later (Section 5.3), but none is built now.
- Audio, game UI, asset pipeline, networking, scripting, physics beyond circles, art. Sprites are generated in code.
- 3D.

### Anti-goals (these would make the milestone a failure even if the numbers look good)

- **Any nondeterminism in simulation state**, however rare, or determinism that holds only because of a lucky schedule.
- **Numbers that are not reproducible** by rerunning the gate on the same commit.
- **Tuning to the benchmark.** No code may mention a scenario name, a seed or a scenario-specific constant. Rules must be general (the same rule as Hamper's PLAN.md 0.2 item 10).
- **Throwaway shortcuts** that the next milestone would have to rip out (for example, hard-coding a single world chunk, or floats in simulation state "for now").
- **A CPU path that is only a test fixture.** The CPU simulation is a real runtime path (it will be the fallback where compute shaders are missing, such as WebGL2) and must be fast in its own right.

## 3. Constraints

- **Machine:** one Apple M4 Pro MacBook Pro (14 CPU cores, 20 GPU cores, 24 GB unified memory, Metal 4, built-in 3024x1964 display at 120 Hz), macOS 27.0.1. All tests and measurements run here.
- **Toolchain:** stable Rust only (1.95.0 is installed). No nightly features, so every build is reproducible. Edition 2024.
- **GPU:** `wgpu` 30.x (30.0.2 is current), pinned exactly in `Cargo.lock`. WGSL shaders only. Use only features `wgpu` marks stable and supported on Metal. No subgroup operations in this milestone (Safari on the web does not have them, and every kernel would need a fallback anyway); this can be revisited as a measured optimization later.
- **Windowing:** `winit`, latest stable 0.30.x line (0.31 is in beta; do not use a beta).
- **Repository:** `$HOME/code/game-engine`, git, with `main` and `develop`. Work branches come off `develop`; integration back into `develop` is by pull request. Never work on `main`. Worktrees go under `.worktrees/`.
- **Writing style everywhere** (code comments, commit messages, docs, LOG): no em dashes, no emojis, no hard-wrapped paragraphs.
- **Safety rules from the owner's global instructions apply to every agent:** never kill the terminal, never use `pkill`/`killall` or pattern-matched PIDs, stop only PIDs recorded from `$!`, never send keystrokes or quit apps you did not launch.

## 4. Approaches considered

### 4.1 Foundation or throwaway (owner chose: foundation)

- **Foundation:** real crates, tests and the gate from the start; slower to the first number, nothing rewritten. **Chosen.**
- **Throwaway:** one quick program for raw numbers in days, then a rebuild.

### 4.2 How horde behavior runs identically on CPU and GPU (owner chose: A)

- **A. Two implementations, proven equal by the gate.** Each horde kernel is written in WGSL and as a Rust reference. The gate requires bit-identical state hashes every tick. Stable tooling, an independent oracle that catches logic bugs (like Hamper's difftest), and WGSL is what the web needs anyway. Cost: each horde behavior is written twice; acceptable because horde behaviors are deliberately simple and uniform. **Chosen.**
- **B. One Rust source compiled to the GPU with `rust-gpu`.** Ideal in principle, but its latest release is v0.10.0-alpha.1 (April 2026), pinned to nightly and not production-ready. Rejected for now; the kernel boundary (Section 5.4) keeps it possible later.
- **C. Our own behavior language compiled to both.** One source and stable, but a language no AI model knows, which works against AI-first. Rejected.

### 4.3 ECS (my call, owner did not object)

Own our ECS when it is needed instead of using `bevy_ecs`: Bevy's parallel scheduler gives no guaranteed system order and its API breaks every few months, while owning it gives determinism by construction and schema export. Not built in this milestone.

## 5. The design

### 5.1 Workspace layout

A Cargo workspace. Crate names below are working names (left to the builder to refine); the boundaries are the design.

| Crate | Role |
|---|---|
| `fixed` | Fixed-point types, chunked world coordinates, deterministic integer math (sqrt, trig, normalize), the counter-based random function, the state hash function. No dependencies. Every function has a WGSL twin (Section 5.4). |
| `sim` | The deterministic simulation: world state, scenario loading, the tick, the CPU reference horde kernels (single-threaded and multithreaded), the spatial grid, collision, snapshots. Depends on `fixed`. No GPU code. |
| `gpu_sim` | The GPU simulation: WGSL kernels, buffers, the deterministic sort, the GPU state hash. Implements the same tick contract as `sim`. |
| `render` | The presentation layer and the sprite renderer: interpolation, instanced drawing, the entity-ID pass, offscreen rendering, camera. The only place floats touch world data. |
| `observe` | Agent observation: aggregate queries, screenshots, keyframe grids, overlays, picking. |
| `replay` | Scenario plus seed plus input log; record, play, verify, and find the first diverging tick between two runs. |
| `api` | The command set (Section 5.8) and its JSON schemas, used by both the CLI and the MCP server. |
| `app` (binary) | The CLI, the windowed runner, headless mode and the MCP stdio server. |
| `xtask` | The gate, the scorecard, the fuzz job and other project tooling (`cargo xtask ...`). |

Every crate starts with `#![forbid(unsafe_code)]`. A crate may drop it only with owner approval, recorded in the LOG, and then runs under Miri in the gate.

### 5.2 Numbers and coordinates

- **Simulation state uses integers only.** No `f32`/`f64` anywhere in `fixed`, `sim` or the simulation half of `gpu_sim`. A lint in the gate (Section 6, check 4) enforces this by rejecting float types and float literals in those crates.
- **Scalars:** Q16.16 fixed point in `i32` (range about plus or minus 32,768 units, precision 1/65,536). WGSL on the web has no 64-bit integers, so nothing may depend on `i64` in shader code. Rust reference code may use `i64` only for intermediate products where the WGSL twin computes the same result another way (for example a 32x32 to 64 multiply done as 16-bit halves); the property tests prove the two agree.
- **World positions:** a chunk coordinate (`i32` x, `i32` y) plus a Q16.16 position local to the chunk. Chunk size is a power of two in world units, chosen by the builder, small enough that local positions plus one tick of maximum velocity never overflow. Entities crossing a chunk edge are re-based in the same tick, by the same rule on CPU and GPU. Benchmark arenas must span several chunks so this path is exercised every run.
- **Semantics match WGSL exactly.** Integer arithmetic in reference code goes through helper functions that reproduce WGSL behavior: wrapping add, subtract and multiply; division truncating toward zero; division by zero returning the WGSL-defined result (not panicking); shifts with the amount masked to the bit width; no saturating arithmetic in any accumulation. These helpers live in `fixed` and are the only arithmetic `sim` uses on state.
- **Order-independent accumulation.** Any value summed across many entities (forces from neighbors, the state hash) uses wrapping integer addition only, so the result does not depend on the order threads run in. Inputs are bounded (Section 5.3) so sums stay in range.
- **Random numbers** are counter-based: `rand(seed, tick, entity_id, stream)` is a pure integer hash. There is no mutable random state, so CPU and GPU produce the same values regardless of thread order.
- **Trig and square root** are deterministic integer implementations (lookup table, CORDIC or Newton iteration: the builder's choice), with WGSL twins.

### 5.3 The simulation

- **Fixed tick.** The simulation advances in fixed ticks, 60 per second by default (configurable per scenario). Rendering runs at the display rate and interpolates between the last two ticks in the presentation layer. The tick rate never depends on frame rate.
- **Double-buffered state.** A tick reads only the previous state and writes only the next state. No kernel updates in place, so the execution order of threads or CPU tasks cannot change the result.
- **The player** is a single entity in plain `sim` structs (no ECS). It moves from the input log; in benchmark scenarios the input log is a scripted path, so runs are reproducible without a human. In the interactive runner, keyboard input is recorded into an input log.
- **The horde** is a fixed-capacity pool of structure-of-arrays storage (each field in its own array): position (chunk plus local), velocity, health, a state word (alive flag, animation frame, variant), all integers. Capacity is set by the scenario. Dead slots stay in place with the alive flag cleared; respawning reuses the same slot, decided by a pure function of seed, tick and slot. Nothing is compacted, so no order-dependent free lists exist.
- **Horde behavior** for the benchmark, each step a kernel with a CPU twin:
  1. Bin: compute each alive entity's grid cell.
  2. Sort: order entities by the key (cell, entity id). This is a total order, so any correct sort, on any hardware, produces the same output. The GPU sort must be portable: no forward-progress assumptions between workgroups (no decoupled look-back), no subgroups.
  3. Cell ranges: the start and end of each cell's run in the sorted order.
  4. Steer: seek the player (normalized with the integer normalize), plus separation from neighbors in the 3x3 surrounding cells, considering at most K neighbors per entity in sorted order (K set by the scenario). The cap bounds the cost when the horde clumps around the player (all of them chase it, so this is the common case, not an edge case) and bounds force sums so they stay in range.
  5. Integrate: apply velocity with a maximum speed, keep inside arena bounds, re-base across chunks.
  6. Interact: enemies touching the player deal damage; the player's aura damages enemies in range; dead enemies respawn after a delay at a seeded position. This gives deaths and respawns every tick (churn), which the benchmark needs to exercise.
- **The state hash.** Each tick produces a 64-bit hash of the whole world (player and every horde slot, alive or dead), computed as two 32-bit lanes: each slot's fields are mixed with its id by a fixed integer hash, and slot hashes are combined by wrapping addition, so the hash does not depend on order. CPU and GPU compute it with the same function. The tick contract returns this hash every tick; checking it costs one small read-back.
- **Snapshots** of full state every N ticks (N set per run) make seeking to any tick fast: restore the nearest earlier snapshot and simulate forward.
- **Room for the ECS later:** the player and horde storage sit behind a world type with a clear boundary, so a rich-entity ECS can be added beside the horde pools without changing the kernels.

### 5.4 CPU and GPU twins

- Each horde kernel exists as a WGSL compute shader in `gpu_sim` and as a Rust function in `sim`, with the same name, the same inputs and the same outputs, documented side by side.
- Every `fixed` function used by a kernel has a WGSL twin in a shared WGSL module. A test runs each pair over generated inputs on the GPU and the CPU and requires identical output (Section 6, check 7).
- The CPU path runs single-threaded or multithreaded with `rayon`. Because state is double-buffered and accumulation is order-independent, both must give identical results.
- The boundary between "tick contract" and "kernel implementation" is a trait (or equivalent) in `sim`, implemented by the CPU path and by `gpu_sim`. A later `rust-gpu` implementation would be a third implementation of the same contract.

### 5.5 Rendering

- **The presentation layer** converts integer state to floats relative to the camera (so precision never depends on distance from the world origin), interpolates between ticks, and drives animation. Nothing it computes feeds back into the simulation, and none of it is in the state hash.
- **GPU-resident data.** With the GPU simulation, horde state never leaves the GPU. A compute pass writes a packed per-sprite instance (target 16 bytes: position, rotation or frame, variant, tint, packed with 16-bit values where precision allows) straight from simulation buffers.
- **One instanced draw** for the whole horde from a texture array of generated sprites. Alpha-tested (not blended) sprites, so no depth sorting is needed.
- **Culling** of off-screen sprites on the GPU before drawing, with an indirect draw.
- **The entity-ID pass:** an optional render pass that writes the entity id (u32) of each pixel to an offscreen target, used by picking and annotated captures. It costs nothing when not requested.
- **Offscreen rendering** to a texture of any size, for headless captures with no window.
- **Present mode:** vsync (FIFO) for interactive use. Benchmarks measure with the lowest-latency mode `wgpu` offers on Metal so frame time is not capped at the refresh interval, and report which mode was used.
- **With the CPU simulation,** state is uploaded each frame. This path is measured too, since it is the future fallback runtime.

### 5.6 Measurement

- **CPU time** per frame and per tick from a monotonic clock. **GPU time** from `wgpu` timestamp queries where the Metal backend supports them; where it does not (for example timestamps inside passes on Apple GPUs), measure at pass or encoder boundaries and say so in the report.
- **Frame time** is reported as median, 99th percentile and maximum over a fixed number of frames after a fixed warm-up.
- **Peak memory:** process peak resident memory plus `wgpu` buffer and texture totals the engine allocated.
- **The measured frame (owner approved):** a full-screen window at the native 3024x1964 resolution. The headline numbers use a camera that shows the whole arena, so every alive enemy is drawn; a player-following camera (most of the horde culled) is measured and reported alongside. A frame is judged by what the player experiences: its 99th percentile frame time against 8.33 ms. The engine may spread one simulation tick's work across frames (pipelining) if that keeps frames smooth; how a tick is scheduled is an implementation choice, the frame time is the requirement.
- **Max entities in budget:** for each scenario family, the largest capacity (searched by doubling, then bisection) whose 99th percentile frame time stays at or below 8.33 ms.
- **Conditions,** recorded in every report: on mains power, Low Power Mode off, display brightness and other apps as found (the report records the frontmost apps), parent and candidate runs interleaved so drift and heat affect both equally.

### 5.7 Scenarios

Scenarios are JSON files validated against a schema generated from the Rust types (`schemars`). A scenario sets the arena, chunk layout, capacity, spawn pattern, behavior parameters (speeds, K, aura radius, respawn delay), tick rate, tick count, seed and the input log for the player.

- **Tuning set** (agents may study and optimize against these): `swarm-100k`, `swarm-1m`, `swarm-10m`, `clump-1m` (all enemies spawn near the player, the worst density case).
- **Held-out set** (run by the gate, never used for tuning, never opened while working on a step): `churn-2m` (very short respawn delay, constant deaths) and `sparse-4m` (a wide arena across many chunks). The same rule as Hamper's held-out truth sets.

### 5.8 Agent interface

One command set in `api`, exposed identically by the CLI (`app <command> --json ...`) and by an MCP server over stdio (`app mcp`). The MCP server is hand-written JSON-RPC like Hamper's (no MCP crate), supporting the current MCP revision. Every command has a JSON schema for its arguments and results, and errors are structured (what was wrong, what is valid).

Commands in this milestone:

| Command | What it does |
|---|---|
| `open` | Load a scenario (and optionally a replay) into a session. |
| `step` | Advance N ticks (headless or windowed), return the tick and state hash. |
| `run` | Run to a tick or for a duration at a speed multiplier (including faster than realtime headless). |
| `pause`, `seek` | Pause; seek to any tick via snapshots and re-simulation. |
| `hash` | State hash at the current tick, optionally per subsystem (player, horde). |
| `query` | Aggregates: alive count, counts by state, a density grid over the arena (JSON plus an optional PNG heatmap), histograms of health and speed, the K entities nearest a point. Never dumps millions of entities. |
| `entity` | The full state of one entity by id. |
| `capture` | A PNG of the current or a given tick, from any camera, with overlays (grid cells, entity ids, velocity vectors, bounds) chosen per call. |
| `frames` | A keyframe grid: N frames from a tick range composed into one PNG, labelled with ticks. |
| `pick` | The entity id at a pixel of a capture, from the entity-ID pass. |
| `verify` | Run a scenario on two or three implementations (CPU single, CPU multi, GPU) and report the first diverging tick, if any. |
| `bench` | Run the scorecard measurements for given scenarios and write a JSON report. |
| `schema` | Print the JSON schema of any command or of the scenario format. |

Files written by commands (PNGs, reports) go to a session directory under `target/` by default, and results return their paths.

### 5.9 Approved dependencies

Allowed without asking: `wgpu`, `winit`, `pollster`, `bytemuck`, `rayon`, `serde`, `serde_json`, `schemars`, `png`, `clap`, `thiserror`, `anyhow`, `tracing`, `tracing-subscriber`; dev-only `proptest`. Any other dependency, in any crate, needs the owner's approval first, recorded in the LOG (same as Hamper's PLAN.md 0.2 item 12). `fixed` has no dependencies at all.

## 6. Quality system

Modelled on Hamper's `tools/parity/gate.py` and PLAN.md Sections 0.4 and "Steps and the gate". Where this differs from Hamper, it is stricter.

### 6.1 How work is done

1. Work happens in **steps**. Each step is one hypothesis or one capability, changed in one place: at most 300 changed lines in non-test Rust and WGSL source (the gate enforces this), one branch `step/<task-id>-s<N>-<short-name>` from the current tip of the integration branch `horde-foundation` (made once from `develop`).
2. Before writing code, the step's plan goes in its LOG entry (`docs/LOG.md`): what it does, the hypothesis if it is a performance change ("X costs this much because Y; changing it should move metric M by about Z"), and the name of the test that will fail first.
3. The failing test is written first and seen to fail. Then the smallest change that makes it pass.
4. The gate runs on the step's commit. The step is fast-forwarded into `horde-foundation` only on `GATE: PASS`. The next step starts from the new tip; never stack a step on an unmerged one.
5. If the gate fails twice for a reason not predicted, stop: park the branch, write in the LOG what failed and what was learned, move on.
6. At milestone boundaries, `horde-foundation` goes into `develop` by pull request.
7. Commit messages start with the task id in brackets (`[F-03] Add the Q16.16 integer square root`) and end with the attribution lines in effect.
8. The gate report is pasted unedited into the LOG entry. Numbers are never quoted unless they are in a gate report or in command output pasted beside them. A reviewer reruns the gate; a report that does not reproduce is a failed step.

### 6.1a Bootstrapping the gate (my call)

The gate cannot gate its own construction, so the milestone has phases, like Hamper's P0:

- **Phase 0, measurement foundation, under lighter rules.** Builds the workspace skeleton, `xtask gate` itself, the scorer, the tuning-set scenarios and the fuzz job. Phase 0 steps still need tests, `cargo test`, `fmt` and zero clippy warnings, and are reviewed, but no gate exists yet to print PASS. Phase 0 ends when the reviewer records, in `docs/BASELINE.md`, the git hash of `xtask/` (the scorer is frozen from then on; later changes to it are their own `[scorer]` commits, blocked until the reviewer accepts them, as in Hamper's PLAN.md 0.2 item 8).
- **Checks switch on as capabilities land.** The gate keeps a registry of checks with the commit at which each became active (recorded in `docs/BASELINE.md` by the reviewer). Check 7 activates once `gpu_sim` has its first kernel, check 8 covers each implementation once it exists, check 9 once rendering exists. A check never switches off once active.
- **Held-out scenarios are written outside the repo.** A separate agent session, which takes no part in implementation, writes `churn-2m` and `sparse-4m` to a corpus directory outside the repository (default `~/engine-corpus/held-out/`, overridable by an environment variable), the same arrangement as Hamper's corpus. The gate reads them from there and reads their names from that directory for the scenario-name lint. Workers never open that directory.

### 6.1b Red then green for new APIs (my call)

Most steps in a new codebase add functions, so a test cannot compile on the parent. The gate counts a compile failure on the parent as red only when every compiler error is an unresolved-name error (`E0425`, `E0433`, `E0412`, `E0432`, `E0599`, `E0560`, `E0609`) pointing at items that do not exist on the parent. Any other compile error does not count. A step that changes existing behavior still needs an assertion failure on the parent.

### 6.1c Performance limits before and after the baseline (my call)

Steps that add behavior (steer, interact, culling, churn) necessarily add cost. So the order is: build every benchmark behavior first, with the scorecard reported in every gate run but not enforced. When the behavior set is complete and correct, the reviewer records `scorecard/baseline.json`, and from that commit the 5% per step and 10% cumulative limits are enforced. After the baseline, a step that adds required behavior may be re-baselined only by the reviewer with `--rebaseline`, with the LOG stating the cost and why it is inherent.

### 6.1d Nightly for test tooling only (my call)

Product code builds on stable. `cargo-fuzz` (libFuzzer) and Miri need nightly, so the gate uses one pinned nightly toolchain, recorded in `docs/BASELINE.md`, for those two checks only. No crate may require nightly to build.

### 6.2 The gate: `cargo xtask gate [--parent REF] [--candidate REF]`

Builds parent and candidate in their own worktrees under `target/gate/`, cached by commit, and runs every check (never stopping at the first failure). Only one gate runs at a time on this machine (a lock file in the home directory), so timing is never measured against another gate.

**Two tiers (owner approved).** The **step tier** (the default) runs every check below, but checks 8 and 11 use shorter tick and frame counts and only the scenarios of 1M entities and under (both sets), targeting about 15 minutes wall clock. It prints `GATE: PASS (step tier)`, which is enough to merge a step into `horde-foundation`. The **full tier** (`--full`) runs every scenario at full length, including the 10M runs, and is required at checkpoints (every 10 merged steps, or sooner when the reviewer asks) and before any pull request into `develop`. A full-tier failure blocks further merges until the step that caused it is found (the reviewer bisects with the full tier) and fixed or reverted.

1. **Clean tree:** the candidate is a commit; nothing uncommitted is measured.
2. **Size:** at most 300 changed lines in non-test source.
3. **Protected files:** no edited or removed assertion in any test, no change to golden hashes, golden images, benchmark scenarios, the held-out set or the scorer in `xtask`. Only the reviewer may pass `--allow-protected-edits`, and the report says so.
4. **Static checks:** `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings` (zero warnings, workspace-wide); `#![forbid(unsafe_code)]` present in every crate not exempted; no float types or float literals in simulation crates; no scenario names, seeds or scenario-specific constants in source; `cargo deny check` (licenses, advisories, duplicate versions, and only approved dependencies).
5. **Red then green:** each new or changed test file fails on the parent with an assertion (a compile failure does not count) and passes on the candidate. A step with no such test needs `--no-test-reason`, recorded in the report, with proof that it cannot change any output.
6. **Test suite:** `cargo test --workspace` in both debug and release, every test passing, total counts reported.
7. **Twin agreement:** every `fixed` function and every horde kernel run on generated inputs (property tests with fixed seeds) on CPU and GPU, outputs identical.
8. **Determinism (never traded):** for every scenario in both sets, for a fixed tick count per scenario: CPU single-threaded, CPU multithreaded and GPU give identical hashes every tick; each implementation run twice gives identical hashes; recording and replaying gives identical hashes; seeking to a tick and re-simulating gives the same hash as running straight there. Any mismatch fails the gate and the report names the first diverging tick and implementation.
9. **Golden captures:** fixed captures of fixed ticks compared to stored images with a perceptual difference threshold (rendering uses floats; simulation state behind it is already proven identical by check 8).
10. **Fuzzing:** a fixed-seed, fixed-count run (like Hamper's `fuzz/ci.sh`) over the scenario parser, the replay parser and the command API; any crash, hang or memory blowup fails, and the input is saved as a regression test.
11. **Scorecard:** every metric of Section 5.6 for every scenario, parent against candidate, medians of 5 interleaved runs. No metric may get more than 5% worse than the parent, and none more than 10% worse than `scorecard/baseline.json` cumulatively. Held-out scenarios have the same limits. Like Hamper, a failure caused by machine load (the parent's own run is equally slow when rerun right after) is detected by rerunning and is listed in the report.

Trade rule (my call, adapted from Hamper's Section 2.4): a step may make one performance metric worse within the limits above only if it improves another performance metric by more, the LOG says which and by how much, and no determinism, correctness or test check is involved. Determinism and correctness are never traded.

### 6.3 Roles

A reviewer (a separate agent, or the owner) reruns the gate on every step before merge, checks the LOG entry against the diff, and alone may use the gate's override flags. The worker never reviews its own step.

## 7. Success criteria for the milestone

The milestone is done when all of these hold on `horde-foundation` at one commit, each shown in a gate report:

1. Every scenario in both sets runs windowed and headless, on the CPU (single and multithreaded) and on the GPU.
2. Check 8 passes for every scenario: bit-identical across all three implementations, repeat runs, replay and seek.
3. All agent commands in Section 5.8 work through both the CLI and MCP, and each has a schema and a test.
4. `scorecard/baseline.json` is recorded, with frame time, memory and max entities in budget for each scenario and both simulation paths.
5. A written results note in `docs/` states the measured numbers (quoted from the report) and what limits them on this machine (for example sort, memory bandwidth, fill rate or the CPU upload).

**Stretch target** (a hypothesis to test, not a requirement): `swarm-1m` on the GPU path with a 99th percentile frame time at or below 8.33 ms, and `swarm-10m` running at all.

## 8. Left to the builder

- Crate names and module layout inside the boundaries of Section 5.1.
- Chunk size, grid cell size and default K, within the constraints of Section 5.2 and 5.3.
- The integer sqrt and trig method, and the hash and random function choice (they must be well-mixed and have WGSL twins).
- The GPU sort algorithm, within Section 5.3 step 2's portability rules.
- Workgroup sizes and buffer layouts.
- The exact sprite instance packing, within the 16-byte target.
- CLI flag names and the exact JSON shapes of results, within Section 5.8.
- The fixed tick counts per scenario used by gate check 8, balancing coverage against gate runtime (the 10M CPU runs are the slow ones).
- The order of steps, written as a plan before work starts.

## 9. Future requirements (owner, 2026-11-29; not in this milestone, but designs must not preclude them)

### 9.1 Local AI models

It must be easy to add AI models to games: small local models for speech or text generation, Apple's Foundation Models on Apple platforms, and remote APIs later.

- Model output is not deterministic and not available on every device, so it never runs inside the simulation tick. A game requests a result; a provider fulfils it asynchronously; the result enters the simulation at a specific tick as a recorded input, exactly like player input, and is stored in the replay. Replays, seeks and every determinism check reuse recorded results and never call the model again.
- Providers sit behind one interface (Apple Foundation Models, MLX, local model runtimes, remote APIs).
- Output that never touches simulation state (for example synthesized speech) is cached by a hash of its input and may be regenerated freely.
- Native bindings to Apple frameworks will be the one isolated crate exempt from `forbid(unsafe_code)`, with owner approval, run under Miri where possible.

### 9.2 Procedural generation

Procedural generation of giant worlds should be easier in this engine than in any other.

- Chunk content is a pure integer function of (world seed, chunk coordinate), built on the counter-based `rand` of Section 5.2, so any chunk generates identically in any order on any device, and on the GPU through WGSL twins.
- Fixed-point noise functions (value, gradient and similar) live in `fixed` with WGSL twins.
- Saves store only what the player changed relative to the generated world.
- Agents get map previews: render a generator's output over any region at any zoom, so a generator can be tuned by looking at it.
