# E4 launch context and game profile: implementation plan

Contract: [2026-12-12-launch-context-contract.md](../specs/2026-12-12-launch-context-contract.md) (approved 2026-12-12 after three adversarial reviews). Branch `claude/e4-launch-context-fcbecf`, one commit per step, each gated on its own in order. Every step writes its LOG entry first, sees its new test file fail on the parent (a compile failure for a new API counts), stays under 300 changed non-test source lines, and passes `cargo test` for the crates it touches, clippy with `-D warnings` and fmt.

| Step | Files | First failing test | Done when |
| --- | --- | --- | --- |
| E4-0 | `xtask/src/gate/checks/static_checks.rs` | `xtask/tests/gate_approves_jiff.rs` | `jiff` passes the approved-dependency check (committed) |
| E4-1 | `crates/game/src/launch.rs` | `crates/game/tests/launch_dates.rs` | dates and contexts as the contract says (committed) |
| E4-2 | `crates/game/src/{lib,launch,session,replay}.rs` | `crates/game/tests/launch_sessions.rs` | sessions record and rebuild contexts; versions 1 and 2 (committed) |
| E4-3 | `crates/runtime/src/launch/{mod,store}.rs`, `saves.rs` | `crates/runtime/tests/launch_profile_store.rs` | per-game slot, atomic writes, never-replacing set-aside (committed) |
| E4-4a | `crates/runtime/src/launch/driver.rs` | `crates/runtime/tests/launch_driver.rs` | load, set-aside, saving off on failures, load retry, latest profile, 1 MiB cap, seeds; over `MemoryProfile` with load failing and saves succeeding |
| E4-4b | `crates/runtime/src/launch/live.rs` | `crates/runtime/tests/launch_live_session.rs` | `begin_tick`, pending end, restart at rest on date and background (wall and monotonic), playback, `replace_config`, non-launch passthrough |
| E4-5a | `crates/runtime/src/launch/conformance.rs` | `crates/runtime/tests/launch_conformance_slots.rs` | `ConformanceHost`, `Fault`, `Counter`, checks 1 and 5 pass on `SlotProfile` |
| E4-5b | same | `crates/runtime/tests/launch_conformance_failures.rs` | checks 6 to 8 (load, set-aside and write failures, null and oversized profiles) pass on `SlotProfile` |
| E4-5c | same | `crates/runtime/tests/launch_conformance_sessions.rs` | session checks pass on `SlotProfile` |
| E4-6 | `crates/runtime/src/launch/device.rs`, `crates/ios_native/src/clock.rs`, manifests | `crates/runtime/tests/launch_device_clock.rs` | desktop date matches jiff with `TZ` set; entropy differs between calls; iOS builds for `aarch64-apple-ios-sim` |
| E4-7 | `crates/runtime/src/{game_runner,config}.rs`, `crates/linterna/src/lib.rs` | `crates/linterna/tests/launch_play_options.rs` | runner holds a `LiveSession`; config reload relaunches; `Play::capabilities`, entropy seeds for launch games; a simulator run of a launch sample on iOS |
| E4-8 | `crates/agent/src/{registry,engine}.rs`, `crates/runtime/src/clip.rs`, `crates/app/src/game_cmd.rs` | `crates/agent/tests/launch_replays.rs` | agent `load` and `verify`, clips and playback accept version 2 replays and use their context |
| E4-9 | `crates/web/src/{launch,player,lib}.rs` | `crates/web/tests/launch_conformance_web.rs` | the conformance suite passes on `WebProfile`; the wasm build and clippy pass; a browser check of the date |
| E4-10 | `docs/GUIDE.md`, `docs/AGENT-INTERFACE.md` | none (docs only) | the guide shows a launch game end to end |

Heavy builds run one at a time. iOS is checked on one simulator, shut down afterwards; the web clock in a headless browser if one is available, otherwise by the wasm build only, and the LOG says which.
