# Runtime Split and Optional Features Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Games and the web build depend on a lean `runtime` crate instead of the `app` tool, and audio and gamepads are cargo features a game can leave out.

**Architecture:** A new `crates/runtime` takes the windowed game loop and its helpers out of `app`. `app` stays the `linterna` tool (CLI, repl, MCP server, benchmarks) and re-exports the moved modules under their old paths, so the frozen tests that import `app::...` keep compiling. Each game owns its sounds behind its own `audio` feature. The gate counts a moved file by its real edits and builds every crate with features off as well as on.

**Tech Stack:** Rust 1.95.0 (edition 2024), cargo features, the existing merge gate (`cargo xtask gate`, remote on Modal).

**Spec:** Owner-approved design, 2026-12-02 (recorded in `docs/LOG.md` by Task 1 and in the session memory `modular-build`): a lean runtime crate split out of `app`; three coarse features `audio`, `gamepad`, `agent`; the gate tests two combinations, everything on and the bare minimum.

## Global Constraints

- Every commit: at most 300 changed non-test source lines (as counted after Task 1), test-first, tests in NEW files, existing test files byte-identical, no `macro_rules!`, no `unsafe`, no floats in `crates/fixed` or `crates/sim`, no `cfg(test)`, `cargo fmt` and `clippy -D warnings` clean, also for `--target wasm32-unknown-unknown -p web`.
- Approvals first: any change the gate must accept (Task 1, Task 7) merges into horde-foundation as its own step before commits that rely on it.
- A `[features]` table is protected: each commit that adds or edits one is gated with `--allow-protected-edits <that Cargo.toml>`; the new crate needs `--allow-new-member runtime`.
- Hashes must not move: Pong bot at 3600 ticks `125a5681757a3348`, Lantern bot at 600 ticks `e8aecd14507a9b7f`.
- Defaults stay "everything on", so `cargo test --workspace` keeps running every test.
- Run tests with `LINTERNA_NO_DEVICES=1`. Never run tests under `git rebase --exec`.
- Ruling on `agent`: nothing in the runtime uses the agent crate, so `agent` is not a runtime feature. Games leave agent support out by depending on `runtime` rather than `app`; `app` (the tool) always includes it. A runtime `agent` feature comes when a shipped game needs agents to drive it.

## Review Focus

1. A pure file move must count as its real edits (0 for an identical move), but a "move" that rewrites most of a file must still count every edited line, and moving source into a test directory must not hide the source lines.
2. `cargo check -p runtime --no-default-features` and `cargo check -p pong --no-default-features` must build: a stray `audio::` or `gilrs::` use outside its feature breaks the minimal build.
3. The web build must not depend on `app` at all, or the split buys nothing for the browser download.
4. Lantern's Shift-to-run and Pong's sounds must work identically after the move (desktop and web).
5. Frozen tests importing `app::bindings`, `app::input_state::InputState`, `app::gfx::*`, `app::clock::TickClock`, `app::registry::pong_audio_player` and the rest must compile unchanged.

---

### Task 1 (step F-59a, merges first): count moved files by their real edits

**Files:**
- Modify: `xtask/src/gate/checks/size.rs` (`changed_source_lines`)
- Test: `xtask/tests/gate_size_renames.rs` (new)

**Interfaces:** `xtask::changed_source_lines(repo, parent, candidate) -> Result<u32>` keeps its signature.

- [ ] **Step 1: Write the failing tests** using `support::{TempRepo, lines}` as `gate_source_scope.rs` does:
  - `an_identical_move_of_source_counts_zero`: parent has `crates/x/src/a.rs` with `lines(400)`; candidate moves it to `crates/y/src/a.rs` unchanged; expect `0`.
  - `a_move_with_edits_counts_the_edits`: move plus 10 changed lines; expect `20` (10 removed, 10 added).
  - `a_move_into_a_test_directory_counts_the_removed_source`: `crates/x/src/a.rs` (`lines(400)`) moved to `crates/x/tests/a.rs`; expect `400`.
  - `a_move_out_of_a_test_directory_counts_the_added_source`: the reverse; expect `400`.
