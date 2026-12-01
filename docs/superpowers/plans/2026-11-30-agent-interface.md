# Agent Interface (Plan 4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One command set over any registered `Game`, with stateful sessions, reachable as a Rust library (`agent` crate), a CLI (`linterna <cmd>` and `linterna repl`) and an MCP server (`linterna mcp`, built on the official `rmcp` SDK).

**Architecture:** A new float-free `agent` crate owns a type-erased game registry (`GameEntry`) and an `Engine` that holds open sessions and runs a typed `Command`, returning a typed `Response` or an `AgentError`. The `app` crate stays the only place that names games: it builds the registry and hosts the three front ends. Offscreen capture moves into `render` so `agent` can call it without floats. The MCP server is a thin `rmcp` stdio server whose tools are generated from the `Command` types.

**Tech Stack:** Rust 1.95 (edition 2024), serde, serde_json, schemars 1, rmcp 3.12 (server + stdio transport; client for tests), tokio (app side only), wgpu headless capture.

**Spec:** `docs/superpowers/specs/2026-11-30-agent-interface-design.md`

## Global Constraints

- `#![forbid(unsafe_code)]` in every crate; Rust edition 2024.
- No floats in `agent` (the gate's float ban will cover every crate but `render`, `app` and `web`); floats live in `render` and `app`.
- New dependencies allowed: `rmcp` and `tokio`, only in `app` (and `rmcp` as an `app` dev-dependency with the client feature). Add both names to `APPROVED` in `xtask/src/gate/checks/static_checks.rs`. Never in `sim`, `fixed`, `game`, `agent` or `web`.
- No target-specific dependency tables and no `[lib]`, `[[test]]` or `[[bench]]` sections in a new crate's manifest (the gate rejects them).
- Existing test `.rs` files are immutable; tests go in new files. Every existing CLI command keeps printing exactly what it prints today (the frozen tests prove it).
- At most 300 source lines per commit; commits named `[P4-N] ...`; the final commit adds a `docs/LOG.md` entry.
- The new crate's first commit is gated with `--allow-new-member agent`.
- `step` refuses more than `MAX_STEP_TICKS = 1_000_000` ticks per call; `seek` refuses ticks above `MAX_SEEK_TICK = 10_000_000`.
- In MCP mode stdout carries only protocol messages; all logging goes to stderr.
- Pong hashes are unchanged: `linterna game-run pong --ticks 3600 --set /p1="bot" --set /p2="bot"` prints hash `125a5681757a3348`.

## Review Focus

1. **A cancelled or limit-hit long call** must leave the session at a whole tick, with its recorded inputs matching its hashes, so `save` then `verify` still passes (Task 3 test `cancel_mid_step_leaves_a_verifiable_session`).
2. **Seeking back, then stepping,** replaces the recorded future. A replay saved afterwards verifies, and a fork taken before the seek is unaffected (Task 4 test `fork_is_independent_of_later_seek_and_step`).
3. **Stray stdout in MCP mode** breaks the protocol for every client. No code path reachable from `mcp` may print to stdout (Task 6 test `mcp_stdout_is_only_json_rpc`).
4. **Unknown or closed session ids, a bad pointer, an unknown game and a bad config value** each return an `AgentError` that names the problem and lists the valid choices. They never panic (Task 3 test `errors_name_the_problem_and_the_choices`).
5. **Two MCP calls on the same session at once** run one after the other, never interleaved (Task 6 test `concurrent_steps_on_one_session_serialize`).

---

### Task 1: The `agent` crate, its command types and the approved dependencies

**Files:**
- Modify: `Cargo.toml` (workspace members), `xtask/src/gate/checks/static_checks.rs` (`APPROVED` gains `rmcp tokio`)
- Create: `crates/agent/Cargo.toml`, `crates/agent/src/lib.rs`, `crates/agent/src/command.rs`, `crates/agent/src/error.rs`
- Test: `crates/agent/tests/command_types.rs`

**Interfaces:**
- Produces:
  - `agent::Command` (serde-tagged enum, `#[serde(tag = "command", rename_all = "snake_case")]`, derives `Serialize, Deserialize, JsonSchema, Debug, Clone`):
    - `Games`
    - `Schema { game: String }`
    - `Open { game: String, seed: u32, config: Option<serde_json::Value>, sets: Vec<String> }`
    - `Step { session: String, ticks: u32, inputs: StepInputs }`
    - `Seek { session: String, tick: u32 }`
    - `State { session: String, pointer: Option<String> }`
    - `Capture { session: String, dir: Option<PathBuf>, size: [u32; 2] }`
    - `Hash { session: String }`
    - `Fork { session: String }`
    - `Save { session: String, path: PathBuf }`
    - `Load { path: PathBuf, tick: Option<u32> }`
    - `Verify { path: PathBuf }`
    - `Close { session: String }`
  - `agent::StepInputs`: `#[serde(untagged)]`, either `Hold(game::Inputs)` (held for every tick) or `PerTick(Vec<game::Inputs>)` (its length must equal `ticks`). `Default` is `Hold(Inputs::default())`. `game::Inputs` and `PlayerInput` gain `JsonSchema`.
  - `agent::Response` (the same tag style, `#[serde(tag = "response")]`): `Games { games: Vec<GameInfo> }`, `Schema { schema, default_config }`, `Opened { session, tick, hash }`, `Stepped { tick, hash, events: Vec<EventRecord> }`, `Tick { tick, hash }` (for seek and hash), `State { tick, value }`, `Captured { path, size, description }`, `Saved { path, ticks }`, `Verified { ok: bool, tick: Option<u32>, what: Option<String> }`, `Closed`. `GameInfo { name, tick_rate, description }`. `EventRecord` gains `JsonSchema`.
  - `agent::AgentError { code: ErrorCode, message: String, valid: Vec<String> }`, implementing `std::error::Error`, `Serialize` and `JsonSchema`. `ErrorCode` is a snake_case enum: `UnknownGame, UnknownSession, BadPointer, BadConfig, BadInputs, Limit, Replay, Capture, Io, Cancelled`.
  - `pub const MAX_STEP_TICKS: u32 = 1_000_000;` and `pub const MAX_SEEK_TICK: u32 = 10_000_000;`

- [ ] **Step 1: Write the failing tests** in `crates/agent/tests/command_types.rs`:
  - `command_json_round_trips`: each `Command` variant serializes and deserializes to itself. `{"command":"step","session":"s1","ticks":10,"inputs":{"players":[...]}}` parses with `StepInputs::Hold`.
  - `step_inputs_accepts_hold_and_per_tick`: an object parses as `Hold`, an array as `PerTick`.
  - `schemas_generate`: `schemars::schema_for!(Command)` and `schema_for!(Response)` produce JSON whose `oneOf` (or `anyOf`) has 13 and 10 entries respectively.
  - `error_display_lists_valid_choices`: `AgentError { code: UnknownGame, message: "unknown game \"pnog\"".into(), valid: vec!["pong".into()] }.to_string()` contains `pnog` and `pong`.
- [ ] **Step 2:** Run `cargo test -p agent --test command_types`. Expected: compile failure (no crate).
- [ ] **Step 3:** Create the crate (dependencies: `game`, `fixed`, `serde`, `serde_json`, `schemars`, `thiserror`) and the types above. Add `rmcp` and `tokio` to `APPROVED` now, so later tasks pass the static check.
- [ ] **Step 4:** Run the tests. Expected: PASS. Run `cargo clippy --workspace --all-targets`. Expected: clean.
- [ ] **Step 5:** Commit `[P4-1] Add the agent crate with its command, response and error types`. Gate with `--allow-new-member agent`.

### Task 2: A type-erased game registry and cloneable sessions

**Files:**
- Modify: `crates/game/src/session.rs` (manual `impl<G: Game> Clone for Session<G>`)
- Create: `crates/agent/src/registry.rs`
- Test: `crates/agent/tests/registry.rs`, `crates/game/tests/session_clone.rs`

**Interfaces:**
- Consumes: `game::session::Session<G>`, `game::replay::{GameReplay, verify}`, Task 1 types.
- Produces:
  - `agent::DynSession` (a trait, `Send`):
    - `fn game(&self) -> &'static str`
    - `fn tick(&self) -> u32`
    - `fn hash(&self) -> StateHash`
    - `fn step(&mut self, inputs: &Inputs) -> StateHash`
    - `fn last_events(&self) -> Vec<EventRecord>`
    - `fn seek(&mut self, tick: u32) -> Result<StateHash, AgentError>`
    - `fn state_json(&self) -> Result<serde_json::Value, AgentError>`
    - `fn record(&self) -> GameReplay`
    - `fn fork(&self) -> Box<dyn DynSession>`
    - `fn draw(&self, out: &mut DrawList)`
    - `fn view(&self) -> View`
  - `agent::GameEntry` (cloneable function pointers, no generics in its type):
    - `name: &'static str`, `tick_rate: u32`, `description: &'static str`, `default_config: &'static str`
    - `schema: fn() -> serde_json::Value`
    - `open: fn(config: serde_json::Value, seed: u32) -> Result<Box<dyn DynSession>, AgentError>`
    - `verify: fn(&GameReplay) -> Result<Option<GameDivergence>, AgentError>`
  - `agent::entry::<G: Game + 'static>(default_config: &'static str, description: &'static str) -> GameEntry`, where `G::State: Send`.
  - `agent::Registry { entries: Vec<GameEntry> }` with `fn get(&self, name: &str) -> Result<&GameEntry, AgentError>`. An unknown name gives `UnknownGame`, with `valid` set to every name.
  - Snapshot interval for sessions opened through the registry: `pub const SNAPSHOT_EVERY: u32 = 60;`

- [ ] **Step 1: Write the failing tests.**
  - `session_clone_is_independent` (game tests): step a Pong session 100 ticks, clone it, step the clone 50 more. The original is still at tick 100 with the same hash, and stepping the original 50 more with the same inputs gives the clone's hash.
  - `registry_opens_pong_and_matches_session` (agent tests, with a dev-dependency on `pong`): opening via `entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")` and stepping 600 neutral ticks gives the same hash as `Session::<Pong>::from_json` stepped the same way.
  - `unknown_game_lists_valid`: `get("pnog")` returns `UnknownGame` with `valid == ["pong"]`.
  - `fork_shares_history`: `fork().record()` equals `record()`.
- [ ] **Step 2:** Run the tests. Expected: FAIL (missing items).
- [ ] **Step 3:** Implement. The `Clone` impl clones every field (`G::State: Clone` is already required). `SessionError` maps to `AgentError`: `Config` goes to `BadConfig`; `PastEnd`, `NoSnapshot`, `WrongGame`, `Version` and `Parse` go to `Replay`, keeping the message.
- [ ] **Step 4:** Run the tests. Expected: PASS.
- [ ] **Step 5:** Commit `[P4-2] Add a type-erased game registry and cloneable sessions`. Gate it.

### Task 3: The engine: open, step, seek, state, hash, close, with progress and cancellation

**Files:**
- Create: `crates/agent/src/engine.rs`, `crates/agent/src/pointer.rs`
- Test: `crates/agent/tests/engine_core.rs`

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces:
  - `agent::Progress` (a trait):
    - `fn report(&self, done: u32, total: u32)`, called at most every 1,000 ticks and at the end;
    - `fn cancelled(&self) -> bool`, checked before each tick.
  - `agent::NoProgress`, which never reports and is never cancelled.
  - `agent::Engine::new(registry: Registry) -> Engine`.
  - `Engine::execute(&mut self, cmd: Command, progress: &dyn Progress) -> Result<Response, AgentError>`. This task handles `Games, Schema, Open, Step, Seek, State, Hash, Close`; the rest return `AgentError { code: Io, message: "not implemented yet" }` until Task 4.
  - Session ids are `s1`, `s2`, and so on, never reused within an `Engine`.
  - `agent::pointer::lookup(value: &serde_json::Value, pointer: &str) -> Result<&serde_json::Value, AgentError>`. On a miss it returns `BadPointer`, naming the deepest valid prefix, with `valid` set to that prefix's keys (for an object) or `0..len` (for an array).
- `Open` applies `config` (or the entry's default) and then each `sets` override, reusing the same JSON-pointer override logic the CLI's `--set` uses. Move that logic from `app::overrides` into `agent::overrides`, and keep `app::overrides` as a re-export so the frozen tests still compile.
- `Step` checks `ticks <= MAX_STEP_TICKS` (otherwise `Limit`) and that a `PerTick` length equals `ticks` (otherwise `BadInputs`). If cancelled, it stops before the next tick and returns `Cancelled`, with the message naming the tick reached; the session stays at that whole tick. `events` in the response gathers every event emitted during the call.
- `Seek` checks `tick <= MAX_SEEK_TICK`, then calls `DynSession::seek`. It can move only within recorded history; past the end it returns `Replay`, naming the last recorded tick.

- [ ] **Step 1: Write the failing tests**:
  - `open_step_matches_cli_hash`: open Pong with sets `["/p1=\"bot\"", "/p2=\"bot\""]` and step 3600 ticks. The hash is `125a5681757a3348`.
  - `state_pointer_reads_a_field`: after `Open`, `State { pointer: Some("/ball") }` returns an object, and `pointer: Some("/nope")` returns `BadPointer`, with `valid` containing the top-level keys.
  - `seek_back_and_forward_within_history`: after stepping 600 ticks, seek to 100 and then to 500. The hashes equal the ones recorded at those ticks. Seeking to 601 returns `Replay`, naming 600.
  - `limits_are_enforced`: `ticks: 1_000_001` gives `Limit`, and a `PerTick` with the wrong length gives `BadInputs`.
  - `cancel_mid_step_leaves_a_verifiable_session` (Review Focus 1): a `Progress` that cancels after 250 ticks. The result is `Cancelled`, `Hash` reports tick 250, and the session's `record()` passes `game::replay::verify`.
  - `errors_name_the_problem_and_the_choices` (Review Focus 4): an unknown session gives `UnknownSession` with the open ids in `valid`; a closed session's id is unknown; an unknown game gives `UnknownGame`; a bad `--set` value gives `BadConfig`, naming the pointer.
- [ ] **Step 2:** Run the tests. Expected: FAIL.
- [ ] **Step 3:** Implement `Engine` and `pointer`, and move the override logic.
- [ ] **Step 4:** Run the tests. Expected: PASS. Run `cargo test -p app`. Expected: PASS, since the frozen override tests use the re-export.
- [ ] **Step 5:** Commit `[P4-3] Add the agent engine with open, step, seek, state and limits`. Split it into two commits if it exceeds 300 lines: the pointer and overrides first, then the engine. Gate them.

### Task 4: Fork, save, load and verify

**Files:**
- Modify: `crates/agent/src/engine.rs`
- Test: `crates/agent/tests/engine_replays.rs`

**Interfaces:**
- Consumes: Task 3.
- Produces:
  - **`Fork`:** returns `Opened` for a new id at the same tick.
  - **`Save`:** writes `record()` as pretty JSON and returns `Saved { ticks }`.
  - **`Load`:** opens a session from a replay and steps through its inputs to `tick`, or to the end if no tick is given. It returns `Opened`. A wrong game or version gives `Replay`.
  - **`Verify`:** uses the replay's game entry and returns `Verified`.

- [ ] **Step 1: Write the failing tests**:
  - `fork_is_independent_of_later_seek_and_step` (Review Focus 2): open, step 300, fork to F, then on the original seek to 100 and step 50 with the paddle held up. F is still at tick 300 with its old hash. Both sessions save, and both replays verify `ok: true`.
  - `load_reaches_the_saved_tick`: save at 600, then load with `tick: Some(250)`. The hash equals the original's hash at 250.
  - `verify_reports_a_tampered_tick`: change one input in a saved file. `Verify` returns `ok: false` with that tick.
- [ ] **Step 2:** Run. Expected: FAIL. **Step 3:** Implement. **Step 4:** Run. Expected: PASS.
- [ ] **Step 5:** Commit `[P4-4] Add fork, save, load and verify to the agent engine`. Gate it.

### Task 5: Capture through `render`, and the CLI over the engine

**Files:**
- Create: `crates/render/src/capture.rs` (`pub fn capture_game(draw: &DrawList, view: &View, size: [u32; 2]) -> anyhow::Result<RgbaImage>`, moved from `app::game_cmd::capture_image`, which becomes a thin wrapper)
- Modify: `crates/agent/src/engine.rs` (the `Capture` command, with `agent` depending on `render`), `crates/app/src/registry.rs` (builds `agent::Registry`; it stays the only place that names games), `crates/app/src/cli.rs` and `crates/app/src/lib.rs` (new `repl` subcommand)
- Create: `crates/app/src/repl.rs`
- Test: `crates/agent/tests/engine_capture.rs`, `crates/app/tests/repl.rs`

**Interfaces:**
- Consumes: Tasks 1 to 4.
- Produces:
  - `app::registry::agent_registry() -> agent::Registry`.
  - `linterna repl` reads one JSON `Command` per stdin line and writes one JSON line per command: `{"ok": true, ...Response}` or `{"ok": false, "error": AgentError}`. It runs until EOF.
  - **`Capture`:**
    - writes `<dir>/<session>-t<tick>.png`, where `dir` defaults to `std::env::temp_dir()/linterna-captures`;
    - returns its absolute path;
    - returns a `description` listing the draw-item count and each distinct item id's rounded bounds. Exact wording is left to the builder.

    `size` is checked by the existing `check_size`, and a failure returns `Capture`.
- The existing one-shot commands (`game-run`, `game-state`, `game-capture`, `game-verify`) keep their exact output. Ruling: they keep their current implementation instead of being rewritten over the engine (the spec says rewritten), because their frozen tests pin their behaviour and the parity tests in Task 7 cover the engine path. Cost if wrong: two code paths for those four commands until a later cleanup.

- [ ] **Step 1: Write the failing tests**:
  - `capture_writes_a_png_and_describes_it`: open Pong, step 300, capture 640x360. The file exists, decodes as 640x360, and `description` mentions the item count.
  - `capture_rejects_a_zero_size`: `[0, 360]` returns `Capture`.
  - `repl_runs_a_session` (app tests, spawning `CARGO_BIN_EXE_linterna repl`): feed open, step 3600 (bots), hash and close. The hash line has `125a5681757a3348`, and an unknown command line gives `ok: false` without ending the repl.
- [ ] **Step 2:** Run. Expected: FAIL. **Step 3:** Implement. Keep `app::game_cmd::capture_image` as a wrapper over `render::capture::capture_game`, so `crates/app/tests/game_capture.rs` still passes. **Step 4:** Run the tests plus `cargo test -p app`. Expected: PASS.
- [ ] **Step 5:** Commit as `[P4-5]`, split at 300 lines (capture first, then the repl). Gate them.

### Task 6: The MCP server

**Files:**
- Modify: `crates/app/Cargo.toml` (`rmcp = { version = "3.12", features = ["server", "transport-io"] }`, `tokio = { version = "1", features = ["rt-multi-thread", "macros", "io-std", "sync"] }`; dev-dependency `rmcp` with the `client` and `transport-child-process` features), `crates/app/src/cli.rs` (new `mcp` subcommand)
- Create: `crates/app/src/mcp.rs`
- Test: `crates/app/tests/mcp.rs`

**Interfaces:**
- Consumes: `agent::{Engine, Command, Response, AgentError, Progress}`, `app::registry::agent_registry()`.
- Produces: `linterna mcp`, an MCP stdio server named `linterna`.
  - **Tools:** one tool per `Command` variant. Each tool's name is the variant's snake_case tag. Its input schema is that variant's fields, taken from the `Command` schema. Its output schema is the matching `Response` variant.
  - **Tool results** carry structured content (the `Response` JSON) plus a one-line text summary, for example `s1 at tick 600, hash 0a1b...`.
  - **Errors** are tool errors (`isError: true`) whose structured content is the `AgentError`.
- Implement `rmcp::ServerHandler` by hand: `get_info`, `list_tools` and `call_tool`, with no tool macros, so the schemas come only from the `agent` types. Read the rmcp 3.12 API from its source in `~/.cargo/registry` rather than from memory.
- **Sessions and concurrency:** the `Engine` lives behind a `tokio::sync::Mutex`. Each call takes the lock and runs `Engine::execute` inside `tokio::task::spawn_blocking`, so calls on the server serialize (Review Focus 5).
- **Progress and cancellation:** if the request carries a progress token, a `Progress` implementation sends MCP progress notifications through the request's peer. The request's cancellation token sets an `AtomicBool` that `cancelled()` reads.
- **Logging:** `tracing-subscriber` writes to stderr only. Nothing reachable from `mcp` uses `println!`.

- [ ] **Step 1: Write the failing tests** (`crates/app/tests/mcp.rs`, using the rmcp client over `TokioChildProcess` running `CARGO_BIN_EXE_linterna mcp`):
  - `lists_one_tool_per_command`: 13 tools, each with an input and an output schema.
  - `open_step_state_over_mcp`: open Pong (bots) and step 3600. The structured hash is `125a5681757a3348`.
  - `progress_and_cancel`: a 1,000,000-tick step with a progress token receives at least one progress notification. Cancelling it gives a `Cancelled` tool error, and `hash` then reports a whole tick that is above 0 and below 1,000,000.
  - `concurrent_steps_on_one_session_serialize` (Review Focus 5): two simultaneous `step 1000` calls on one session finish with the session at tick 2000, and the hash equals a sequential 2000-tick run.
  - `mcp_stdout_is_only_json_rpc` (Review Focus 3): spawn the binary with raw pipes, send `initialize` and `tools/list`, plus one erroring call. Every stdout line parses as a JSON-RPC message.
- [ ] **Step 2:** Run. Expected: FAIL. **Step 3:** Implement. **Step 4:** Run. Expected: PASS.
- [ ] **Step 5:** Commit `[P4-6]` (split at 300 lines: the handler and tools first, then progress and cancellation). Gate them.

### Task 7: Acceptance, parity across the three front ends, and registration

**Files:**
- Test: `crates/app/tests/agent_acceptance.rs`, `crates/app/tests/front_end_parity.rs`
- Create: `docs/AGENT-INTERFACE.md` (how an agent uses it, with one example per command)
- Modify: `docs/LOG.md`

**Interfaces:**
- Consumes: everything above.

- [ ] **Step 1: Write the failing tests**:
  - `agent_acceptance` (the spec's acceptance script, over MCP):
    1. open Pong;
    2. step 600 with player 0 holding `axis [0, 1]`;
    3. read `/` with `state`, and find the left paddle's position in it;
    4. capture 640x360;
    5. fork the session, then seek the fork to 0 and step 600 with `axis [0, -1]`;
    6. save both replays and verify both, getting `ok: true`.

    The two paddle positions must differ.
  - `front_end_parity`: for open, step, seek, state, hash, fork, save, load, verify and close, the library (`Engine::execute`), `linterna repl` and MCP return equal `Response` JSON (ignoring paths and session ids where they are inherently different).
- [ ] **Step 2:** Run. Expected: FAIL, because the doc is not written and the tests are new. **Step 3:** Fix anything the tests expose; write `docs/AGENT-INTERFACE.md`. **Step 4:** Run the whole workspace's tests. Expected: PASS.
- [ ] **Step 5:** Commit `[P4-7] Add the agent acceptance and parity tests and the agent guide`, then a LOG commit `[P4-8] Log the agent interface`. Gate both (the LOG with `--no-test-reason`).
- [ ] **Step 6 (controller, after merge):** build `linterna` in release from the merged tip and register it with Claude Code at user scope: `claude mcp add --scope user linterna -- <absolute path>/target/release/linterna mcp`. Confirm with `claude mcp list`.