- [ ] **Step 2:** `cargo test -p xtask --test gate_size_renames`; expect the first two to fail (today's count is 800 and 820).
- [ ] **Step 3: Implement.** Use `git diff --numstat -z -M` so renamed rows carry both paths. A rename whose old and new paths are both counted source (`.rs`/`.wgsl`, not a test path) adds its numstat edits; a rename where only one side is counted source adds that side's full line count (`git show <rev>:<path>` line count); every other row counts as today. Keep `--text --no-ext-diff --no-textconv`.
- [ ] **Step 4:** the new tests and the frozen `gate_size.rs` and `gate_source_scope.rs` pass.
- [ ] **Step 5: Commit** `[F-59a] Count a moved source file by its real edits`, plus a `docs/PROCESS.md` 6.1g line saying so. Gate it, merge it, push, before Task 2 starts.

### Task 2: create `runtime` with the pure helpers

**Files:**
- Create: `crates/runtime/Cargo.toml`, `crates/runtime/src/lib.rs`
- Move (git mv): `crates/app/src/{clock,stats,view,keys,game_keys}.rs` to `crates/runtime/src/`
- Modify: `crates/app/src/lib.rs` (replace those `pub mod` lines with `pub use runtime::{clock, game_keys, keys, stats, view};`), `crates/app/Cargo.toml` (add `runtime = { path = "../runtime" }`)
- Test: `crates/runtime/tests/runtime_helpers.rs` (new)

**Interfaces:** Produces `runtime::clock::TickClock`, `runtime::stats::{FrameStats, format_title}`, `runtime::view`, `runtime::keys::Keys`, `runtime::game_keys::GameKeys`, exactly the types `app` exposed.

- [ ] **Step 1: Failing test** `runtime_helpers.rs`: one test per moved module calling one existing public item through `runtime::` (for example `runtime::game_keys::axis_from_keys(true, false) == -1`, `runtime::clock::TickClock::new(60)` advancing one tick after 1/60 s, `runtime::stats::format_title` on a known input, copied from the behavior the frozen app tests already pin).
- [ ] **Step 2:** it fails to compile (no crate `runtime`), which the gate counts as red.
- [ ] **Step 3:** create the crate (edition and lints from the workspace, `#![forbid(unsafe_code)]`), move the files, add the re-export. Dependencies: only what those five files use (`winit` with the same pinned version and features as app, `game`, `fixed`, `web-time` as needed).
- [ ] **Step 4:** `LINTERNA_NO_DEVICES=1 cargo test --workspace` passes; frozen app tests compile unchanged.
- [ ] **Step 5: Commit** `[F-59] Create the runtime crate with the clock, stats, view and key helpers`. Gate with `--allow-new-member runtime`.

### Task 3: move bindings, input state and graphics

**Files:** git mv `crates/app/src/{bindings,input_state,gfx}.rs` to `crates/runtime/src/`; re-export in `app`; test `crates/runtime/tests/runtime_input_gfx.rs`.

**Interfaces:** `runtime::bindings::ActionMap`, `runtime::input_state::InputState`, `runtime::gfx::{Gfx, LostStreak, canvas_formats, pick_present_mode, idle_control_flow}`.

- [ ] Steps as Task 2: a failing test reaching each moved module through `runtime::` (an `ActionMap` default maps ShiftLeft to player 1's `action`; `InputState::new(map)` reports no axis with no keys; `canvas_formats` keeps the sRGB order the frozen test pins), move, add `wgpu` to runtime, tests pass, commit `[F-59] Move bindings, input state and graphics into the runtime`.

### Task 4: gamepads behind the `gamepad` feature

**Files:** git mv `crates/app/src/gamepad.rs` to `crates/runtime/src/`; `crates/runtime/Cargo.toml` gains `[features] default = ["gamepad"]`, `gamepad = ["dep:gilrs"]` and an optional `gilrs = { version = "0.11", optional = true }`; `crates/runtime/src/lib.rs` declares `#[cfg(feature = "gamepad")] pub mod gamepad;`; `app` re-exports it; test `crates/runtime/tests/runtime_gamepad.rs`.

- [ ] **Step 1: Failing tests:** the existing fake-source gamepad behavior through `runtime::gamepad` (unfocused events drained, held stick synced on refocus), and `runtime::devices::disabled_value` with the same cases as `audio::devices_disabled_value` (`""` and `"0"` false, `"1"` and `"yes"` true).
- [ ] **Step 3a:** `gamepad.rs` calls `audio::devices_disabled` today; the gamepad code must not need the audio crate. Add `crates/runtime/src/devices.rs` with `pub fn disabled_value(v: &str) -> bool` (same rule as audio's: set, non-empty and not `"0"`) and `pub fn disabled() -> bool` reading `LINTERNA_NO_DEVICES`; `gamepad.rs` uses `crate::devices::disabled()`. The audio crate keeps its own copy because it sits below the runtime.
- [ ] **Step 3:** with `gamepad` off, `GamepadPoller` does not exist and nothing else names it.
- [ ] **Step 4:** tests pass, and `cargo check -p runtime --no-default-features --features audio` builds (until Task 5 adds `audio`, use `cargo check -p runtime --no-default-features`).
- [ ] **Step 5: Commit** `[F-59] Put desktop gamepads behind the runtime's gamepad feature`. Gate with `--allow-protected-edits crates/runtime/Cargo.toml`.

### Task 5: the game loop, with audio behind the `audio` feature

**Files:** git mv `crates/app/src/game_runner.rs` to `crates/runtime/src/`; runtime's `default` becomes `["audio", "gamepad"]` and it gains `audio = ["dep:audio"]` with an optional `audio` path dependency; gamepad fields and calls in `game_runner` sit behind `#[cfg(feature = "gamepad")]` the same way; audio-specific fields and calls in `game_runner` sit behind `#[cfg(feature = "audio")]`; `app` re-exports; test `crates/runtime/tests/runtime_game_runner.rs`.

**Interfaces:** `runtime::game_runner::{listener_x, title_text}` and the runner entry the app's `game_cmd` calls today, unchanged in signature when `audio` is on.

- [ ] **Step 1: Failing test:** `runtime::game_runner::listener_x` and `title_text` on the inputs the frozen app tests use.
- [ ] **Step 4:** tests pass; `cargo check -p runtime --no-default-features` builds; both bot hashes unchanged.
- [ ] **Step 5: Commit** `[F-59] Move the game loop into the runtime with audio behind a feature`. Gate with `--allow-protected-edits crates/runtime/Cargo.toml`.

### Task 6: games own their sounds; the web build drops `app`

**Files:**
- `crates/pong/Cargo.toml`: `[features] default = []`, `audio = ["dep:audio"]`, optional `audio` dependency. Create `crates/pong/src/sounds.rs` with `#[cfg(feature = "audio")] pub fn audio_player<B: audio::AudioBackend>(backend: B) -> anyhow::Result<audio::AudioPlayer<B>>`, the body moved from `app::registry::pong_audio_player` (assets via `include_bytes!` relative to the pong crate).
- `crates/app/src/registry.rs`: `pong_audio_player` becomes a one-line delegation to `pong::sounds::audio_player` (frozen tests call it); `app` depends on `pong` with `features = ["audio"]`.
- `crates/web/Cargo.toml`: replace `app` with `runtime` and `pong = { path = "../pong", features = ["audio"] }`; `crates/web/src/*.rs` import from `runtime::` and `pong::sounds::audio_player`.
- Test: `crates/pong/tests/sounds.rs` (new): `audio_player(NullBackend)` loads `paddle_hit`, `score` and `win`; `xtask/tests/web_has_no_app_dependency.rs` (new) reads `crates/web/Cargo.toml` at runtime (`env!("CARGO_MANIFEST_DIR")` plus `../crates/web/Cargo.toml`) and asserts no dependency key `app`.

- [ ] Steps: failing tests, move, `cargo check --target wasm32-unknown-unknown -p web`, `cargo xtask web` builds, report the wasm size before and after in the LOG entry, Pong sounds still play on the web page (manual check by the controller), hashes unchanged. Commit `[F-59] Let games own their sounds and build the web player on the runtime`. Gate with `--allow-protected-edits crates/pong/Cargo.toml`.

### Task 7 (step F-59b, merges before the gate relies on it): the gate builds the minimal combination

**Files:** `xtask/src/gate/checks/static_checks.rs` (or a new `features.rs` check wired into `static`); test `xtask/tests/gate_minimal_features.rs`.

- [ ] **Step 1: Failing test:** a `TempRepo` workspace with a crate whose `default = ["extra"]` feature gates a module, and a non-default build that fails to compile; the new `minimal_feature_failures(root) -> Vec<String>` reports that crate.
- [ ] **Step 3:** for every workspace member whose manifest has a `[features]` table with a non-empty `default`, run `cargo check -p <name> --no-default-features --all-targets`; any failure fails `static` with the crate name and the tail of the error.
- [ ] **Step 5: Commit** `[F-59b] Build every crate with its default features off`, PROCESS.md 6.1 line, gate it, merge, push.

### Task 8: log and close

- [ ] `docs/LOG.md` entry: what moved where, the feature table, the `agent` ruling, wasm size before and after, the two hashes. Commit `[F-59] Log the runtime split`, gated with `--no-test-reason`.
